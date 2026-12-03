//! The window's routing decisions as pure functions and small state
//! machines: which side gets a pointer event, whether a key event is a
//! keymap command (and whether the page is given its key first), an
//! extension's command, or goes to egui or a view, and
//! where the page area and the side panel sit. The window reads egui
//! and winit state and feeds it in here, so every rule has a unit test.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use dpi::PhysicalSize;
use egui::{Rect, pos2};
use keyboard_types::{Code, Modifiers};
use osmena_core::{CommandKind, ExtensionSupport, KeyChord, Keymap, TabId, Window};
use winit::event::MouseButton;
use winit::window::ResizeDirection;

use crate::input::{self, ExtensionChord, KeyRoute};
use crate::theme;

/// Who receives a pointer event: the chrome (egui), the active tab's
/// page, or the side panel's view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerTarget {
    Egui,
    Page,
    Panel,
}

/// What the window knows about the pointer's position and egui's state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PointerContext {
    /// The pointer is above the page area or over the side panel's
    /// header, or its position is unknown.
    pub over_chrome: bool,
    /// The pointer is over the side panel's view ([`ContentRegion::Panel`]).
    pub over_panel: bool,
    /// egui draws the page area itself (the crash panel, a block page).
    /// The side panel beside it is still the engine's.
    pub content_is_egui: bool,
    /// The pointer is over an interactable egui layer (menus, the error
    /// overlay).
    pub over_egui: bool,
    /// A popup is open, so a click outside it must reach egui to close it.
    pub popup_open: bool,
}

/// The side that gets a pointer event. A capture (set by a press) wins over
/// everything else; otherwise egui owns the pointer over the chrome and over
/// any egui layer or open popup, the side panel's view owns it over its own
/// rectangle, and the page owns the rest unless egui draws the page area.
pub fn route_pointer(captured: Option<PointerTarget>, ctx: PointerContext) -> PointerTarget {
    if let Some(captured) = captured {
        return captured;
    }
    if ctx.over_chrome || ctx.over_egui || ctx.popup_open {
        PointerTarget::Egui
    } else if ctx.over_panel {
        PointerTarget::Panel
    } else if ctx.content_is_egui {
        PointerTarget::Egui
    } else {
        PointerTarget::Page
    }
}

/// Pointer capture: the side that took the first button press gets every
/// pointer event until the last pressed button is released, so a drag that
/// crosses the toolbar edge, or the edge between the page and the side
/// panel, ends where it started, and holding a second button does not hand
/// the pointer over in the middle.
///
/// A capture held by the page or the panel also remembers the view that
/// got the press (a tab, or the panel's view): its moves and release go to
/// that view even if another tab became active or another panel is shown
/// meanwhile (a press in tab A, then Ctrl+Tab makes B active, then the
/// release: A gets it, so A never keeps a button down and B never sees a
/// release it did not start).
#[derive(Debug, Default)]
pub struct PointerCapture {
    pressed: HashSet<MouseButton>,
    target: Option<PointerTarget>,
    /// The view holding a page or panel capture.
    tab: Option<TabId>,
    /// When the first button of this capture went down.
    since: Option<Instant>,
    /// The held buttons the system reported up at a check, each with the
    /// time of that first check. A button is released only by a check
    /// [`CONFIRM_AFTER`] or more later that still finds it up.
    suspected: HashMap<MouseButton, Instant>,
}

/// How long after a check first found a held button up the system must
/// still find it up before the capture lets it go. A button that went up
/// a moment ago has its release on its way from the window server; the
/// margin lets a release that is merely late arrive first, so that a heal
/// does not release a button a second time. It is a margin, not a
/// guarantee: a release later than this is healed and then arrives too.
pub const CONFIRM_AFTER: Duration = Duration::from_millis(150);

impl PointerCapture {
    /// The side holding the capture, if any.
    pub fn captured(&self) -> Option<PointerTarget> {
        self.target
    }

    /// The view holding the capture, when the page or the panel holds it:
    /// the tab, or the panel's view.
    pub fn tab(&self) -> Option<TabId> {
        self.tab
    }

    /// The view holding the capture; the same as [`PointerCapture::tab`],
    /// under the name the diagnostics use (a view is a tab's page or the
    /// side panel's).
    pub fn view(&self) -> Option<TabId> {
        self.tab
    }

    /// The buttons this capture believes are down, in a stable order.
    pub fn buttons(&self) -> Vec<MouseButton> {
        let mut buttons: Vec<MouseButton> = self.pressed.iter().copied().collect();
        buttons.sort_by_key(|button| format!("{button:?}"));
        buttons
    }

    /// How long the capture has stood at `now`; `None` without one.
    pub fn held_for(&self, now: Instant) -> Option<Duration> {
        self.since.map(|since| now.saturating_duration_since(since))
    }

    /// Check the capture against the buttons the system reports down
    /// (`system_down`) at `now`. A button held here that is up there had
    /// its release taken by someone else (a native menu, a dialog, a
    /// window that came up under the pointer), or its release is still on
    /// its way; so the first check only suspects it. A check at least
    /// [`CONFIRM_AFTER`] after the suspicion that still finds it up lets it
    /// go, and it is returned with the side and view that got its press,
    /// for the window to release it there. A button that the system reports
    /// down again loses its suspicion, and a real release (`release`) ends
    /// it. A button that is down for the system is left alone. The capture
    /// ends when no button is left.
    pub fn reconcile(&mut self, system_down: &[MouseButton], now: Instant) -> Vec<Released> {
        let Some(side) = self.target else {
            return Vec::new();
        };
        let view = self.tab;
        let mut released = Vec::new();
        for button in self.buttons() {
            if system_down.contains(&button) {
                self.suspected.remove(&button);
                continue;
            }
            match self.suspected.get(&button) {
                None => {
                    self.suspected.insert(button, now);
                }
                Some(&seen_up) if now.saturating_duration_since(seen_up) >= CONFIRM_AFTER => {
                    self.suspected.remove(&button);
                    self.pressed.remove(&button);
                    released.push(Released { button, side, view });
                }
                Some(_) => {}
            }
        }
        if self.pressed.is_empty() {
            self.clear();
        }
        released
    }

    /// The earliest time a check should run again to confirm a suspicion
    /// ([`CONFIRM_AFTER`] after the earliest one); `None` while no button
    /// is suspected.
    pub fn recheck_at(&self) -> Option<Instant> {
        self.suspected
            .values()
            .map(|&seen_up| seen_up + CONFIRM_AFTER)
            .min()
    }

    /// A button went down while `current` was the pointer's side and
    /// `tab` was the view a press there would reach (the pointer's tab
    /// for the page, the shown panel's view for the panel), and `now` is
    /// the time of the press. Returns the side that gets this press.
    pub fn press(
        &mut self,
        button: MouseButton,
        current: PointerTarget,
        tab: Option<TabId>,
        now: Instant,
    ) -> PointerTarget {
        if self.pressed.is_empty() {
            self.target = Some(current);
            self.tab = (current != PointerTarget::Egui).then_some(tab).flatten();
            self.since = Some(now);
        }
        self.pressed.insert(button);
        self.suspected.remove(&button);
        self.target.unwrap_or(current)
    }

    /// A button went up while `current` was the pointer's side. Returns the
    /// side that gets this release. The capture ends with the last button.
    /// The release also ends any suspicion of that button, so a check that
    /// runs later releases nothing for it.
    pub fn release(&mut self, button: MouseButton, current: PointerTarget) -> PointerTarget {
        let target = self.target.unwrap_or(current);
        self.pressed.remove(&button);
        self.suspected.remove(&button);
        if self.pressed.is_empty() {
            self.target = None;
            self.tab = None;
            self.since = None;
            self.suspected.clear();
        }
        target
    }

    /// Forget all buttons, for example when the system took the pointer
    /// for a window drag and the release will never arrive.
    pub fn clear(&mut self) {
        self.pressed.clear();
        self.target = None;
        self.tab = None;
        self.since = None;
        self.suspected.clear();
    }

    /// End the capture because the window lost focus: the releases will
    /// arrive elsewhere. Returns the view and the buttons it holds down
    /// when the page or the panel holds the capture, so the window can
    /// release them there; egui forgets its own on focus loss.
    pub fn release_all(&mut self) -> Option<(TabId, Vec<MouseButton>)> {
        let held = self
            .tab
            .map(|tab| (tab, self.pressed.iter().copied().collect()));
        self.clear();
        held
    }
}

/// A button [`PointerCapture::reconcile`] let go of: which, and where
/// its press had gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Released {
    /// The button the capture let go of.
    pub button: MouseButton,
    /// The side that got the button's press.
    pub side: PointerTarget,
    /// The view of a page or panel capture; `None` for the chrome's.
    pub view: Option<TabId>,
}

/// [`PointerCapture::reconcile`] with the system's answer as the window
/// has it, checked at `now`: `None` where the system is not asked, and
/// then nothing is suspected or released.
pub fn reconcile_capture(
    capture: &mut PointerCapture,
    system_down: Option<&[MouseButton]>,
    now: Instant,
) -> Vec<Released> {
    match system_down {
        Some(down) => capture.reconcile(down, now),
        None => Vec::new(),
    }
}

/// Where a key event goes, as decided by [`KeyRouter::route`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyTarget {
    /// egui gets the key.
    Egui,
    /// The key fires a keymap command.
    Command(CommandKind),
    /// The key is an enabled extension's shortcut, and no keymap chord.
    ExtensionCommand { extension: String, name: String },
    /// The page gets the key in this view: the view that received its
    /// press, a tab or the side panel's.
    Page(TabId),
}

/// The view that is given a keymap command's key before the command
/// runs, or `None` when the command runs at once.
///
/// A page comes before the browser for every command that is not
/// reserved ([`CommandKind::reserved`]): a web application that handles
/// a chord itself (a document editor's own find on Cmd+F) must get the
/// key, and the browser's command is what happens when the page leaves
/// the key alone, as in every other browser. The window sends the key to
/// the view and holds the command back ([`KeyRouter::hold_back`]) until
/// the engine says the page left it alone ([`KeyRouter::left_alone`]).
///
/// That needs a page that can answer, so the command runs at once when
/// the engine never says (`engine_reports` is
/// `EngineInfo::unhandled_keys`), when the chrome has the keys
/// (`egui_has_keys`: a focused field, a prompt, a popover, a drag), when
/// no view has the keyboard (`keyboard` is [`keyboard_view`]'s answer),
/// and when that view is the tab the chrome draws over (`chrome_owns`: a
/// crash panel or a block page, whose key presses are dropped).
pub fn page_first(
    kind: CommandKind,
    engine_reports: bool,
    egui_has_keys: bool,
    keyboard: Option<TabId>,
    chrome_owns: Option<TabId>,
) -> Option<TabId> {
    if !engine_reports || egui_has_keys || kind.reserved() {
        return None;
    }
    keyboard.filter(|&view| chrome_owns != Some(view))
}

/// One key event as the window reads it from winit.
#[derive(Clone, Copy, Debug)]
pub struct KeyStroke {
    pub code: Code,
    pub modifiers: Modifiers,
    pub pressed: bool,
    pub repeat: bool,
}

/// Decides where key events go and remembers which side received each
/// press, so that side also receives the repeats and the release. The page
/// never sees half a key stroke (for example a key pressed in another window
/// before focus moved here, or a chord that fired a command), and egui never
/// misses the release of a key it saw go down (after Enter submits the
/// address bar, the field loses focus before the Enter release arrives).
///
/// A key the page holds remembers the view that received its press: the
/// active tab, or the side panel's view while that has the keyboard. Its
/// repeats and release go to that view even if another became active or
/// took the keyboard meanwhile (Meta pressed in tab A, then Cmd+Shift+]
/// makes B active, then Meta is released: A gets the release, so A never
/// keeps a key down; Shift pressed in the panel, then a click in the page:
/// the panel gets the release). If that view has gone, the hold is dropped
/// and nothing is delivered.
///
/// The full rule, in order:
/// 1. A release goes to the side that got the press, whoever has focus now;
///    a release nobody here saw pressed goes to egui while it has focus and
///    nowhere otherwise.
/// 2. A press or repeat is first put to [`input::route_key`]: the initial
///    press of a chord bound in the keymap is a command, and failing that
///    the initial press of an enabled extension's chord is that extension's
///    command (while egui has focus, only chords with Cmd or Ctrl, and
///    while the Diagnostics panel is open its chord, for both). A command
///    takes its key away from the page, so the chord's
///    repeats and release never reach it; unless the window gives the
///    page the key first ([`page_first`]) and says so with
///    [`KeyRouter::hold_back`], after which the key is the page's like
///    any other and the command waits for [`KeyRouter::left_alone`].
/// 3. A press or repeat of a key the page holds goes to the view that holds
///    it, or is dropped if that view is gone.
/// 4. egui gets the key while it has focus, or if it got the key's press.
/// 5. A repeat nobody here saw pressed is dropped.
/// 6. Otherwise the view that has the keyboard gets the press and holds the
///    key until its release.
#[derive(Debug, Default)]
pub struct KeyRouter {
    /// Keys the page holds, each with the view that received its press.
    page_keys: HashMap<Code, TabId>,
    egui_keys: HashSet<Code>,
    /// The commands held back for a page, by the key whose press the
    /// page was sent, each with the view it was sent to.
    held_back: HashMap<Code, (TabId, CommandKind)>,
    /// Whether the Diagnostics panel is open over the window, so that its
    /// chord closes it while the panel holds the keyboard.
    panel_open: bool,
}

impl KeyRouter {
    /// Says whether the Diagnostics panel is open over the window; the
    /// window passes it before each key event (see
    /// [`input::route_key_with_panel`]).
    pub fn set_panel_open(&mut self, open: bool) {
        self.panel_open = open;
    }

    /// Route one key event. `active` is the view that has the keyboard,
    /// which gets new page presses: the window's active tab, or the shown
    /// side panel's view after a click in it ([`keyboard_view`]). `live`
    /// says whether a view still exists (a tab of the window, or a side
    /// panel's view). `extensions` are the enabled extensions' shortcuts.
    /// `None` means nobody sees the event.
    pub fn route(
        &mut self,
        stroke: KeyStroke,
        egui_wants_keyboard: bool,
        active: Option<TabId>,
        live: impl Fn(TabId) -> bool,
        keymap: &Keymap,
        extensions: &[ExtensionChord<'_>],
    ) -> Option<KeyTarget> {
        let KeyStroke {
            code,
            modifiers,
            pressed,
            repeat,
        } = stroke;
        if !pressed {
            if let Some(tab) = self.page_keys.remove(&code) {
                return live(tab).then_some(KeyTarget::Page(tab));
            }
            if self.egui_keys.remove(&code) {
                return Some(KeyTarget::Egui);
            }
            return egui_wants_keyboard.then_some(KeyTarget::Egui);
        }
        if !repeat {
            // A new press of a key answers for itself: a command held for
            // an earlier press of it, which the page took, is over.
            self.held_back.remove(&code);
        }
        let first_cut = input::route_key_with_panel(
            self.panel_open,
            egui_wants_keyboard,
            true,
            repeat,
            KeyChord::new(modifiers, code),
            keymap,
            extensions,
        );
        match first_cut {
            KeyRoute::Command(kind) => {
                self.page_keys.remove(&code);
                return Some(KeyTarget::Command(kind));
            }
            KeyRoute::Extension(index) => {
                self.page_keys.remove(&code);
                let chord = &extensions[index];
                return Some(KeyTarget::ExtensionCommand {
                    extension: chord.extension.to_string(),
                    name: chord.name.to_string(),
                });
            }
            KeyRoute::Egui | KeyRoute::Page => {}
        }
        if let Some(&tab) = self.page_keys.get(&code) {
            if live(tab) {
                return Some(KeyTarget::Page(tab));
            }
            // The tab closed while the key was held, so the hold goes too.
            self.page_keys.remove(&code);
            if repeat {
                return None;
            }
        }
        if first_cut == KeyRoute::Egui || self.egui_keys.contains(&code) {
            self.egui_keys.insert(code);
            return Some(KeyTarget::Egui);
        }
        if repeat {
            return None;
        }
        let tab = active?;
        self.page_keys.insert(code, tab);
        Some(KeyTarget::Page(tab))
    }

    /// The window sent `view` the press of `code`, a chord of the keymap's
    /// command `kind`, in place of running the command ([`page_first`]):
    /// call this straight after [`route`](KeyRouter::route) answered
    /// [`KeyTarget::Command`] for that press. The key is then the page's:
    /// its repeats and its release go to `view`. The command is held
    /// until the engine says the page left the press alone
    /// ([`left_alone`](KeyRouter::left_alone)), the key is pressed again,
    /// or the window loses the keyboard; the key's release does not end
    /// the wait, since the page's answer takes a round trip to it and a
    /// tap is over sooner.
    pub fn hold_back(&mut self, code: Code, view: TabId, kind: CommandKind) {
        self.page_keys.insert(code, view);
        self.held_back.insert(code, (view, kind));
    }

    /// The engine says the page of `view` left a press of `code` alone
    /// (`EngineEvent::KeyUnhandled`). Returns the command that was held
    /// back for that press, to run now, and forgets it: the auto-repeats
    /// of a held chord are left alone too, and run nothing. `None` for a
    /// key nobody held a command for, which is every ordinary key a page
    /// ignores.
    pub fn left_alone(&mut self, code: Code, view: TabId) -> Option<CommandKind> {
        match self.held_back.get(&code) {
            Some(&(held_for, kind)) if held_for == view => {
                self.held_back.remove(&code);
                Some(kind)
            }
            _ => None,
        }
    }

    /// Forget every key because the window lost focus: the releases will
    /// arrive elsewhere. Returns the keys the page holds, with their views,
    /// so the window can release them there; egui forgets its own held
    /// keys on `WindowFocused(false)`. The commands held back for a page
    /// are forgotten with them.
    pub fn release_all(&mut self) -> Vec<(Code, TabId)> {
        self.egui_keys.clear();
        self.held_back.clear();
        self.page_keys.drain().collect()
    }
}

/// The view that has the keyboard: the side panel's view `in_panel` after
/// a click in it, for as long as that same view is the panel `shown`;
/// otherwise the window's `active` tab. A panel that is closed, replaced
/// by another tab's, or not drawn (full screen, a narrow window) never
/// keeps the keyboard.
pub fn keyboard_view(
    active: Option<TabId>,
    in_panel: Option<TabId>,
    shown: Option<TabId>,
) -> Option<TabId> {
    match in_panel {
        Some(view) if shown == Some(view) => Some(view),
        _ => active,
    }
}

/// Who gets an editing command picked from the menu bar (Undo, Cut,
/// Paste and the rest), by the rule keys follow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditTarget {
    /// A field of the chrome, as the key events the command stands for.
    Egui,
    /// The page of this view: a tab's, or a side panel's.
    View(TabId),
    /// Nobody: the chrome owns the content area (a crash panel or a
    /// block page over the active tab), or the window has no view.
    Nobody,
}

/// The target of an editing command from the menu bar. `egui_has_keys`
/// is whether the chrome takes the keys now (a focused field, or a
/// prompt, popover or drag that takes every key); `keyboard` is
/// [`keyboard_view`]'s answer; `chrome_owns` is the active tab while
/// the chrome draws over its page, whose keys are dropped. A side
/// panel beside such a tab still gets its command.
pub fn edit_target(
    egui_has_keys: bool,
    keyboard: Option<TabId>,
    chrome_owns: Option<TabId>,
) -> EditTarget {
    match keyboard {
        _ if egui_has_keys => EditTarget::Egui,
        Some(view) if chrome_owns != Some(view) => EditTarget::View(view),
        _ => EditTarget::Nobody,
    }
}

/// The side panel's view that input may reach: `drawn`, the view the window
/// drew in its last frame, unless `is_live` says the model no longer has it
/// (its page closed or crashed, and the frame that drops it is not yet
/// drawn). Pass the result to [`keyboard_view`] as its `shown` and use it
/// for the pointer.
pub fn drawn_panel_view(drawn: Option<TabId>, is_live: impl Fn(TabId) -> bool) -> Option<TabId> {
    drawn.filter(|&view| is_live(view))
}

/// What to tell the engine when the side panel a window draws changes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PanelTransition {
    /// The view that was drawn and no longer is: `TabHost::hide` it, if
    /// the host still has it.
    pub hide: Option<TabId>,
    /// The view that is drawn from now on: `TabHost::show` it.
    pub show: Option<TabId>,
}

/// From the panel view the last frame drew to the one this frame draws
/// (each `None` when no panel is drawn: none open, full screen, a window
/// too narrow). The same view both times is nothing to do.
pub fn panel_transition(previous: Option<TabId>, now: Option<TabId>) -> PanelTransition {
    if previous == now {
        return PanelTransition::default();
    }
    PanelTransition {
        hide: previous,
        show: now,
    }
}

/// The page area and the side panel beside it, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContentSplit {
    /// The active tab's page: the whole content area while no panel is
    /// drawn.
    pub page: Rect,
    /// The side panel, when one is drawn.
    pub panel: Option<PanelRects>,
}

/// The two parts of a drawn side panel, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PanelRects {
    /// The strip the chrome draws: the extension's name and the close
    /// control.
    pub header: Rect,
    /// Where the engine's view of the panel's page is painted.
    pub view: Rect,
}

/// Whether `window` draws a side panel: the engine shows them
/// (`support` is `EngineInfo::extensions`), the window is not in full
/// screen, which shows the page alone, and the model has a panel for
/// the active tab or the window. This is [`split_content`]'s
/// `panel_shown`; whether the panel also fits is `split_content`'s to
/// say. The model keeps the panel through full screen, so leaving it
/// brings the panel back.
pub fn panel_shown(window: &Window, support: Option<&ExtensionSupport>) -> bool {
    support.is_some_and(|support| support.side_panels)
        && !window.fullscreen
        && window.shown_panel().is_some()
}

/// Divide the content area (what is left under the toolbar) between the
/// page and the side panel. The panel is [`theme::SIDE_PANEL_WIDTH`] wide
/// on the right, its header [`theme::SIDE_PANEL_HEADER`] tall, and the
/// page keeps its left edge, so the page still starts where it always
/// did. There is no panel when `panel_shown` is false (the window shows
/// none, the engine has none, or the window is full screen: the caller
/// says, with [`panel_shown`]) or when the content area is narrower than the panel plus
/// [`theme::SIDE_PANEL_MIN_PAGE`].
///
/// The rectangles are in points and share their edges exactly; put each
/// through [`view_pixels`] (or [`content_pixels`]) and neighbours land on
/// the same pixel column and row, with no gap and no overlap. The
/// chrome's drawing, the shell's sizing and the pointer routing all read
/// this one function.
pub fn split_content(content: Rect, panel_shown: bool) -> ContentSplit {
    if !panel_shown || content.width() < theme::SIDE_PANEL_WIDTH + theme::SIDE_PANEL_MIN_PAGE {
        return ContentSplit {
            page: content,
            panel: None,
        };
    }
    let boundary = content.max.x - theme::SIDE_PANEL_WIDTH;
    let header_foot = (content.min.y + theme::SIDE_PANEL_HEADER).min(content.max.y);
    ContentSplit {
        page: Rect::from_min_max(content.min, pos2(boundary, content.max.y)),
        panel: Some(PanelRects {
            header: Rect::from_min_max(
                pos2(boundary, content.min.y),
                pos2(content.max.x, header_foot),
            ),
            view: Rect::from_min_max(pos2(boundary, header_foot), content.max),
        }),
    }
}

/// A view's rectangle in physical pixels from the window's top left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewPixels {
    pub left: f32,
    pub top: f32,
    /// Never zero in either direction: an engine's surface cannot be.
    pub size: PhysicalSize<u32>,
}

impl ViewPixels {
    /// The window point `(x, y)` (physical pixels) from this view's own
    /// top left, which is how the view's engine wants its pointer events.
    /// Negative, or beyond the size, while a captured drag is outside it.
    pub fn local(&self, x: f32, y: f32) -> (f32, f32) {
        (x - self.left, y - self.top)
    }
}

/// `rect` on the pixel grid. Every edge is rounded to a whole pixel first
/// and the size is the difference, so the size covers exactly the pixel
/// rows and columns the paint fills, and two rectangles that share an
/// edge in points share it in pixels.
pub fn view_pixels(rect: Rect, pixels_per_point: f32) -> ViewPixels {
    let left = (rect.min.x * pixels_per_point).round();
    let right = (rect.max.x * pixels_per_point).round();
    let top = (rect.min.y * pixels_per_point).round();
    let bottom = (rect.max.y * pixels_per_point).round();
    ViewPixels {
        left,
        top,
        size: PhysicalSize::new(
            (right - left).max(1.0) as u32,
            (bottom - top).max(1.0) as u32,
        ),
    }
}

/// The page area in physical pixels: its top edge, which pointer routing
/// compares against, and its size. See [`view_pixels`].
pub fn content_pixels(rect: Rect, pixels_per_point: f32) -> (f32, PhysicalSize<u32>) {
    let pixels = view_pixels(rect, pixels_per_point);
    (pixels.top, pixels.size)
}

/// What the pointer is over, by position alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContentRegion {
    /// Above the content area: the strip and the toolbar.
    Chrome,
    /// The active tab's page.
    Page,
    /// The side panel's header, which the chrome draws.
    PanelHeader,
    /// The side panel's view.
    Panel,
}

/// Where the window point `(x, y)` (physical pixels) is, given the
/// content area's top edge and the drawn panel's view, both from the last
/// frame. The panel takes everything from its left edge rightwards; its
/// header is what lies above the view's top.
pub fn content_region(
    x: f32,
    y: f32,
    content_top: f32,
    panel: Option<ViewPixels>,
) -> ContentRegion {
    if y < content_top {
        return ContentRegion::Chrome;
    }
    match panel {
        Some(view) if x >= view.left => {
            if y < view.top {
                ContentRegion::PanelHeader
            } else {
                ContentRegion::Panel
            }
        }
        _ => ContentRegion::Page,
    }
}

/// Which edge of a frameless window the pointer at `(x, y)` (physical
/// pixels from the window's top-left) is on, within `border` pixels of
/// the edge; `None` inside. The corners take precedence where two edges
/// meet. A maximized or full-screen window has no edges to drag; the
/// caller checks that.
pub fn resize_edge(
    x: f32,
    y: f32,
    size: PhysicalSize<u32>,
    border: f32,
) -> Option<ResizeDirection> {
    let width = size.width as f32;
    let height = size.height as f32;
    if x < 0.0 || y < 0.0 || x >= width || y >= height {
        return None;
    }
    let west = x < border;
    let east = x >= width - border;
    let north = y < border;
    let south = y >= height - border;
    match (north, south, west, east) {
        (true, _, true, _) => Some(ResizeDirection::NorthWest),
        (true, _, _, true) => Some(ResizeDirection::NorthEast),
        (_, true, true, _) => Some(ResizeDirection::SouthWest),
        (_, true, _, true) => Some(ResizeDirection::SouthEast),
        (true, _, _, _) => Some(ResizeDirection::North),
        (_, true, _, _) => Some(ResizeDirection::South),
        (_, _, true, _) => Some(ResizeDirection::West),
        (_, _, _, true) => Some(ResizeDirection::East),
        _ => None,
    }
}

#[cfg(test)]
mod resize_tests {
    use super::*;

    const SIZE: PhysicalSize<u32> = PhysicalSize::new(800, 600);

    #[test]
    fn edges_and_corners_within_the_border() {
        let edge = |x, y| resize_edge(x, y, SIZE, 6.0);
        assert_eq!(edge(0.0, 0.0), Some(ResizeDirection::NorthWest));
        assert_eq!(edge(799.0, 5.9), Some(ResizeDirection::NorthEast));
        assert_eq!(edge(2.0, 599.0), Some(ResizeDirection::SouthWest));
        assert_eq!(edge(795.0, 595.0), Some(ResizeDirection::SouthEast));
        assert_eq!(edge(400.0, 3.0), Some(ResizeDirection::North));
        assert_eq!(edge(400.0, 594.0), Some(ResizeDirection::South));
        assert_eq!(edge(1.0, 300.0), Some(ResizeDirection::West));
        assert_eq!(edge(794.0, 300.0), Some(ResizeDirection::East));
    }

    #[test]
    fn the_interior_and_the_outside_are_not_edges() {
        let edge = |x, y| resize_edge(x, y, SIZE, 6.0);
        assert_eq!(edge(6.0, 6.0), None);
        assert_eq!(edge(400.0, 300.0), None);
        assert_eq!(edge(793.0, 593.0), None);
        assert_eq!(edge(-1.0, 300.0), None);
        assert_eq!(edge(400.0, 600.0), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_editing_command_goes_where_keys_go() {
        let (tab, panel) = (TabId(1), TabId(2));
        // A field of the chrome, or a prompt that takes every key.
        assert_eq!(edit_target(true, Some(tab), None), EditTarget::Egui);
        assert_eq!(edit_target(true, Some(tab), Some(tab)), EditTarget::Egui);
        // The page, or the side panel that has the keyboard.
        assert_eq!(edit_target(false, Some(tab), None), EditTarget::View(tab));
        assert_eq!(
            edit_target(false, Some(panel), None),
            EditTarget::View(panel)
        );
        // Not the page under a crash panel or a block page.
        assert_eq!(edit_target(false, Some(tab), Some(tab)), EditTarget::Nobody);
        // The panel beside such a page still does.
        assert_eq!(
            edit_target(false, Some(panel), Some(tab)),
            EditTarget::View(panel)
        );
        assert_eq!(edit_target(false, None, None), EditTarget::Nobody);
    }

    use egui::pos2;
    use osmena_core::{KeyChord, Platform};

    use crate::input::ExtensionChord;

    const LEFT: MouseButton = MouseButton::Left;
    const RIGHT: MouseButton = MouseButton::Right;
    const TAB_A: TabId = TabId(1);
    const TAB_B: TabId = TabId(2);
    /// A side panel's view.
    const PANEL: TabId = TabId(9);

    fn ctx() -> PointerContext {
        PointerContext {
            over_chrome: false,
            over_panel: false,
            content_is_egui: false,
            over_egui: false,
            popup_open: false,
        }
    }

    #[test]
    fn pointer_over_page_goes_to_page() {
        assert_eq!(route_pointer(None, ctx()), PointerTarget::Page);
    }

    #[test]
    fn pointer_over_chrome_goes_to_egui() {
        let c = PointerContext {
            over_chrome: true,
            ..ctx()
        };
        assert_eq!(route_pointer(None, c), PointerTarget::Egui);
    }

    #[test]
    fn egui_layers_popups_and_crash_panel_take_the_pointer() {
        for c in [
            PointerContext {
                over_egui: true,
                ..ctx()
            },
            PointerContext {
                popup_open: true,
                ..ctx()
            },
            PointerContext {
                content_is_egui: true,
                ..ctx()
            },
        ] {
            assert_eq!(route_pointer(None, c), PointerTarget::Egui, "{c:?}");
        }
    }

    #[test]
    fn a_capture_overrides_the_position() {
        let over_chrome = PointerContext {
            over_chrome: true,
            ..ctx()
        };
        assert_eq!(
            route_pointer(Some(PointerTarget::Page), over_chrome),
            PointerTarget::Page
        );
        assert_eq!(
            route_pointer(Some(PointerTarget::Egui), ctx()),
            PointerTarget::Egui
        );
    }

    #[test]
    fn press_and_release_keep_one_side_for_the_whole_click() {
        let mut capture = PointerCapture::default();
        assert_eq!(
            capture.press(LEFT, PointerTarget::Page, Some(TAB_A), Instant::now()),
            PointerTarget::Page
        );
        assert_eq!(capture.tab(), Some(TAB_A));
        // Dragging onto the toolbar: the pointer is now egui's, but the
        // capture keeps the release with the page.
        let now = route_pointer(
            capture.captured(),
            PointerContext {
                over_chrome: true,
                ..ctx()
            },
        );
        assert_eq!(now, PointerTarget::Page);
        assert_eq!(capture.release(LEFT, now), PointerTarget::Page);
        assert_eq!(capture.captured(), None);
        assert_eq!(capture.tab(), None);
    }

    /// A press in tab A, then a keyboard tab switch makes B active: the
    /// capture still names A, so the window sends A the moves and the
    /// release. A press on the chrome names no tab.
    #[test]
    fn a_page_capture_remembers_the_tab_that_got_the_press() {
        let mut capture = PointerCapture::default();
        capture.press(LEFT, PointerTarget::Page, Some(TAB_A), Instant::now());
        // B is active now; a second button joins A's capture.
        assert_eq!(
            capture.press(RIGHT, PointerTarget::Page, Some(TAB_B), Instant::now()),
            PointerTarget::Page
        );
        assert_eq!(capture.tab(), Some(TAB_A));
        capture.release(RIGHT, PointerTarget::Page);
        assert_eq!(capture.tab(), Some(TAB_A));
        capture.release(LEFT, PointerTarget::Page);
        assert_eq!(capture.tab(), None);

        capture.press(LEFT, PointerTarget::Egui, Some(TAB_A), Instant::now());
        assert_eq!(capture.tab(), None);
    }

    /// The reviewer's scenario: left pressed over the page, right pressed
    /// and released, pointer moved over the toolbar, left released over the
    /// toolbar. The page must see the left release, so right's release must
    /// not end the capture.
    #[test]
    fn releasing_one_button_does_not_end_a_capture_held_by_another() {
        let mut capture = PointerCapture::default();
        assert_eq!(
            capture.press(LEFT, PointerTarget::Page, Some(TAB_A), Instant::now()),
            PointerTarget::Page
        );

        // Right press and release while the pointer is still over the page.
        assert_eq!(
            capture.press(RIGHT, PointerTarget::Page, Some(TAB_A), Instant::now()),
            PointerTarget::Page
        );
        assert_eq!(
            capture.release(RIGHT, PointerTarget::Page),
            PointerTarget::Page
        );
        assert_eq!(capture.captured(), Some(PointerTarget::Page));

        // The pointer moves over the toolbar with left still held.
        let over_toolbar = PointerContext {
            over_chrome: true,
            ..ctx()
        };
        assert_eq!(
            route_pointer(capture.captured(), over_toolbar),
            PointerTarget::Page
        );

        // Left released over the toolbar still goes to the page.
        let now = route_pointer(capture.captured(), over_toolbar);
        assert_eq!(capture.release(LEFT, now), PointerTarget::Page);
        assert_eq!(capture.captured(), None);
        // After the last release the toolbar owns the pointer again.
        assert_eq!(
            route_pointer(capture.captured(), over_toolbar),
            PointerTarget::Egui
        );
    }

    #[test]
    fn a_second_button_pressed_over_the_chrome_joins_the_page_capture() {
        let mut capture = PointerCapture::default();
        capture.press(LEFT, PointerTarget::Page, Some(TAB_A), Instant::now());
        // A right press while the pointer is over the chrome still belongs
        // to the page capture held by the left button.
        assert_eq!(
            capture.press(RIGHT, PointerTarget::Egui, Some(TAB_A), Instant::now()),
            PointerTarget::Page
        );
        assert_eq!(
            capture.release(RIGHT, PointerTarget::Egui),
            PointerTarget::Page
        );
        assert_eq!(
            capture.release(LEFT, PointerTarget::Egui),
            PointerTarget::Page
        );
        assert_eq!(capture.captured(), None);
    }

    #[test]
    fn a_release_without_a_press_here_uses_the_current_side() {
        let mut capture = PointerCapture::default();
        assert_eq!(
            capture.release(LEFT, PointerTarget::Egui),
            PointerTarget::Egui
        );
        assert_eq!(capture.captured(), None);
    }

    #[test]
    fn clearing_forgets_every_button() {
        let mut capture = PointerCapture::default();
        capture.press(LEFT, PointerTarget::Page, Some(TAB_A), Instant::now());
        capture.clear();
        assert_eq!(capture.captured(), None);
        assert_eq!(capture.tab(), None);
        // A later press starts a fresh capture on whichever side it lands.
        assert_eq!(
            capture.press(RIGHT, PointerTarget::Egui, Some(TAB_A), Instant::now()),
            PointerTarget::Egui
        );
    }

    /// A native menu took the right button's release: the capture still
    /// holds it, the system says it is up. The first check only suspects
    /// it; a check [`CONFIRM_AFTER`] later that still finds it up releases
    /// it on the side and in the view that got its press, and the capture
    /// ends.
    #[test]
    fn a_button_the_system_reports_up_is_released_only_at_a_second_check() {
        let mut capture = PointerCapture::default();
        let base = Instant::now();
        capture.press(RIGHT, PointerTarget::Page, Some(TAB_A), base);
        assert!(capture.reconcile(&[], base).is_empty());
        assert_eq!(capture.captured(), Some(PointerTarget::Page));
        assert_eq!(capture.recheck_at(), Some(base + CONFIRM_AFTER));
        assert_eq!(
            capture.reconcile(&[], base + CONFIRM_AFTER),
            vec![Released {
                button: RIGHT,
                side: PointerTarget::Page,
                view: Some(TAB_A),
            }]
        );
        assert_eq!(capture.captured(), None);
        assert_eq!(capture.view(), None);
        assert!(capture.buttons().is_empty());
        assert_eq!(capture.recheck_at(), None);
        // A capture of the chrome's has no view.
        capture.press(LEFT, PointerTarget::Egui, Some(TAB_A), base);
        assert!(capture.reconcile(&[], base).is_empty());
        assert_eq!(
            capture.reconcile(&[], base + CONFIRM_AFTER),
            vec![Released {
                button: LEFT,
                side: PointerTarget::Egui,
                view: None,
            }]
        );
    }

    /// A second check less than [`CONFIRM_AFTER`] after the first is not
    /// yet a confirmation: the button stays held.
    #[test]
    fn a_check_too_soon_after_the_first_releases_nothing() {
        let mut capture = PointerCapture::default();
        let base = Instant::now();
        capture.press(LEFT, PointerTarget::Page, Some(TAB_A), base);
        capture.reconcile(&[], base);
        assert!(
            capture
                .reconcile(&[], base + CONFIRM_AFTER - Duration::from_millis(1))
                .is_empty()
        );
        assert_eq!(capture.captured(), Some(PointerTarget::Page));
        assert_eq!(capture.buttons(), vec![LEFT]);
    }

    /// The real release arrives between the two checks: it ends the
    /// matter, and the later check releases nothing and suspects nothing.
    #[test]
    fn a_release_that_arrives_in_between_ends_the_suspicion() {
        let mut capture = PointerCapture::default();
        let base = Instant::now();
        capture.press(LEFT, PointerTarget::Page, Some(TAB_A), base);
        assert!(capture.reconcile(&[], base).is_empty());
        assert_eq!(
            capture.release(LEFT, PointerTarget::Page),
            PointerTarget::Page
        );
        assert_eq!(capture.recheck_at(), None);
        assert!(capture.reconcile(&[], base + CONFIRM_AFTER).is_empty());
        assert_eq!(capture.recheck_at(), None);
        assert_eq!(capture.captured(), None);
    }

    /// The system reports the button down again between the checks: the
    /// suspicion is forgotten, and a later "up" starts a new one from its
    /// own time.
    #[test]
    fn a_button_down_again_forgets_its_suspicion() {
        let mut capture = PointerCapture::default();
        let base = Instant::now();
        capture.press(RIGHT, PointerTarget::Page, Some(TAB_A), base);
        capture.reconcile(&[], base);
        let down_again = base + Duration::from_millis(50);
        assert!(capture.reconcile(&[RIGHT], down_again).is_empty());
        assert_eq!(capture.recheck_at(), None);
        let up_again = base + Duration::from_millis(200);
        assert!(capture.reconcile(&[], up_again).is_empty());
        assert_eq!(capture.recheck_at(), Some(up_again + CONFIRM_AFTER));
        // Not released at the time of the first suspicion plus the constant.
        assert!(capture.reconcile(&[], base + CONFIRM_AFTER).is_empty());
        assert_eq!(
            capture.reconcile(&[], up_again + CONFIRM_AFTER),
            vec![Released {
                button: RIGHT,
                side: PointerTarget::Page,
                view: Some(TAB_A),
            }]
        );
    }

    /// The button is pressed again while suspected (its release was lost,
    /// and the user presses once more): the suspicion is forgotten, since
    /// the system now has the button down, and a later "up" starts a new
    /// one from its own time.
    #[test]
    fn a_press_again_forgets_the_buttons_suspicion() {
        let mut capture = PointerCapture::default();
        let base = Instant::now();
        capture.press(LEFT, PointerTarget::Page, Some(TAB_A), base);
        assert!(capture.reconcile(&[], base).is_empty());
        let again = base + Duration::from_millis(50);
        capture.press(LEFT, PointerTarget::Page, Some(TAB_A), again);
        assert_eq!(capture.recheck_at(), None);
        // The first suspicion's time has come, but it is gone: this check
        // only starts a new one.
        let up_again = base + CONFIRM_AFTER;
        assert!(capture.reconcile(&[], up_again).is_empty());
        assert_eq!(capture.recheck_at(), Some(up_again + CONFIRM_AFTER));
        assert_eq!(
            capture.reconcile(&[], up_again + CONFIRM_AFTER),
            vec![Released {
                button: LEFT,
                side: PointerTarget::Page,
                view: Some(TAB_A),
            }]
        );
    }

    /// A drag in progress: the button is down for the system too, and
    /// nothing is touched. Of two held buttons only the stuck one goes,
    /// at its second check, and the capture lives on with the other.
    #[test]
    fn a_button_truly_down_is_left_alone() {
        let mut capture = PointerCapture::default();
        let base = Instant::now();
        capture.press(LEFT, PointerTarget::Page, Some(TAB_A), base);
        assert!(capture.reconcile(&[LEFT], base).is_empty());
        assert!(capture.reconcile(&[LEFT], base + CONFIRM_AFTER).is_empty());
        assert_eq!(capture.captured(), Some(PointerTarget::Page));
        assert_eq!(capture.recheck_at(), None);
        capture.press(RIGHT, PointerTarget::Egui, Some(TAB_B), base);
        // The first check suspects RIGHT only, and LEFT is left alone.
        assert!(capture.reconcile(&[LEFT], base).is_empty());
        assert_eq!(
            capture.reconcile(&[LEFT], base + CONFIRM_AFTER),
            vec![Released {
                button: RIGHT,
                side: PointerTarget::Page,
                view: Some(TAB_A),
            }]
        );
        assert_eq!(capture.captured(), Some(PointerTarget::Page));
        assert_eq!(capture.buttons(), vec![LEFT]);
    }

    /// The window's next check is asked for at the earliest suspicion plus
    /// [`CONFIRM_AFTER`], and at no time while nothing is suspected.
    #[test]
    fn the_recheck_is_due_a_confirmation_after_the_earliest_suspicion() {
        let mut capture = PointerCapture::default();
        let base = Instant::now();
        assert_eq!(capture.recheck_at(), None);
        capture.press(LEFT, PointerTarget::Page, Some(TAB_A), base);
        capture.press(RIGHT, PointerTarget::Page, Some(TAB_A), base);
        assert_eq!(capture.recheck_at(), None);
        capture.reconcile(&[RIGHT], base);
        assert_eq!(capture.recheck_at(), Some(base + CONFIRM_AFTER));
        // A later suspicion of the other button does not move the wake-up.
        capture.reconcile(&[], base + Duration::from_millis(40));
        assert_eq!(capture.recheck_at(), Some(base + CONFIRM_AFTER));
    }

    /// Where the system is not asked (every system but macOS), nothing
    /// is reconciled, suspected or released.
    #[test]
    fn nothing_is_reconciled_without_the_systems_answer() {
        let mut capture = PointerCapture::default();
        let base = Instant::now();
        capture.press(LEFT, PointerTarget::Page, Some(TAB_A), base);
        assert!(reconcile_capture(&mut capture, None, base).is_empty());
        assert!(reconcile_capture(&mut capture, None, base + CONFIRM_AFTER).is_empty());
        assert_eq!(capture.captured(), Some(PointerTarget::Page));
        assert_eq!(capture.recheck_at(), None);
        // Asked, the first check only suspects, and the second releases.
        assert!(reconcile_capture(&mut capture, Some(&[]), base).is_empty());
        assert_eq!(
            reconcile_capture(&mut capture, Some(&[]), base + CONFIRM_AFTER).len(),
            1
        );
    }

    #[test]
    fn a_capture_knows_how_long_it_has_stood() {
        let mut capture = PointerCapture::default();
        let base = Instant::now();
        let later = base + Duration::from_secs(5);
        assert_eq!(capture.held_for(later), None);
        capture.press(LEFT, PointerTarget::Page, Some(TAB_A), base);
        assert_eq!(capture.held_for(later), Some(Duration::from_secs(5)));
        // A second button does not start the clock again.
        capture.press(
            RIGHT,
            PointerTarget::Page,
            Some(TAB_A),
            base + Duration::from_secs(2),
        );
        assert_eq!(capture.held_for(later), Some(Duration::from_secs(5)));
        capture.release(LEFT, PointerTarget::Page);
        capture.release(RIGHT, PointerTarget::Page);
        assert_eq!(capture.held_for(later), None);
        // A new capture starts its own clock.
        capture.press(
            LEFT,
            PointerTarget::Page,
            Some(TAB_A),
            base + Duration::from_secs(10),
        );
        assert_eq!(
            capture.held_for(base + Duration::from_secs(12)),
            Some(Duration::from_secs(2))
        );
    }

    /// A capture ended by reconciling has no age left for the next one.
    #[test]
    fn a_capture_ended_by_reconciling_has_no_age_left() {
        let mut capture = PointerCapture::default();
        let base = Instant::now();
        capture.press(LEFT, PointerTarget::Page, Some(TAB_A), base);
        capture.reconcile(&[], base);
        capture.reconcile(&[], base + CONFIRM_AFTER);
        assert_eq!(capture.held_for(base + Duration::from_secs(9)), None);
    }

    /// Focus lost with buttons down in the page: the window gets them
    /// back, with the tab, to release there. A capture held by egui has
    /// nothing to release in a page.
    #[test]
    fn losing_focus_hands_back_the_buttons_the_page_holds() {
        let mut capture = PointerCapture::default();
        capture.press(LEFT, PointerTarget::Page, Some(TAB_A), Instant::now());
        capture.press(RIGHT, PointerTarget::Egui, Some(TAB_B), Instant::now());
        let (tab, mut buttons) = capture.release_all().expect("the page held two buttons");
        buttons.sort_by_key(|b| format!("{b:?}"));
        assert_eq!(tab, TAB_A);
        assert_eq!(buttons, [LEFT, RIGHT]);
        assert_eq!(capture.captured(), None);

        capture.press(LEFT, PointerTarget::Egui, Some(TAB_A), Instant::now());
        assert_eq!(capture.release_all(), None);
        assert_eq!(capture.captured(), None);
    }

    #[test]
    fn pointer_over_the_panel_goes_to_the_panel() {
        let c = PointerContext {
            over_panel: true,
            ..ctx()
        };
        assert_eq!(route_pointer(None, c), PointerTarget::Panel);
    }

    /// The crash panel and the block page cover the page's rectangle
    /// only: the side panel beside them still gets its pointer.
    #[test]
    fn the_chromes_own_page_keeps_the_page_area_but_not_the_panel() {
        let over_page = PointerContext {
            content_is_egui: true,
            ..ctx()
        };
        assert_eq!(route_pointer(None, over_page), PointerTarget::Egui);
        let over_panel = PointerContext {
            content_is_egui: true,
            over_panel: true,
            ..ctx()
        };
        assert_eq!(route_pointer(None, over_panel), PointerTarget::Panel);
    }

    #[test]
    fn egui_layers_and_popups_take_the_pointer_over_the_panel_too() {
        for c in [
            PointerContext {
                over_panel: true,
                over_egui: true,
                ..ctx()
            },
            PointerContext {
                over_panel: true,
                popup_open: true,
                ..ctx()
            },
        ] {
            assert_eq!(route_pointer(None, c), PointerTarget::Egui, "{c:?}");
        }
    }

    /// A text selection dragged from the page across the boundary: the
    /// page keeps every move and the release, in the tab that got the
    /// press, and the panel sees nothing of it.
    #[test]
    fn a_press_in_the_page_dragged_over_the_panel_stays_with_the_page() {
        let mut capture = PointerCapture::default();
        assert_eq!(
            capture.press(LEFT, PointerTarget::Page, Some(TAB_A), Instant::now()),
            PointerTarget::Page
        );
        let over_panel = PointerContext {
            over_panel: true,
            ..ctx()
        };
        let now = route_pointer(capture.captured(), over_panel);
        assert_eq!(now, PointerTarget::Page);
        assert_eq!(capture.tab(), Some(TAB_A));
        assert_eq!(capture.release(LEFT, now), PointerTarget::Page);
        // The capture is over: the panel owns the pointer where it rests.
        assert_eq!(
            route_pointer(capture.captured(), over_panel),
            PointerTarget::Panel
        );
    }

    /// And the other way: a press in the panel names the panel's view,
    /// and a drag over the page, or up over the toolbar, stays the
    /// panel's until the release.
    #[test]
    fn a_press_in_the_panel_dragged_over_the_page_stays_with_the_panel() {
        let mut capture = PointerCapture::default();
        assert_eq!(
            capture.press(LEFT, PointerTarget::Panel, Some(PANEL), Instant::now()),
            PointerTarget::Panel
        );
        assert_eq!(capture.tab(), Some(PANEL));
        assert_eq!(
            route_pointer(capture.captured(), ctx()),
            PointerTarget::Panel
        );
        let over_chrome = PointerContext {
            over_chrome: true,
            ..ctx()
        };
        assert_eq!(
            route_pointer(capture.captured(), over_chrome),
            PointerTarget::Panel
        );
        // A second button pressed over the page joins the panel's capture.
        assert_eq!(
            capture.press(RIGHT, PointerTarget::Page, Some(TAB_A), Instant::now()),
            PointerTarget::Panel
        );
        assert_eq!(capture.tab(), Some(PANEL));
        assert_eq!(
            capture.release(RIGHT, PointerTarget::Page),
            PointerTarget::Panel
        );
        assert_eq!(
            capture.release(LEFT, PointerTarget::Page),
            PointerTarget::Panel
        );
        assert_eq!(capture.captured(), None);
        assert_eq!(capture.tab(), None);
    }

    #[test]
    fn losing_focus_hands_back_the_buttons_the_panel_holds() {
        let mut capture = PointerCapture::default();
        capture.press(LEFT, PointerTarget::Panel, Some(PANEL), Instant::now());
        assert_eq!(capture.release_all(), Some((PANEL, vec![LEFT])));
        assert_eq!(capture.captured(), None);
    }

    fn mac() -> Keymap {
        Keymap::defaults(Platform::MacOs)
    }

    /// Every tab exists.
    fn all_live(_: TabId) -> bool {
        true
    }

    fn stroke(code: Code, modifiers: Modifiers, pressed: bool, repeat: bool) -> KeyStroke {
        KeyStroke {
            code,
            modifiers,
            pressed,
            repeat,
        }
    }

    /// An unmodified key event through `keys`, with TAB_A active.
    fn plain(
        keys: &mut KeyRouter,
        code: Code,
        pressed: bool,
        repeat: bool,
        egui_wants_keyboard: bool,
    ) -> Option<KeyTarget> {
        keys.route(
            stroke(code, Modifiers::empty(), pressed, repeat),
            egui_wants_keyboard,
            Some(TAB_A),
            all_live,
            &mac(),
            &[],
        )
    }

    /// A key event with Cmd held, as macOS shortcuts arrive, with TAB_A
    /// active.
    fn cmd(
        keys: &mut KeyRouter,
        code: Code,
        pressed: bool,
        repeat: bool,
        egui_wants_keyboard: bool,
    ) -> Option<KeyTarget> {
        keys.route(
            stroke(code, Modifiers::META, pressed, repeat),
            egui_wants_keyboard,
            Some(TAB_A),
            all_live,
            &mac(),
            &[],
        )
    }

    #[test]
    fn page_key_gets_its_repeats_and_release() {
        let mut keys = KeyRouter::default();
        assert_eq!(
            plain(&mut keys, Code::KeyA, true, false, false),
            Some(KeyTarget::Page(TAB_A))
        );
        assert_eq!(
            plain(&mut keys, Code::KeyA, true, true, false),
            Some(KeyTarget::Page(TAB_A))
        );
        assert_eq!(
            plain(&mut keys, Code::KeyA, false, false, false),
            Some(KeyTarget::Page(TAB_A))
        );
        // Released: a later release is no longer the page's.
        assert_eq!(plain(&mut keys, Code::KeyA, false, false, false), None);
    }

    #[test]
    fn key_pressed_while_egui_has_focus_goes_to_egui() {
        let mut keys = KeyRouter::default();
        assert_eq!(
            plain(&mut keys, Code::KeyA, true, false, true),
            Some(KeyTarget::Egui)
        );
        assert_eq!(
            plain(&mut keys, Code::KeyA, true, true, true),
            Some(KeyTarget::Egui)
        );
        assert_eq!(
            plain(&mut keys, Code::KeyA, false, false, true),
            Some(KeyTarget::Egui)
        );
    }

    /// The reviewer's Enter case: egui gets Enter, the address bar loses
    /// focus on that press, and the release must still reach egui.
    #[test]
    fn egui_gets_the_release_after_it_lost_focus() {
        let mut keys = KeyRouter::default();
        assert_eq!(
            plain(&mut keys, Code::Enter, true, false, true),
            Some(KeyTarget::Egui)
        );
        assert_eq!(
            plain(&mut keys, Code::Enter, false, false, false),
            Some(KeyTarget::Egui)
        );
        // Nothing left to deliver.
        assert_eq!(plain(&mut keys, Code::Enter, false, false, false), None);
    }

    #[test]
    fn repeat_of_an_egui_key_still_goes_to_egui_after_focus_moves() {
        let mut keys = KeyRouter::default();
        plain(&mut keys, Code::Backspace, true, false, true);
        assert_eq!(
            plain(&mut keys, Code::Backspace, true, true, false),
            Some(KeyTarget::Egui)
        );
    }

    #[test]
    fn page_never_sees_a_repeat_or_release_it_did_not_start() {
        let mut keys = KeyRouter::default();
        // Repeat with no press from this window.
        assert_eq!(plain(&mut keys, Code::KeyB, true, true, false), None);
        // A release for a key pressed elsewhere, with no egui focus.
        assert_eq!(plain(&mut keys, Code::KeyB, false, false, false), None);
    }

    #[test]
    fn a_key_held_by_the_page_stays_with_the_page_even_if_egui_gets_focus() {
        let mut keys = KeyRouter::default();
        plain(&mut keys, Code::KeyC, true, false, false);
        // Focus moved to egui while C is held: the repeat and release stay
        // with the page so it never sees half a stroke.
        assert_eq!(
            plain(&mut keys, Code::KeyC, true, true, true),
            Some(KeyTarget::Page(TAB_A))
        );
        assert_eq!(
            plain(&mut keys, Code::KeyC, false, false, true),
            Some(KeyTarget::Page(TAB_A))
        );
    }

    /// Meta pressed in tab A, then Cmd+Shift+] makes B active: the release
    /// still targets A, the tab that saw the press. B gets no lone keyup.
    #[test]
    fn a_held_key_releases_in_the_tab_that_got_its_press() {
        let mut keys = KeyRouter::default();
        let meta = Code::MetaLeft;
        assert_eq!(
            keys.route(
                stroke(meta, Modifiers::empty(), true, false),
                false,
                Some(TAB_A),
                all_live,
                &mac(),
                &[],
            ),
            Some(KeyTarget::Page(TAB_A))
        );
        // B is now active; a repeat of the held key still goes to A.
        assert_eq!(
            keys.route(
                stroke(meta, Modifiers::empty(), true, true),
                false,
                Some(TAB_B),
                all_live,
                &mac(),
                &[],
            ),
            Some(KeyTarget::Page(TAB_A))
        );
        assert_eq!(
            keys.route(
                stroke(meta, Modifiers::empty(), false, false),
                false,
                Some(TAB_B),
                all_live,
                &mac(),
                &[],
            ),
            Some(KeyTarget::Page(TAB_A))
        );
        // The release ended the hold: nothing more goes anywhere.
        assert_eq!(
            keys.route(
                stroke(meta, Modifiers::empty(), false, false),
                false,
                Some(TAB_B),
                all_live,
                &mac(),
                &[],
            ),
            None
        );
    }

    /// A held key whose tab closed is dropped: its release goes nowhere and
    /// a fresh press goes to the active tab.
    #[test]
    fn a_held_key_is_dropped_when_its_tab_closes() {
        let mut keys = KeyRouter::default();
        plain(&mut keys, Code::KeyQ, true, false, false);
        let tab_a_gone = |tab: TabId| tab != TAB_A;
        assert_eq!(
            keys.route(
                stroke(Code::KeyQ, Modifiers::empty(), false, false),
                false,
                Some(TAB_B),
                tab_a_gone,
                &mac(),
                &[],
            ),
            None
        );

        plain(&mut keys, Code::KeyQ, true, false, false);
        assert_eq!(
            keys.route(
                stroke(Code::KeyQ, Modifiers::empty(), true, true),
                false,
                Some(TAB_B),
                tab_a_gone,
                &mac(),
                &[],
            ),
            None,
            "a repeat of a key whose tab closed is not delivered"
        );
        assert_eq!(
            keys.route(
                stroke(Code::KeyQ, Modifiers::empty(), true, false),
                false,
                Some(TAB_B),
                tab_a_gone,
                &mac(),
                &[],
            ),
            Some(KeyTarget::Page(TAB_B)),
            "a fresh press goes to the active tab"
        );
    }

    /// Focus lost with A held in the page and Enter held in egui: the
    /// window gets A back, with its tab, to release there; Enter is
    /// egui's to forget. Afterwards neither release is anyone's.
    #[test]
    fn losing_focus_hands_back_the_keys_the_page_holds() {
        let mut keys = KeyRouter::default();
        plain(&mut keys, Code::KeyA, true, false, false);
        plain(&mut keys, Code::Enter, true, false, true);
        assert_eq!(keys.release_all(), [(Code::KeyA, TAB_A)]);
        assert_eq!(plain(&mut keys, Code::KeyA, false, false, false), None);
        assert_eq!(plain(&mut keys, Code::Enter, false, false, false), None);
        assert!(keys.release_all().is_empty());
    }

    /// Holding Cmd+T over the page opens one tab: the press is a command,
    /// and its repeats and release reach neither the page nor egui.
    #[test]
    fn a_command_chord_never_reaches_the_page() {
        let mut keys = KeyRouter::default();
        assert_eq!(
            cmd(&mut keys, Code::KeyT, true, false, false),
            Some(KeyTarget::Command(CommandKind::NewTab))
        );
        assert_eq!(cmd(&mut keys, Code::KeyT, true, true, false), None);
        assert_eq!(cmd(&mut keys, Code::KeyT, false, false, false), None);
    }

    /// A lost release left T with the page; a fresh Cmd+T press still fires
    /// the command and takes T away from the page, so the page never sees
    /// the chord's repeats or release.
    #[test]
    fn a_command_takes_its_key_back_from_the_page() {
        let mut keys = KeyRouter::default();
        plain(&mut keys, Code::KeyT, true, false, false);
        assert_eq!(
            cmd(&mut keys, Code::KeyT, true, false, false),
            Some(KeyTarget::Command(CommandKind::NewTab))
        );
        assert_eq!(cmd(&mut keys, Code::KeyT, true, true, false), None);
        assert_eq!(cmd(&mut keys, Code::KeyT, false, false, false), None);
    }

    /// Cmd+T in the address bar opens a tab; Cmd+A stays egui's select-all.
    #[test]
    fn primary_chords_fire_while_egui_has_focus() {
        let mut keys = KeyRouter::default();
        assert_eq!(
            cmd(&mut keys, Code::KeyT, true, false, true),
            Some(KeyTarget::Command(CommandKind::NewTab))
        );
        assert_eq!(
            cmd(&mut keys, Code::KeyA, true, false, true),
            Some(KeyTarget::Egui)
        );
    }

    /// The view with the keyboard gets a command's key first when the
    /// engine can say the page left it alone; nobody does otherwise.
    #[test]
    fn a_commands_key_goes_to_the_page_first_only_where_the_page_can_answer() {
        let find = CommandKind::Find;
        assert_eq!(
            page_first(find, true, false, Some(TAB_A), None),
            Some(TAB_A)
        );
        // The side panel's page, while it has the keyboard, even beside a
        // tab the chrome draws over.
        assert_eq!(
            page_first(find, true, false, Some(PANEL), Some(TAB_A)),
            Some(PANEL)
        );
        // An engine that never says a key was left alone.
        assert_eq!(page_first(find, false, false, Some(TAB_A), None), None);
        // A field of the chrome, or a prompt, has the keyboard.
        assert_eq!(page_first(find, true, true, Some(TAB_A), None), None);
        // A crash panel or a block page covers the page: its keys are
        // dropped, so it could never answer.
        assert_eq!(
            page_first(find, true, false, Some(TAB_A), Some(TAB_A)),
            None
        );
        assert_eq!(page_first(find, true, false, None, None), None);
        // Diagnostics must open over a page that takes every key, or
        // never answers.
        assert_eq!(
            page_first(CommandKind::Diagnostics, true, false, Some(TAB_A), None),
            None
        );
        // A reserved command is never the page's to take.
        for kind in CommandKind::ALL {
            assert_eq!(
                page_first(kind, true, false, Some(TAB_A), None).is_none(),
                kind.reserved(),
                "{kind:?}"
            );
        }
    }

    /// Cmd+F held back for the page: the page gets the press, the
    /// repeats and the release like any key of its own, and the command
    /// runs when the engine says the page left the press alone, once.
    #[test]
    fn a_command_held_back_runs_when_the_page_leaves_its_key_alone() {
        let mut keys = KeyRouter::default();
        assert_eq!(
            cmd(&mut keys, Code::KeyF, true, false, false),
            Some(KeyTarget::Command(CommandKind::Find))
        );
        keys.hold_back(Code::KeyF, TAB_A, CommandKind::Find);
        assert_eq!(
            cmd(&mut keys, Code::KeyF, true, true, false),
            Some(KeyTarget::Page(TAB_A))
        );
        assert_eq!(keys.left_alone(Code::KeyF, TAB_A), Some(CommandKind::Find));
        // The repeats are left alone too: the command does not run again.
        assert_eq!(keys.left_alone(Code::KeyF, TAB_A), None);
        assert_eq!(
            cmd(&mut keys, Code::KeyF, false, false, false),
            Some(KeyTarget::Page(TAB_A))
        );
    }

    /// The engine's word comes after a round trip to the page: a quick
    /// tap is released before it, and the command still runs.
    #[test]
    fn a_command_held_back_outlives_its_keys_release() {
        let mut keys = KeyRouter::default();
        cmd(&mut keys, Code::KeyF, true, false, false);
        keys.hold_back(Code::KeyF, TAB_A, CommandKind::Find);
        cmd(&mut keys, Code::KeyF, false, false, false);
        assert_eq!(keys.left_alone(Code::KeyF, TAB_A), Some(CommandKind::Find));
    }

    /// The page took Cmd+F for itself, so nothing was said. A plain F
    /// typed afterwards, which the page leaves alone, must not run the
    /// command that was held for the chord.
    #[test]
    fn a_later_press_of_the_key_forgets_the_command_held_for_it() {
        let mut keys = KeyRouter::default();
        cmd(&mut keys, Code::KeyF, true, false, false);
        keys.hold_back(Code::KeyF, TAB_A, CommandKind::Find);
        cmd(&mut keys, Code::KeyF, false, false, false);
        assert_eq!(
            plain(&mut keys, Code::KeyF, true, false, false),
            Some(KeyTarget::Page(TAB_A))
        );
        assert_eq!(keys.left_alone(Code::KeyF, TAB_A), None);
    }

    /// Only the view that was sent the press answers for it, and a key
    /// nobody held a command for runs nothing.
    #[test]
    fn a_key_left_alone_runs_only_the_command_held_for_that_view() {
        let mut keys = KeyRouter::default();
        assert_eq!(keys.left_alone(Code::KeyF, TAB_A), None);
        cmd(&mut keys, Code::KeyF, true, false, false);
        keys.hold_back(Code::KeyF, TAB_A, CommandKind::Find);
        assert_eq!(keys.left_alone(Code::KeyF, TAB_B), None);
        assert_eq!(keys.left_alone(Code::KeyG, TAB_A), None);
        assert_eq!(keys.left_alone(Code::KeyF, TAB_A), Some(CommandKind::Find));
    }

    /// The window lost the keyboard before the page answered: the page
    /// gets its key released, and an answer that comes late opens nothing
    /// in a window nobody is typing in.
    #[test]
    fn losing_focus_forgets_the_commands_held_back() {
        let mut keys = KeyRouter::default();
        cmd(&mut keys, Code::KeyF, true, false, false);
        keys.hold_back(Code::KeyF, TAB_A, CommandKind::Find);
        assert_eq!(keys.release_all(), [(Code::KeyF, TAB_A)]);
        assert_eq!(keys.left_alone(Code::KeyF, TAB_A), None);
    }

    fn claude() -> [ExtensionChord<'static>; 1] {
        [ExtensionChord {
            chord: KeyChord::new(Modifiers::META, Code::KeyE),
            extension: "claude",
            name: "toggle-side-panel",
        }]
    }

    /// Cmd+E is an extension's: the press is its command, and neither the
    /// page nor egui sees the press, the repeats or the release.
    #[test]
    fn an_extensions_chord_is_its_command_and_never_reaches_the_page() {
        let mut keys = KeyRouter::default();
        let mut route = |pressed, repeat| {
            keys.route(
                stroke(Code::KeyE, Modifiers::META, pressed, repeat),
                false,
                Some(TAB_A),
                all_live,
                &mac(),
                &claude(),
            )
        };
        assert_eq!(
            route(true, false),
            Some(KeyTarget::ExtensionCommand {
                extension: "claude".to_string(),
                name: "toggle-side-panel".to_string(),
            })
        );
        assert_eq!(route(true, true), None);
        assert_eq!(route(false, false), None);
    }

    /// An extension that declares Cmd+T gets nothing: the keymap's New
    /// tab runs.
    #[test]
    fn an_extension_chord_loses_to_the_keymap() {
        let mut keys = KeyRouter::default();
        let greedy = [ExtensionChord {
            chord: KeyChord::new(Modifiers::META, Code::KeyT),
            extension: "greedy",
            name: "grab",
        }];
        assert_eq!(
            keys.route(
                stroke(Code::KeyT, Modifiers::META, true, false),
                false,
                Some(TAB_A),
                all_live,
                &mac(),
                &greedy,
            ),
            Some(KeyTarget::Command(CommandKind::NewTab))
        );
    }

    /// The keyboard is the panel's only after a click in it and only
    /// while that same panel is the one drawn; otherwise the active tab
    /// has it.
    #[test]
    fn the_keyboard_is_the_panels_only_while_that_panel_is_shown() {
        // No click in a panel yet.
        assert_eq!(keyboard_view(Some(TAB_A), None, Some(PANEL)), Some(TAB_A));
        // Clicked in, still shown.
        assert_eq!(
            keyboard_view(Some(TAB_A), Some(PANEL), Some(PANEL)),
            Some(PANEL)
        );
        // Another panel is shown now, or none (closed, full screen).
        assert_eq!(
            keyboard_view(Some(TAB_A), Some(PANEL), Some(TabId(10))),
            Some(TAB_A)
        );
        assert_eq!(keyboard_view(Some(TAB_A), Some(PANEL), None), Some(TAB_A));
        // A window with no model has nobody to type to.
        assert_eq!(keyboard_view(None, None, None), None);
    }

    /// A panel the model has dropped (its page closed or crashed) is still
    /// the one the window drew, until the next frame; no input may reach it
    /// in that interval, and the keyboard it had goes back to the tab.
    #[test]
    fn a_drawn_panel_view_the_model_no_longer_has_is_routed_to_by_nothing() {
        assert_eq!(
            drawn_panel_view(Some(PANEL), |view| view == PANEL),
            Some(PANEL)
        );
        assert_eq!(drawn_panel_view(Some(PANEL), |_| false), None);
        assert_eq!(drawn_panel_view(None, |_| true), None);
        let shown = drawn_panel_view(Some(PANEL), |_| false);
        assert_eq!(keyboard_view(Some(TAB_A), Some(PANEL), shown), Some(TAB_A));
    }

    #[test]
    fn keys_go_to_the_panel_while_it_has_the_keyboard() {
        let mut keys = KeyRouter::default();
        let keyboard = keyboard_view(Some(TAB_A), Some(PANEL), Some(PANEL));
        let mut route = |pressed, repeat| {
            keys.route(
                stroke(Code::KeyA, Modifiers::empty(), pressed, repeat),
                false,
                keyboard,
                all_live,
                &mac(),
                &[],
            )
        };
        assert_eq!(route(true, false), Some(KeyTarget::Page(PANEL)));
        assert_eq!(route(true, true), Some(KeyTarget::Page(PANEL)));
        assert_eq!(route(false, false), Some(KeyTarget::Page(PANEL)));
    }

    /// The bare Diagnostics chord is typed in a field while the panel is
    /// shut, and closes the panel once the window says it is open.
    #[test]
    fn the_diagnostics_chord_closes_the_open_panel_through_the_router() {
        let f12 = KeyChord::new(Modifiers::empty(), Code::F12);
        let mut keymap = mac();
        keymap.set_chords(CommandKind::Diagnostics, &[f12]);
        let mut keys = KeyRouter::default();
        let route = |keys: &mut KeyRouter, pressed| {
            keys.route(
                stroke(Code::F12, Modifiers::empty(), pressed, false),
                true,
                Some(TAB_A),
                all_live,
                &keymap,
                &[],
            )
        };
        assert_eq!(route(&mut keys, true), Some(KeyTarget::Egui));
        assert_eq!(route(&mut keys, false), Some(KeyTarget::Egui));
        keys.set_panel_open(true);
        assert_eq!(
            route(&mut keys, true),
            Some(KeyTarget::Command(CommandKind::Diagnostics))
        );
    }

    /// Cmd+T with the keyboard in the panel still opens a tab, and the
    /// panel's page never sees the T.
    #[test]
    fn a_keymap_chord_fires_whichever_view_has_the_keyboard() {
        let mut keys = KeyRouter::default();
        let mut route = |pressed, repeat| {
            keys.route(
                stroke(Code::KeyT, Modifiers::META, pressed, repeat),
                false,
                Some(PANEL),
                all_live,
                &mac(),
                &claude(),
            )
        };
        assert_eq!(
            route(true, false),
            Some(KeyTarget::Command(CommandKind::NewTab))
        );
        assert_eq!(route(true, true), None);
        assert_eq!(route(false, false), None);
    }

    /// A key pressed in the panel, then a click in the page: the release
    /// goes to the panel's view, which saw the press, and the next press
    /// to the tab.
    #[test]
    fn a_key_held_in_the_panel_releases_there_after_the_page_takes_the_keyboard() {
        let mut keys = KeyRouter::default();
        let mut route = |code, pressed, keyboard| {
            keys.route(
                stroke(code, Modifiers::empty(), pressed, false),
                false,
                keyboard,
                all_live,
                &mac(),
                &[],
            )
        };
        assert_eq!(
            route(Code::ShiftLeft, true, Some(PANEL)),
            Some(KeyTarget::Page(PANEL))
        );
        assert_eq!(
            route(Code::KeyB, true, Some(TAB_A)),
            Some(KeyTarget::Page(TAB_A))
        );
        assert_eq!(
            route(Code::ShiftLeft, false, Some(TAB_A)),
            Some(KeyTarget::Page(PANEL))
        );
    }

    /// The panel closed with a key down in it: the liveness test says the
    /// view is gone, so the release goes nowhere.
    #[test]
    fn a_key_held_in_a_panel_that_closed_is_dropped() {
        let mut keys = KeyRouter::default();
        keys.route(
            stroke(Code::KeyA, Modifiers::empty(), true, false),
            false,
            Some(PANEL),
            all_live,
            &mac(),
            &[],
        );
        let panel_gone = |view: TabId| view != PANEL;
        assert_eq!(
            keys.route(
                stroke(Code::KeyA, Modifiers::empty(), false, false),
                false,
                Some(TAB_A),
                panel_gone,
                &mac(),
                &[],
            ),
            None
        );
    }

    #[test]
    fn nothing_is_shown_or_hidden_while_the_same_panel_stays() {
        assert_eq!(panel_transition(None, None), PanelTransition::default());
        assert_eq!(
            panel_transition(Some(PANEL), Some(PANEL)),
            PanelTransition::default()
        );
    }

    #[test]
    fn a_panel_that_appears_is_shown_and_one_that_goes_is_hidden() {
        assert_eq!(
            panel_transition(None, Some(PANEL)),
            PanelTransition {
                hide: None,
                show: Some(PANEL),
            }
        );
        // Closed, or the window went full screen, or got too narrow.
        assert_eq!(
            panel_transition(Some(PANEL), None),
            PanelTransition {
                hide: Some(PANEL),
                show: None,
            }
        );
    }

    /// A tab switch from a tab with its own panel to another with its
    /// own: one view out, the other in.
    #[test]
    fn switching_between_two_panels_hides_one_and_shows_the_other() {
        assert_eq!(
            panel_transition(Some(PANEL), Some(TabId(10))),
            PanelTransition {
                hide: Some(PANEL),
                show: Some(TabId(10)),
            }
        );
    }

    #[test]
    fn content_size_covers_the_same_pixel_edges_as_the_blit() {
        // Edges 20.4 and 30.6 round to 20 and 31: eleven rows, starting at 20.
        let rect = Rect::from_min_max(pos2(0.5, 20.4), pos2(10.5, 30.6));
        let (top, size) = content_pixels(rect, 1.0);
        assert_eq!(top, 20.0);
        assert_eq!(size, PhysicalSize::new(10, 11));
    }

    #[test]
    fn content_scales_with_pixels_per_point() {
        // 40.2 * 2 = 80.4 -> 80; 300.6 * 2 = 601.2 -> 601.
        let rect = Rect::from_min_max(pos2(0.0, 40.2), pos2(100.0, 300.6));
        let (top, size) = content_pixels(rect, 2.0);
        assert_eq!(top, 80.0);
        assert_eq!(size, PhysicalSize::new(200, 521));
    }

    #[test]
    fn content_is_never_zero_sized() {
        let rect = Rect::from_min_max(pos2(5.0, 5.0), pos2(5.0, 5.0));
        let (_, size) = content_pixels(rect, 1.0);
        assert_eq!(size, PhysicalSize::new(1, 1));
    }

    /// A content area under an 80-point chrome in a 1024 by 768 window.
    fn content() -> Rect {
        Rect::from_min_max(pos2(0.0, 80.0), pos2(1024.0, 768.0))
    }

    fn no_store_item(_: &url::Url) -> Option<String> {
        None
    }

    /// An engine with extensions and side panels, and one without the
    /// panels.
    const PANELS: ExtensionSupport = ExtensionSupport {
        store_name: "Test Store",
        store_url: "https://store.example/",
        store_item_id: no_store_item,
        side_panels: true,
    };
    const NO_PANELS: ExtensionSupport = ExtensionSupport {
        side_panels: false,
        ..PANELS
    };

    /// `ext`'s panel, rendered by view 90.
    fn side_panel() -> osmena_core::extension::SidePanel {
        osmena_core::extension::SidePanel {
            extension: "ext".to_string(),
            page: "panel.html".to_string(),
            view: TabId(90),
        }
    }

    #[test]
    fn a_panel_is_drawn_only_out_of_full_screen_on_an_engine_with_side_panels() {
        let address = url::Url::parse("https://a.example/").expect("test URL parses");
        let mut w = Window::with_tab(
            osmena_core::WindowId(1),
            osmena_core::Tab::new(TabId(1), address),
        );
        // No panel in the model: nothing to draw on any engine.
        assert!(!panel_shown(&w, Some(&PANELS)));
        w.panel = Some(side_panel());
        assert!(panel_shown(&w, Some(&PANELS)));
        // An engine without side panels, or without extensions at all.
        assert!(!panel_shown(&w, Some(&NO_PANELS)));
        assert!(!panel_shown(&w, None));
        // Full screen shows the page alone; leaving it brings the panel
        // back, since the model kept it.
        w.fullscreen = true;
        assert!(!panel_shown(&w, Some(&PANELS)));
        w.fullscreen = false;
        assert!(panel_shown(&w, Some(&PANELS)));
        // The active tab's own panel counts as much as the window's.
        w.panel = None;
        w.tabs[0].panel = Some(side_panel());
        assert!(panel_shown(&w, Some(&PANELS)));
        // What the predicate feeds: no panel rectangle without it.
        assert!(split_content(content(), false).panel.is_none());
        assert!(split_content(content(), true).panel.is_some());
    }

    #[test]
    fn a_window_without_a_shown_panel_gives_the_page_everything() {
        assert_eq!(
            split_content(content(), false),
            ContentSplit {
                page: content(),
                panel: None,
            }
        );
    }

    #[test]
    fn a_shown_panel_takes_a_fixed_width_on_the_right_under_its_header() {
        assert_eq!(
            split_content(content(), true),
            ContentSplit {
                page: Rect::from_min_max(pos2(0.0, 80.0), pos2(664.0, 768.0)),
                panel: Some(PanelRects {
                    header: Rect::from_min_max(pos2(664.0, 80.0), pos2(1024.0, 116.0)),
                    view: Rect::from_min_max(pos2(664.0, 116.0), pos2(1024.0, 768.0)),
                }),
            }
        );
    }

    #[test]
    fn a_content_area_too_narrow_for_page_and_panel_shows_no_panel() {
        // 360 for the panel and 320 for the page: 680 is the least.
        let narrow = Rect::from_min_max(pos2(0.0, 80.0), pos2(679.0, 768.0));
        assert_eq!(
            split_content(narrow, true),
            ContentSplit {
                page: narrow,
                panel: None,
            }
        );
        let just_enough = Rect::from_min_max(pos2(0.0, 80.0), pos2(680.0, 768.0));
        let split = split_content(just_enough, true);
        assert_eq!(split.page.width(), 320.0);
        assert!(split.panel.is_some());
    }

    #[test]
    fn a_content_area_shorter_than_the_header_gives_the_view_no_height() {
        let short = Rect::from_min_max(pos2(0.0, 80.0), pos2(1024.0, 100.0));
        let panel = split_content(short, true).panel.expect("wide enough");
        assert_eq!(panel.header.max.y, 100.0);
        assert_eq!(panel.view.height(), 0.0);
    }

    /// The page's right edge and the panel's left are one pixel column,
    /// and the header's foot and the view's top one pixel row, whatever
    /// the scale: no gap and no overlap between the three rectangles.
    #[test]
    fn the_page_and_the_panel_share_their_pixel_edges_at_fractional_scales() {
        let content = Rect::from_min_max(pos2(0.0, 80.4), pos2(1023.6, 767.2));
        for ppp in [1.0, 1.25, 1.5, 1.75, 2.0] {
            let split = split_content(content, true);
            let panel = split.panel.expect("wide enough");
            let page = view_pixels(split.page, ppp);
            let header = view_pixels(panel.header, ppp);
            let view = view_pixels(panel.view, ppp);
            assert_eq!(page.left, 0.0, "at {ppp}");
            assert_eq!(page.left + page.size.width as f32, view.left, "at {ppp}");
            assert_eq!(header.left, view.left, "at {ppp}");
            assert_eq!(header.top, page.top, "at {ppp}");
            assert_eq!(header.top + header.size.height as f32, view.top, "at {ppp}");
            assert_eq!(
                view.left + view.size.width as f32,
                (content.max.x * ppp).round(),
                "at {ppp}"
            );
            assert_eq!(
                view.top + view.size.height as f32,
                (content.max.y * ppp).round(),
                "at {ppp}"
            );
        }
    }

    #[test]
    fn view_pixels_gives_the_top_left_and_the_size_on_the_pixel_grid() {
        // 664 * 1.5 = 996; 116 * 1.5 = 174; 1024 * 1.5 = 1536; 768 * 1.5 = 1152.
        let rect = Rect::from_min_max(pos2(664.0, 116.0), pos2(1024.0, 768.0));
        assert_eq!(
            view_pixels(rect, 1.5),
            ViewPixels {
                left: 996.0,
                top: 174.0,
                size: PhysicalSize::new(540, 978),
            }
        );
        // The page area's top and size are the same arithmetic.
        assert_eq!(
            content_pixels(rect, 1.5),
            (174.0, PhysicalSize::new(540, 978))
        );
    }

    /// A pointer position in the window, seen from a view: from the
    /// view's own top left, and negative once a drag has left it to the
    /// left or upward.
    #[test]
    fn a_point_in_the_window_becomes_the_views_own_point() {
        let view = ViewPixels {
            left: 664.0,
            top: 116.0,
            size: PhysicalSize::new(360, 652),
        };
        assert_eq!(view.local(664.0, 116.0), (0.0, 0.0));
        assert_eq!(view.local(700.0, 200.0), (36.0, 84.0));
        assert_eq!(view.local(600.0, 100.0), (-64.0, -16.0));
    }

    #[test]
    fn the_pointer_is_classified_by_the_rectangle_it_is_over() {
        let panel = Some(ViewPixels {
            left: 664.0,
            top: 116.0,
            size: PhysicalSize::new(360, 652),
        });
        // Above the content area it is the chrome, panel or not.
        assert_eq!(
            content_region(300.0, 79.0, 80.0, panel),
            ContentRegion::Chrome
        );
        assert_eq!(
            content_region(700.0, 79.0, 80.0, panel),
            ContentRegion::Chrome
        );
        // Left of the panel, the page; the boundary column is the panel's.
        assert_eq!(
            content_region(663.0, 300.0, 80.0, panel),
            ContentRegion::Page
        );
        assert_eq!(
            content_region(664.0, 300.0, 80.0, panel),
            ContentRegion::Panel
        );
        // The header strip above the view.
        assert_eq!(
            content_region(700.0, 80.0, 80.0, panel),
            ContentRegion::PanelHeader
        );
        assert_eq!(
            content_region(700.0, 115.0, 80.0, panel),
            ContentRegion::PanelHeader
        );
        assert_eq!(
            content_region(700.0, 116.0, 80.0, panel),
            ContentRegion::Panel
        );
        // With no panel drawn the whole width is the page's.
        assert_eq!(
            content_region(700.0, 300.0, 80.0, None),
            ContentRegion::Page
        );
    }
}
