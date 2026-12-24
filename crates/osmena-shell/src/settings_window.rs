//! The settings window: a winit window with egui only (no tabs). It edits
//! `Settings` and the `Keymap` in place and reports when they should be
//! saved. The shortcut editor works like a game's controls screen: every
//! action has a primary and a secondary slot; clicking a slot captures
//! the next key chord, which is taken from whatever action held it.

use std::time::Instant;

use egui_glow::EguiGlow;
use osmena_chrome::chrome::{self, Palette, describe_chord, location_input_to_url};
use osmena_chrome::input::{self, KeyRoute};
use osmena_chrome::keyboard_types::{Code, Modifiers};
use osmena_chrome::{icon, keyutils, theme};
use osmena_core::extension::{ExtensionCommand, ShortcutVerdict, shortcut_verdict};
use osmena_core::{
    BlockedSites, BookmarksFile, Brand, Channel, Command, CommandKind, DefaultBrowser, Extension,
    ExtensionSource, ExtensionSupport, KeyChord, Keymap, Platform, Settings, ShortcutsOff,
    UpdateSource, UpdateStatus,
};
use osmena_engine::{Engine, EngineError, PhysicalSize, Surface};
use winit::dpi::LogicalSize;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::ModifiersState;
use winit::raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use winit::window::Window;

use crate::repaint::RepaintSchedule;

#[derive(Debug, PartialEq, Eq)]
pub enum SettingsOutcome {
    Nothing,
    /// Something was committed: `settings` says the settings changed (an
    /// edited field lost focus, or a checkbox toggled) and should be
    /// persisted and applied; `keymap` says a shortcut changed and the
    /// keymap should be persisted.
    Changed {
        settings: bool,
        keymap: bool,
    },
    /// The user closed the window; the caller should drop it, saving the
    /// settings first if `save` (an edit was still uncommitted).
    Close {
        save: bool,
    },
    /// A keymap chord fired while this window had focus. The caller
    /// handles app-level kinds (quit, new window); window kinds close this
    /// window.
    Shortcut(CommandKind),
}

pub struct SettingsWindow<S: Surface> {
    /// A text field was edited and has not lost focus yet.
    dirty: bool,
    modifiers: ModifiersState,
    /// The shortcut slot waiting for a key chord, if any: the action and
    /// its slot (0 is primary).
    capture: Option<(CommandKind, usize)>,
    /// What the last rebinding did besides binding, shown under the table
    /// until the next one.
    notice: Option<String>,
    /// The extensions section's "install from the store" field.
    store_input: String,
    /// What the store field's last attempt said, if it failed.
    store_notice: Option<String>,
    /// The blocked-sites section's add field.
    block_input: String,
    /// What that field's last attempt said, if it failed.
    block_notice: Option<String>,
    /// Commands the sections issued (extensions, updates, bookmarks,
    /// downloads, blocked sites and the rest), taken by the app after
    /// each event.
    commands: Vec<Command>,
    /// The product, for the Updates section.
    brand: &'static Brand,
    /// When egui wants the next frame.
    repaints: RepaintSchedule,
    egui: EguiGlow,
    surface: S,
    // Dropped last, after the GL state that depends on it.
    window: Window,
}

/// What one frame of the form did.
#[derive(Default)]
struct FormActivity {
    /// Some text changed under the cursor.
    edited: bool,
    /// A field lost focus or a checkbox toggled: time to save.
    committed: bool,
    /// A shortcut was cleared or the keymap reset.
    keymap_changed: bool,
}

/// What a key press does while a shortcut slot is capturing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CaptureAction {
    /// A modifier on its own: keep waiting for the rest of the chord.
    Ignore,
    /// Escape: leave the slot as it was.
    Cancel,
    /// Backspace or Delete: empty the slot.
    Clear,
    Bind(KeyChord),
}

impl<S: Surface> SettingsWindow<S> {
    pub fn open<E: Engine<Surface = S>>(
        event_loop: &ActiveEventLoop,
        engine: &E,
        brand: &'static Brand,
    ) -> Result<SettingsWindow<S>, EngineError> {
        let attributes = Window::default_attributes()
            .with_title(format!("{} Settings", brand.name))
            .with_inner_size(LogicalSize::new(640.0, 680.0))
            .with_min_inner_size(LogicalSize::new(420.0, 320.0))
            .with_window_icon(icon::window_icon(brand));
        let window = event_loop
            .create_window(attributes)
            .map_err(|e| EngineError(format!("creating settings window: {e}")))?;
        let size = window.inner_size();
        let size = PhysicalSize::new(size.width.max(1), size.height.max(1));
        let display_handle = event_loop
            .display_handle()
            .map_err(|e| EngineError(format!("display handle: {e}")))?;
        let window_handle = window
            .window_handle()
            .map_err(|e| EngineError(format!("window handle: {e}")))?;
        let surface = engine.open_surface(display_handle, window_handle, size)?;
        surface.make_current()?;
        let egui = EguiGlow::new(event_loop, surface.gl(), None, None, false);
        theme::install(&egui.egui_ctx);
        let repaints = RepaintSchedule::install(&egui.egui_ctx, &window);
        Ok(SettingsWindow {
            dirty: false,
            modifiers: ModifiersState::default(),
            capture: None,
            notice: None,
            store_input: String::new(),
            store_notice: None,
            block_input: String::new(),
            block_notice: None,
            commands: Vec::new(),
            brand,
            repaints,
            egui,
            surface,
            window,
        })
    }

    pub fn request_redraw(&self) {
        self.window.request_redraw();
    }

    /// The native window has keyboard focus.
    pub fn has_focus(&self) -> bool {
        self.window.has_focus()
    }

    /// Hand egui input events it did not get from the window (an editing
    /// command from the menu bar, as the key presses it stands for).
    pub fn inject_egui_events(&mut self, events: Vec<egui::Event>) {
        self.egui.egui_winit.egui_input_mut().events.extend(events);
        self.window.request_redraw();
    }

    /// Request a redraw if egui wants one now, and return when it wants
    /// the next one otherwise, for the event loop to wait until.
    pub fn redraw_deadline(&mut self) -> Option<Instant> {
        self.repaints.poll(&self.window)
    }

    /// The commands the extensions and updates sections issued since
    /// the last call.
    pub fn take_commands(&mut self) -> Vec<Command> {
        std::mem::take(&mut self.commands)
    }

    pub fn winit_id(&self) -> winit::window::WindowId {
        self.window.id()
    }

    pub fn focus(&self) {
        self.window.focus_window();
    }

    /// True if an edit has not been saved yet.
    pub fn needs_save(&self) -> bool {
        self.dirty
    }

    /// Handle one winit event. `extensions` and `support` feed the
    /// extensions section, shown only when the engine has extensions.
    /// `blocked` is the profile's blocked sites, read-only; the section's
    /// changes are commands. `update` and `can_update` feed the Updates
    /// section: where the browser is with updates, and whether this build
    /// can update itself at all. `update_channel` is the channel the browser
    /// follows, for the Channel row. `default_browser` feeds the Default browser
    /// section, shown only where the system has one to choose.
    #[allow(clippy::too_many_arguments)]
    pub fn handle_event(
        &mut self,
        event: &WindowEvent,
        settings: &mut Settings,
        keymap: &mut Keymap,
        extensions: &[Extension],
        support: Option<&ExtensionSupport>,
        blocked: &BlockedSites,
        update: &UpdateStatus,
        update_channel: Channel,
        can_update: bool,
        can_download: bool,
        default_browser: DefaultBrowser,
    ) -> SettingsOutcome {
        match event {
            WindowEvent::CloseRequested => {
                // The fields may still hold a typed value that never lost
                // focus; store its normalised form before the caller saves.
                if self.dirty {
                    normalise_url_setting(&mut settings.homepage);
                    normalise_url_setting(&mut settings.new_tab_url);
                }
                return on_close(self.dirty);
            }
            WindowEvent::Resized(size) => {
                self.surface
                    .resize(PhysicalSize::new(size.width.max(1), size.height.max(1)));
                self.window.request_redraw();
            }
            WindowEvent::RedrawRequested if !self.repaints.admit() => {}
            WindowEvent::RedrawRequested => {
                let updates = UpdatesSection {
                    brand: self.brand,
                    status: update,
                    channel: update_channel,
                    can_update,
                };
                let activity = self.frame(
                    settings,
                    keymap,
                    extensions,
                    support,
                    blocked,
                    updates,
                    can_download,
                    default_browser,
                );
                let (dirty, outcome) = after_frame(self.dirty, activity);
                self.dirty = dirty;
                return outcome;
            }
            WindowEvent::Focused(false) => {
                // A click elsewhere ends a capture.
                self.capture = None;
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                self.modifiers = modifiers.state();
            }
            WindowEvent::KeyboardInput { event: key, .. } => {
                let key_input = keyutils::key_input_from_winit(key, self.modifiers);
                if let Some((kind, slot)) = self.capture {
                    // Every key belongs to the capture while it lasts, so
                    // neither egui nor the keymap acts on it.
                    if key.state == ElementState::Pressed && !key.repeat {
                        let outcome = self.capture_key(
                            kind,
                            slot,
                            key_input.code,
                            key_input.modifiers,
                            keymap,
                        );
                        self.window.request_redraw();
                        return outcome;
                    }
                    return SettingsOutcome::Nothing;
                }
                let route = input::route_key(
                    self.egui.egui_ctx.egui_wants_keyboard_input(),
                    key.state == ElementState::Pressed,
                    key.repeat,
                    key_input.modifiers,
                    key_input.code,
                    keymap,
                    &[],
                );
                if let KeyRoute::Command(kind) = route {
                    return SettingsOutcome::Shortcut(kind);
                }
            }
            _ => {}
        }
        let response = self.egui.on_window_event(&self.window, event);
        if response.repaint {
            self.window.request_redraw();
        }
        SettingsOutcome::Nothing
    }

    /// A key pressed while `slot` of `kind` is capturing.
    fn capture_key(
        &mut self,
        kind: CommandKind,
        slot: usize,
        code: Code,
        modifiers: Modifiers,
        keymap: &mut Keymap,
    ) -> SettingsOutcome {
        match capture_action(code, modifiers) {
            CaptureAction::Ignore => SettingsOutcome::Nothing,
            CaptureAction::Cancel => {
                self.capture = None;
                SettingsOutcome::Nothing
            }
            CaptureAction::Clear => {
                keymap.set_slot(kind, slot, None);
                self.capture = None;
                self.notice = None;
                SettingsOutcome::Changed {
                    settings: false,
                    keymap: true,
                }
            }
            CaptureAction::Bind(chord) => {
                let displaced = keymap.set_slot(kind, slot, Some(chord));
                self.notice = binding_notice(chord, displaced);
                self.capture = None;
                SettingsOutcome::Changed {
                    settings: false,
                    keymap: true,
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn frame(
        &mut self,
        settings: &mut Settings,
        keymap: &mut Keymap,
        extensions: &[Extension],
        support: Option<&ExtensionSupport>,
        blocked: &BlockedSites,
        updates: UpdatesSection<'_>,
        can_download: bool,
        default_browser: DefaultBrowser,
    ) -> FormActivity {
        let mut activity = FormActivity::default();
        let mut update_commands = Vec::new();
        let Self {
            egui,
            window,
            capture,
            notice,
            store_input,
            store_notice,
            block_input,
            block_notice,
            commands,
            ..
        } = self;
        let mut extensions_section = support.map(|support| ExtensionsSection {
            extensions,
            support,
            store_input,
            store_notice,
            commands,
        });
        let mut blocked_section = BlockedSection {
            blocked,
            input: block_input,
            notice: block_notice,
        };
        theme::tint(&egui.egui_ctx, settings.chrome_color);
        egui.run(window, |ui| {
            activity = draw_settings(
                ui,
                settings,
                keymap,
                capture,
                notice,
                extensions_section.as_mut(),
                &mut blocked_section,
                updates,
                &mut update_commands,
                can_download,
                default_browser,
            );
        });
        // The extensions section borrowed `commands`; it is done with it.
        let _ = extensions_section;
        self.commands.extend(update_commands);
        self.surface.begin_frame();
        // egui_glow paints over whatever the framebuffer holds, so clear it
        // first; the form's panel fills the rest with the same colour.
        let size = self.window.inner_size();
        self.egui.painter.clear(
            [size.width, size.height],
            chrome::background(&self.egui.egui_ctx, settings.chrome_color),
        );
        self.egui.paint(&self.window);
        self.surface.present();
        activity
    }
}

impl<S: Surface> Drop for SettingsWindow<S> {
    fn drop(&mut self) {
        let _ = self.surface.make_current();
        self.egui.destroy();
    }
}

/// The save rule after one frame of the form. An edit marks the form dirty;
/// a committed field (or toggled checkbox) while dirty is a settings change
/// that the caller persists, which clears the dirty flag. A keymap change
/// is reported as it is. Returns the new dirty flag and what the window
/// reports.
fn after_frame(dirty: bool, activity: FormActivity) -> (bool, SettingsOutcome) {
    let dirty = dirty || activity.edited;
    let settings = activity.committed && dirty;
    let keymap = activity.keymap_changed;
    if settings || keymap {
        (
            dirty && !settings,
            SettingsOutcome::Changed { settings, keymap },
        )
    } else {
        (dirty, SettingsOutcome::Nothing)
    }
}

/// Closing reports the uncommitted edit, if any, so the caller saves it.
fn on_close(dirty: bool) -> SettingsOutcome {
    SettingsOutcome::Close { save: dirty }
}

/// What a key press does while a slot is capturing. Modifier keys on
/// their own are part of a chord still being pressed; bare Escape
/// cancels; bare Backspace or Delete clears the slot; anything else, with
/// whatever modifiers are held, is the new chord.
fn capture_action(code: Code, modifiers: Modifiers) -> CaptureAction {
    let modifiers = modifiers & KeyChord::RELEVANT_MODIFIERS;
    if is_modifier_key(code) {
        return CaptureAction::Ignore;
    }
    if modifiers.is_empty() {
        match code {
            Code::Escape => return CaptureAction::Cancel,
            Code::Backspace | Code::Delete => return CaptureAction::Clear,
            _ => {}
        }
    }
    CaptureAction::Bind(KeyChord::new(modifiers, code))
}

fn is_modifier_key(code: Code) -> bool {
    matches!(
        code,
        Code::ControlLeft
            | Code::ControlRight
            | Code::ShiftLeft
            | Code::ShiftRight
            | Code::AltLeft
            | Code::AltRight
            | Code::MetaLeft
            | Code::MetaRight
            | Code::CapsLock
            | Code::NumLock
            | Code::ScrollLock
            | Code::Fn
            | Code::FnLock
    )
}

/// What to tell the user after binding `chord`: that it was taken from
/// another action, and that a chord without a modifier no longer reaches
/// pages.
fn binding_notice(chord: KeyChord, displaced: Option<(KeyChord, CommandKind)>) -> Option<String> {
    let mut notes = Vec::new();
    if let Some((taken, from)) = displaced {
        notes.push(format!(
            "{} was taken from \"{}\", which lost it.",
            describe_chord(taken),
            from.label()
        ));
    }
    if chord.modifiers.is_empty() {
        notes.push(format!(
            "{} has no modifier, so pages will not see that key any more.",
            describe_chord(chord)
        ));
    }
    if notes.is_empty() {
        None
    } else {
        Some(notes.join(" "))
    }
}

/// Stores a URL setting in normalised form when its text parses, so
/// `example.com` becomes `https://example.com/`. Text that does not parse is
/// left as typed. Returns true if the stored text changed.
fn normalise_url_setting(text: &mut String) -> bool {
    let Some(url) = location_input_to_url(text.as_str()) else {
        return false;
    };
    if url.as_str() == text.as_str() {
        return false;
    }
    *text = url.to_string();
    true
}

/// A note under a URL field whose text does not parse. It shows once the
/// field is not being edited, so it does not flicker while typing.
fn url_hint(ui: &mut egui::Ui, text: &str, focused: bool) {
    if !focused && location_input_to_url(text).is_none() {
        let color = ui.visuals().error_fg_color;
        ui.label(egui::RichText::new("Not a URL").small().color(color));
    }
}

/// What the extensions section draws from and writes to.
struct ExtensionsSection<'a> {
    extensions: &'a [Extension],
    support: &'a ExtensionSupport,
    store_input: &'a mut String,
    store_notice: &'a mut Option<String>,
    commands: &'a mut Vec<Command>,
}

/// What the blocked-sites section draws from and into.
struct BlockedSection<'a> {
    blocked: &'a BlockedSites,
    input: &'a mut String,
    notice: &'a mut Option<String>,
}

/// What the updates section draws from: the build, the status, the
/// channel the browser follows, and whether this build can update itself
/// at all.
#[derive(Clone, Copy)]
struct UpdatesSection<'a> {
    brand: &'a Brand,
    status: &'a UpdateStatus,
    channel: Channel,
    can_update: bool,
}

/// Whether the Updates section offers a channel: only a brand that
/// announces builds on two has one to choose.
fn offers_channels(source: Option<&UpdateSource>) -> bool {
    source.is_some_and(UpdateSource::has_channels)
}

/// The line under the channel row, for the one case that would
/// otherwise look like nothing happened: a developer build told to
/// follow Stable stays as it is until a stable build is newer. Build
/// numbers are one sequence for both channels, so such a build that a
/// check found up to date is newer than what the stable channel offers.
fn channel_note(
    running: Option<Channel>,
    followed: Channel,
    status: &UpdateStatus,
) -> Option<&'static str> {
    let waiting = running == Some(Channel::Developer)
        && followed == Channel::Stable
        && matches!(status, UpdateStatus::UpToDate);
    waiting.then_some(
        "This developer build is newer than what the stable channel offers. \
         It moves to stable at the next stable release.",
    )
}

/// The settings form, on the panel fill so the window background is never
/// left to the framebuffer.
#[allow(clippy::too_many_arguments)]
fn draw_settings(
    ui: &mut egui::Ui,
    settings: &mut Settings,
    keymap: &mut Keymap,
    capture: &mut Option<(CommandKind, usize)>,
    notice: &mut Option<String>,
    extensions: Option<&mut ExtensionsSection<'_>>,
    blocked: &mut BlockedSection<'_>,
    updates: UpdatesSection<'_>,
    update_commands: &mut Vec<Command>,
    can_download: bool,
    default_browser: DefaultBrowser,
) -> FormActivity {
    let mut activity = FormActivity::default();
    egui::CentralPanel::default().show_inside(ui, |ui| {
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.heading("General");
                ui.add_space(8.0);
                draw_general(ui, settings, &mut activity);
                ui.add_space(20.0);
                if default_browser != DefaultBrowser::Unsupported {
                    ui.heading("Default browser");
                    ui.add_space(8.0);
                    draw_default_browser(
                        ui,
                        settings,
                        updates.brand,
                        default_browser,
                        &mut activity,
                        update_commands,
                    );
                    ui.add_space(20.0);
                }
                ui.heading("Bookmarks");
                ui.add_space(8.0);
                draw_bookmarks(ui, settings, &mut activity, update_commands);
                ui.add_space(20.0);
                ui.heading("Blocked sites");
                ui.add_space(8.0);
                draw_blocked_sites(ui, blocked, update_commands);
                ui.add_space(20.0);
                ui.heading("Downloads");
                ui.add_space(8.0);
                draw_downloads(ui, settings, &mut activity, update_commands, can_download);
                ui.add_space(20.0);
                ui.heading("Updates");
                ui.add_space(8.0);
                draw_updates(ui, settings, updates, &mut activity, update_commands);
                if let Some(section) = extensions {
                    ui.add_space(20.0);
                    ui.heading("Extensions");
                    ui.add_space(8.0);
                    draw_extensions(ui, settings, section, keymap, &mut activity);
                }
                ui.add_space(20.0);
                ui.heading("Keyboard shortcuts");
                ui.label(
                    egui::RichText::new(
                        "Click a shortcut, then press the new keys. Esc keeps the old one, \
                         Backspace clears it; right-click a shortcut to clear it. A shortcut \
                         already in use moves to the action you give it to.",
                    )
                    .small()
                    .weak(),
                );
                ui.add_space(8.0);
                draw_shortcuts(ui, keymap, capture, notice, &mut activity);
            });
    });
    activity
}

fn draw_general(ui: &mut egui::Ui, settings: &mut Settings, activity: &mut FormActivity) {
    egui::Grid::new("settings-grid")
        .num_columns(2)
        .spacing([12.0, 8.0])
        .show(ui, |ui| {
            ui.label("Homepage");
            ui.vertical(|ui| {
                let homepage = ui.add(
                    egui::TextEdit::singleline(&mut settings.homepage)
                        .margin(theme::INPUT_MARGIN)
                        .desired_width(300.0),
                );
                activity.edited |= homepage.changed();
                if homepage.lost_focus() {
                    activity.committed = true;
                    activity.edited |= normalise_url_setting(&mut settings.homepage);
                }
                url_hint(ui, &settings.homepage, homepage.has_focus());
            });
            ui.end_row();

            ui.label("New window URL");
            ui.vertical(|ui| {
                let new_tab = ui.add(
                    egui::TextEdit::singleline(&mut settings.new_tab_url)
                        .margin(theme::INPUT_MARGIN)
                        .desired_width(300.0),
                );
                activity.edited |= new_tab.changed();
                if new_tab.lost_focus() {
                    activity.committed = true;
                    activity.edited |= normalise_url_setting(&mut settings.new_tab_url);
                }
                url_hint(ui, &settings.new_tab_url, new_tab.has_focus());
            });
            ui.end_row();

            ui.label("Search engine");
            ui.vertical(|ui| {
                let name = ui.add(
                    egui::TextEdit::singleline(&mut settings.search.name)
                        .margin(theme::INPUT_MARGIN)
                        .desired_width(300.0),
                );
                activity.edited |= name.changed();
                if name.lost_focus() {
                    activity.committed = true;
                }
                ui.label(
                    egui::RichText::new(
                        "Named in the page menu: \u{201c}Search Google for \u{2026}\u{201d}.",
                    )
                    .small()
                    .weak(),
                );
            });
            ui.end_row();

            ui.label("Search URL");
            ui.vertical(|ui| {
                let url = ui.add(
                    egui::TextEdit::singleline(&mut settings.search.url)
                        .margin(theme::INPUT_MARGIN)
                        .desired_width(300.0),
                );
                activity.edited |= url.changed();
                if url.lost_focus() {
                    activity.committed = true;
                }
                ui.label(
                    egui::RichText::new(
                        "Where address-bar text that is not a URL goes; {query} stands for \
                         the text.",
                    )
                    .small()
                    .weak(),
                );
            });
            ui.end_row();

            ui.label("Chrome colour");
            ui.vertical(|ui| {
                if chrome::swatch_grid(ui, &mut settings.chrome_color) {
                    activity.edited = true;
                    activity.committed = true;
                }
                ui.label(
                    egui::RichText::new("Also the profile's colour in the Profiles menu.")
                        .small()
                        .weak(),
                );
            });
            ui.end_row();

            ui.label("Window");
            ui.vertical(|ui| {
                let title_bar = ui.checkbox(
                    &mut settings.system_title_bar,
                    "Use the system title bar and borders",
                );
                if title_bar.changed() {
                    activity.edited = true;
                    activity.committed = true;
                }
                let note = if cfg!(target_os = "macos") {
                    "Off, the tabs sit beside the window buttons. Applies to new windows."
                } else {
                    "Off, the tab strip is the title bar: drag it to move the window."
                };
                ui.label(egui::RichText::new(note).small().weak());
            });
            ui.end_row();

            ui.label("Page zoom");
            ui.vertical(|ui| {
                egui::ComboBox::from_id_salt("page-zoom")
                    .selected_text(format!("{}%", settings.page_zoom))
                    .show_ui(ui, |ui| {
                        for step in osmena_core::ZOOM_STEPS {
                            if ui
                                .selectable_value(&mut settings.page_zoom, step, format!("{step}%"))
                                .changed()
                            {
                                activity.edited = true;
                                activity.committed = true;
                            }
                        }
                    });
                ui.label(
                    egui::RichText::new(
                        "For sites without a zoom of their own. Ctrl and + or \u{2212} (or the \
                         wheel) zoom a site and remember it.",
                    )
                    .small()
                    .weak(),
                );
            });
            ui.end_row();

            ui.label("Tab sleep");
            ui.vertical(|ui| {
                egui::ComboBox::from_id_salt("tab-sleep")
                    .selected_text(settings.tab_sleep.label())
                    .show_ui(ui, |ui| {
                        for choice in osmena_core::TabSleep::ALL {
                            if ui
                                .selectable_value(&mut settings.tab_sleep, choice, choice.label())
                                .changed()
                            {
                                activity.edited = true;
                                activity.committed = true;
                            }
                        }
                    });
                ui.label(
                    egui::RichText::new(
                        "A tab left in the background this long is put to sleep to give its \
                         memory back. It reloads when shown and loses its Back history.",
                    )
                    .small()
                    .weak(),
                );
            });
            ui.end_row();

            ui.label("On launch");
            ui.vertical(|ui| {
                let restore = ui.checkbox(
                    &mut settings.restore_windows_on_launch,
                    "Continue where you left off",
                );
                if restore.changed() {
                    activity.edited = true;
                    activity.committed = true;
                }
                ui.label(
                    egui::RichText::new(
                        "Open the windows and tabs of the last run. Off, the home page opens; \
                         after a crash the last session is offered either way.",
                    )
                    .small()
                    .weak(),
                );
            });
            ui.end_row();
        });
}

/// Whether this browser is the system's default, the button that asks
/// the system to make it so (`Command::MakeDefaultBrowser`; the system
/// confirms with the user), and whether to offer it in a bar when it is
/// not.
fn draw_default_browser(
    ui: &mut egui::Ui,
    settings: &mut Settings,
    brand: &Brand,
    status: DefaultBrowser,
    activity: &mut FormActivity,
    commands: &mut Vec<Command>,
) {
    egui::Grid::new("default-browser-grid")
        .num_columns(2)
        .spacing([12.0, 8.0])
        .show(ui, |ui| {
            ui.label("Status");
            ui.horizontal(|ui| {
                ui.label(status.describe(brand.name));
                if status == DefaultBrowser::No && ui.button("Make default").clicked() {
                    commands.push(Command::MakeDefaultBrowser);
                }
            });
            ui.end_row();

            ui.label("At startup");
            let ask = ui.checkbox(
                &mut settings.check_default_browser,
                format!("Offer to make {} the default when it is not", brand.name),
            );
            if ask.changed() {
                activity.edited = true;
                activity.committed = true;
            }
            ui.end_row();
        });
}

/// Where downloads go and whether to ask each time; the folder dialog is
/// the app's (`Command::PickDownloadsDirectory`). An engine that does
/// not download says so instead.
fn draw_downloads(
    ui: &mut egui::Ui,
    settings: &mut Settings,
    activity: &mut FormActivity,
    commands: &mut Vec<Command>,
    can_download: bool,
) {
    if !can_download {
        ui.label(
            egui::RichText::new("This browser's engine does not download files.")
                .small()
                .weak(),
        );
        return;
    }
    egui::Grid::new("downloads-grid")
        .num_columns(2)
        .spacing([12.0, 8.0])
        .show(ui, |ui| {
            ui.label("Save files to");
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    let shown = match &settings.downloads.directory {
                        Some(dir) => dir.display().to_string(),
                        None => "The system's Downloads folder".to_string(),
                    };
                    ui.label(shown);
                    if ui.button("Choose…").clicked() {
                        commands.push(Command::PickDownloadsDirectory);
                    }
                    if settings.downloads.directory.is_some() && ui.button("Use default").clicked()
                    {
                        commands.push(Command::SetDownloadsDirectory(None));
                    }
                });
                let ask = ui.checkbox(
                    &mut settings.downloads.ask_where_to_save,
                    "Ask where to save each file",
                );
                if ask.changed() {
                    activity.edited = true;
                    activity.committed = true;
                }
            });
            ui.end_row();
        });
}

/// The bookmarks bar switch, and import and export of an HTML bookmarks
/// file (the commands go to the app, which shows the file dialog).
fn draw_bookmarks(
    ui: &mut egui::Ui,
    settings: &mut Settings,
    activity: &mut FormActivity,
    commands: &mut Vec<Command>,
) {
    egui::Grid::new("bookmarks-grid")
        .num_columns(2)
        .spacing([12.0, 8.0])
        .show(ui, |ui| {
            ui.label("Bookmarks bar");
            ui.vertical(|ui| {
                let bar = ui.checkbox(&mut settings.show_bookmarks_bar, "Show the bookmarks bar");
                if bar.changed() {
                    activity.edited = true;
                    activity.committed = true;
                }
                ui.label(
                    egui::RichText::new(
                        "The group \u{201c}Bookmarks bar\u{201d} under the toolbar; the other \
                         groups follow it as drop-downs.",
                    )
                    .small()
                    .weak(),
                );
            });
            ui.end_row();

            ui.label("Import and export");
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    if ui.button("Import…").clicked() {
                        commands.push(Command::PickBookmarksFile(BookmarksFile::Import));
                    }
                    if ui.button("Export…").clicked() {
                        commands.push(Command::PickBookmarksFile(BookmarksFile::Export));
                    }
                });
                ui.label(
                    egui::RichText::new(
                        "An HTML bookmarks file, as every browser exports and imports.",
                    )
                    .small()
                    .weak(),
                );
            });
            ui.end_row();
        });
}

/// The build that is running, the automatic-check switch, and where the
/// browser is with updates, with the one button that fits: "Check now",
/// or "Restart to update" once a build is downloaded. The commands go to
/// the app like the extensions section's.
fn draw_updates(
    ui: &mut egui::Ui,
    settings: &mut Settings,
    section: UpdatesSection<'_>,
    activity: &mut FormActivity,
    commands: &mut Vec<Command>,
) {
    let UpdatesSection {
        brand,
        status,
        channel,
        can_update,
    } = section;
    egui::Grid::new("updates-grid")
        .num_columns(2)
        .spacing([12.0, 8.0])
        .show(ui, |ui| {
            ui.label("Version");
            ui.vertical(|ui| {
                ui.label(brand.describe_build());
                if !can_update {
                    ui.label(
                        egui::RichText::new(
                            "This build was not made by the release pipeline, so it cannot \
                             update itself.",
                        )
                        .small()
                        .weak(),
                    );
                }
            });
            ui.end_row();

            ui.label("Automatic");
            let check = ui.add_enabled(
                can_update,
                egui::Checkbox::new(
                    &mut settings.check_for_updates,
                    "Check for updates and download them in the background",
                ),
            );
            if check.changed() {
                activity.edited = true;
                activity.committed = true;
            }
            ui.end_row();

            if offers_channels(brand.updates.as_ref()) {
                ui.label("Channel");
                ui.vertical(|ui| {
                    let mut chosen = channel;
                    ui.add_enabled_ui(can_update, |ui| {
                        egui::ComboBox::from_id_salt("update-channel")
                            .selected_text(chosen.label())
                            .show_ui(ui, |ui| {
                                for option in Channel::ALL {
                                    ui.selectable_value(&mut chosen, option, option.label());
                                }
                            });
                    });
                    if chosen != channel {
                        commands.push(Command::SetUpdateChannel(chosen));
                    }
                    ui.label(
                        egui::RichText::new(match chosen {
                            Channel::Stable => "A tested build, about once a week.",
                            Channel::Developer => "Every change as it is made.",
                        })
                        .small()
                        .weak(),
                    );
                    if let Some(note) = channel_note(brand.channel, channel, status) {
                        ui.label(egui::RichText::new(note).small().weak());
                    }
                });
                ui.end_row();
            }

            ui.label("Status");
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    match status {
                        UpdateStatus::Ready { .. } => {
                            if ui.button("Restart to update").clicked() {
                                commands.push(Command::InstallUpdate);
                            }
                        }
                        UpdateStatus::Checking
                        | UpdateStatus::Downloading { .. }
                        | UpdateStatus::Installing(_) => {
                            ui.add_enabled(false, egui::Button::new("Check now"));
                        }
                        UpdateStatus::Idle | UpdateStatus::UpToDate | UpdateStatus::Failed(_) => {
                            if ui
                                .add_enabled(can_update, egui::Button::new("Check now"))
                                .clicked()
                            {
                                commands.push(Command::CheckForUpdates);
                            }
                        }
                    }
                    if let Some(update) = status.update()
                        && let Some(notes) = &update.notes_url
                        && let Ok(url) = url::Url::parse(notes)
                        && ui.button("Release notes").clicked()
                    {
                        commands.push(Command::OpenInNewWindow(url));
                    }
                });
                let line = status.describe(brand.name);
                if !line.is_empty() {
                    ui.label(egui::RichText::new(line).small().weak());
                }
            });
            ui.end_row();
        });
}

/// The installed extensions, each with its switches, its shortcuts, and
/// the ways to add one. Enabling, removing, and installing go to the
/// engine as commands; pinning is a setting. Each shortcut shows its
/// keys behind a switch (`shortcut_switch`), which is a command too:
/// switched off, the keys are the page's. One that will not run its
/// command says why (`shortcut_row`): "Not active" when the keymap holds
/// the keys, another command holds them, or the extension is off; "Off"
/// when the user switched it off.
fn draw_extensions(
    ui: &mut egui::Ui,
    settings: &mut Settings,
    section: &mut ExtensionsSection<'_>,
    keymap: &Keymap,
    activity: &mut FormActivity,
) {
    let extensions = section.extensions;
    let support = section.support;
    let store_input: &mut String = section.store_input;
    let store_notice = &mut *section.store_notice;
    let commands = &mut *section.commands;
    let off = settings.extension_shortcuts_off.clone();
    let chords = input::extension_chords(extensions, &off);
    // The "Not active" line is in the palette's ink, which the contrast
    // test holds at AA on the surface this window fills with.
    let note_ink = Palette::new(settings.chrome_color, ui.visuals().dark_mode).ink;
    if extensions.is_empty() {
        ui.label(egui::RichText::new("No extensions installed.").weak());
    }
    egui::Grid::new("extensions-grid")
        .num_columns(4)
        .striped(true)
        .spacing([16.0, 6.0])
        .show(ui, |ui| {
            for extension in extensions {
                ui.vertical(|ui| {
                    // A fixed column, or a long description squeezes the
                    // name into a sliver while the switches take the rest.
                    // Wide enough for a shortcut's reason behind its switch.
                    ui.set_min_width(EXTENSION_COLUMN);
                    ui.set_max_width(EXTENSION_COLUMN);
                    ui.label(egui::RichText::new(&extension.name).strong());
                    let detail = if extension.description.is_empty() {
                        format!("Version {}", extension.version)
                    } else {
                        format!("Version {} · {}", extension.version, extension.description)
                    };
                    ui.add(egui::Label::new(egui::RichText::new(detail).small().weak()).truncate())
                        .on_hover_text(&extension.description);
                    for command in &extension.commands {
                        let (text, taken) =
                            shortcut_row(keymap, extensions, &chords, extension, command, &off);
                        match shortcut_switch(extension, command, &off) {
                            Some(mut on) => {
                                let switch = ui
                                    .scope(|ui| {
                                        // One line, like the rows without a switch.
                                        ui.style_mut().wrap_mode =
                                            Some(egui::TextWrapMode::Truncate);
                                        ui.checkbox(&mut on, egui::RichText::new(&text).small())
                                    })
                                    .inner
                                    .on_hover_text(switch_hover(&text));
                                if switch.changed() {
                                    commands.push(switch_command(extension, command, on));
                                }
                            }
                            None => shortcut_line(ui, egui::RichText::new(&text).small()),
                        }
                        if let Some(taken) = taken {
                            let note = egui::RichText::new(&taken).small().color(note_ink);
                            shortcut_line(ui, note);
                        }
                    }
                });
                let mut enabled = extension.enabled;
                if ui.checkbox(&mut enabled, "Enabled").changed() {
                    commands.push(Command::SetExtensionEnabled {
                        extension: extension.id.clone(),
                        enabled,
                    });
                }
                let mut pinned = settings.pinned_extensions.contains(&extension.id);
                let pin = ui
                    .add_enabled(
                        extension.enabled,
                        egui::Checkbox::new(&mut pinned, "In toolbar"),
                    )
                    .on_disabled_hover_text("Enable the extension to pin it");
                if pin.changed() {
                    set_pinned(settings, &extension.id, pinned);
                    activity.edited = true;
                    activity.committed = true;
                }
                if ui.button("Remove").clicked() {
                    commands.push(Command::UninstallExtension(extension.id.clone()));
                }
                ui.end_row();
            }
        });
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if ui.button("Load unpacked…").clicked() {
            commands.push(Command::InstallExtension(ExtensionSource::AskForDirectory));
        }
        ui.label(
            egui::RichText::new("A directory holding an extension's manifest.")
                .small()
                .weak(),
        );
    });
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let field = ui.add(
            egui::TextEdit::singleline(store_input)
                .margin(theme::INPUT_MARGIN)
                .desired_width(300.0)
                .hint_text(format!("{} page URL or extension id", support.store_name)),
        );
        let submitted = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if (ui.button("Install").clicked() || submitted) && !store_input.trim().is_empty() {
            match store_item_from_input(store_input, support) {
                Some(id) => {
                    commands.push(Command::InstallExtension(ExtensionSource::Store { id }));
                    store_input.clear();
                    *store_notice = None;
                }
                None => {
                    *store_notice = Some(format!(
                        "Not a {} page or extension id.",
                        support.store_name
                    ));
                }
            }
        }
    });
    if let Some(text) = store_notice.as_deref() {
        let color = ui.visuals().error_fg_color;
        ui.label(egui::RichText::new(text).small().color(color));
    }
}

/// A line of a shortcut's row that has no switch of its own (a command
/// without keys, or the reason a shortcut does not run), set in by a
/// switch's width so it stands under the switched rows' text.
fn shortcut_line(ui: &mut egui::Ui, text: egui::RichText) {
    let indent = ui.spacing().icon_width + ui.spacing().icon_spacing;
    let hover = text.text().to_string();
    // A frame, not a horizontal layout: that would give the line a
    // button's height.
    egui::Frame::NONE
        .inner_margin(egui::Margin {
            left: indent.round() as i8,
            ..egui::Margin::ZERO
        })
        .show(ui, |ui| {
            ui.add(egui::Label::new(text).truncate())
                .on_hover_text(hover);
        });
}

/// Pin or unpin `extension` in the settings, keeping the order of the rest.
fn set_pinned(settings: &mut Settings, extension: &str, pinned: bool) {
    let list = &mut settings.pinned_extensions;
    let was = list.iter().any(|p| p == extension);
    if pinned && !was {
        list.push(extension.to_string());
    } else if !pinned && was {
        list.retain(|p| p != extension);
    }
}

/// The width of the Extensions section's first column: the name, the
/// description and the shortcuts.
const EXTENSION_COLUMN: f32 = 270.0;

/// What the pointer is told over a shortcut's switch.
const SHORTCUT_SWITCH_HINT: &str =
    "Use this shortcut. Switched off, its keys go to the page instead.";

/// One shortcut under an extension in the Extensions section: its keys
/// and then what it does, in that order because the row is cut at the
/// column's width and the keys must not be what is cut; and, when the
/// key does not run it, why: the
/// keymap holds those keys (the action that has them), the user switched
/// the shortcut off (`off`), or another command has them. A command
/// without a description is named by what its reserved name means, or by
/// its name.
fn shortcut_row(
    keymap: &Keymap,
    extensions: &[Extension],
    chords: &[input::ExtensionChord<'_>],
    owner: &Extension,
    command: &ExtensionCommand,
    off: &ShortcutsOff,
) -> (String, Option<String>) {
    let what = command_what(command);
    let switched_off = off.is_off(&owner.id, &command.name);
    match shortcut_verdict(keymap, command, switched_off) {
        ShortcutVerdict::Unassigned => (format!("No shortcut: {what}"), None),
        ShortcutVerdict::Free(chord) => {
            let note = free_shortcut_note(extensions, chords, owner, command, chord);
            (format!("{}: {what}", describe_chord(chord)), note)
        }
        ShortcutVerdict::Off(chord) => {
            let keys = describe_chord(chord);
            (
                format!("{keys}: {what}"),
                Some(format!("Off: {keys} is left to the page")),
            )
        }
        ShortcutVerdict::Overridden { chord, by } => {
            let keys = describe_chord(chord);
            (
                format!("{keys}: {what}"),
                Some(format!(
                    "Not active: {keys} is the shortcut for {}",
                    by.label()
                )),
            )
        }
    }
}

/// The switch in a shortcut's row: none where the extension suggests no
/// keys (there is nothing to switch), else whether the shortcut is on.
/// It is there whoever holds the keys, the keymap included, since the
/// switch is the user's and stands whatever the keymap does later.
fn shortcut_switch(
    owner: &Extension,
    command: &ExtensionCommand,
    off: &ShortcutsOff,
) -> Option<bool> {
    command.chord.map(|_| !off.is_off(&owner.id, &command.name))
}

/// What the pointer is told over a row's switch: the whole row, which
/// the column may have cut short, and under it what the switch does.
fn switch_hover(row: &str) -> String {
    format!("{row}\n{SHORTCUT_SWITCH_HINT}")
}

/// What flipping a row's switch asks for.
fn switch_command(owner: &Extension, command: &ExtensionCommand, enabled: bool) -> Command {
    Command::SetExtensionShortcut {
        extension: owner.id.clone(),
        command: command.name.clone(),
        enabled,
    }
}

/// What names a command in its row: its description, else what its
/// reserved name means, else its name.
fn command_what(command: &ExtensionCommand) -> &str {
    let described = command.description.trim();
    if !described.is_empty() {
        return described;
    }
    match command.name.as_str() {
        "_execute_action" | "_execute_browser_action" | "_execute_page_action" => {
            "Activate the extension"
        }
        "_execute_side_panel" => "Open the side panel",
        name => name,
    }
}

/// Why a shortcut the keymap leaves free does not run its command, when it
/// does not: its extension is off, or the routing rule gives the chord to
/// another command, of this extension or of an earlier one. `chords` is
/// the enabled extensions' shortcuts in list order, the rule's own input.
fn free_shortcut_note(
    extensions: &[Extension],
    chords: &[input::ExtensionChord<'_>],
    owner: &Extension,
    command: &ExtensionCommand,
    chord: KeyChord,
) -> Option<String> {
    if !owner.enabled {
        return Some("Not active: the extension is off".to_string());
    }
    let taker = chords[input::extension_taking(chords, chord)?];
    if taker.extension == owner.id && taker.name == command.name {
        return None;
    }
    let keys = describe_chord(chord);
    if taker.extension == owner.id {
        let other = owner
            .commands
            .iter()
            .find(|other| other.name == taker.name)
            .map_or(taker.name, command_what);
        Some(format!("Not active: {keys} is the shortcut for {other}"))
    } else {
        // A blank name falls back to the id, as the side panel's header does.
        let name = extensions
            .iter()
            .find(|other| other.id == taker.extension)
            .map(|other| other.name.trim())
            .filter(|name| !name.is_empty())
            .unwrap_or(taker.extension);
        Some(format!("Not active: {keys} is {name}'s shortcut"))
    }
}

/// The store item the "install" field names: the id on a store page URL,
/// or a bare id (32 letters, as the engine's store uses).
fn store_item_from_input(input: &str, support: &ExtensionSupport) -> Option<String> {
    let text = input.trim();
    if let Some(url) = location_input_to_url(text)
        && let Some(id) = (support.store_item_id)(&url)
    {
        return Some(id);
    }
    let is_id = text.len() == 32 && text.chars().all(|c| c.is_ascii_lowercase());
    is_id.then(|| text.to_string())
}

/// The site the "Blocked sites" field names: a bare host or a full URL,
/// reduced to its registrable domain (`www.youtube.com/watch` is
/// `youtube.com`); `None` for text that is no site.
fn site_from_input(input: &str) -> Option<String> {
    location_input_to_url(input)
        .as_ref()
        .and_then(BlockedSites::site_for)
}

/// What Enter or the Block button does with the field's text: the
/// command to issue, or the notice to show under the field.
fn blocked_field_submit(input: &str) -> Result<Command, String> {
    match site_from_input(input) {
        Some(site) => Ok(Command::BlockSites(vec![site])),
        None => Err("Not a site.".to_string()),
    }
}

/// The sites this profile refuses to show, alphabetically, each with
/// Remove (the only way to unblock one), and a field to add another.
/// Both go to the model as commands; nothing here asks twice.
fn draw_blocked_sites(
    ui: &mut egui::Ui,
    section: &mut BlockedSection<'_>,
    commands: &mut Vec<Command>,
) {
    let input: &mut String = &mut *section.input;
    let notice = &mut *section.notice;
    if section.blocked.sites.is_empty() {
        ui.label(egui::RichText::new("No blocked sites.").weak());
    }
    egui::Grid::new("blocked-sites-grid")
        .num_columns(2)
        .striped(true)
        .spacing([16.0, 6.0])
        .show(ui, |ui| {
            // A BTreeSet: the sites come out in alphabetical order.
            for site in &section.blocked.sites {
                ui.vertical(|ui| {
                    ui.set_min_width(240.0);
                    ui.set_max_width(240.0);
                    ui.label(site);
                });
                if ui.button("Remove").clicked() {
                    commands.push(Command::UnblockSite(site.clone()));
                }
                ui.end_row();
            }
        });
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let field = ui.add(
            egui::TextEdit::singleline(input)
                .margin(theme::INPUT_MARGIN)
                .desired_width(300.0)
                .hint_text("A site, such as youtube.com"),
        );
        let submitted = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if (ui.button("Block").clicked() || submitted) && !input.trim().is_empty() {
            match blocked_field_submit(input) {
                Ok(command) => {
                    commands.push(command);
                    input.clear();
                    *notice = None;
                }
                Err(text) => *notice = Some(text),
            }
        }
    });
    if let Some(text) = notice.as_deref() {
        let color = ui.visuals().error_fg_color;
        ui.label(egui::RichText::new(text).small().color(color));
    }
    ui.label(
        egui::RichText::new(
            "A blocked site covers its subdomains. Open tabs on it show a block page at once; \
             this is the only place a site is unblocked.",
        )
        .small()
        .weak(),
    );
}

/// The controls table: one row per action, a primary and a secondary
/// slot each, and a reset button under it.
fn draw_shortcuts(
    ui: &mut egui::Ui,
    keymap: &mut Keymap,
    capture: &mut Option<(CommandKind, usize)>,
    notice: &mut Option<String>,
    activity: &mut FormActivity,
) {
    egui::Grid::new("shortcuts-grid")
        .num_columns(3)
        .striped(true)
        .spacing([16.0, 4.0])
        .min_col_width(140.0)
        .show(ui, |ui| {
            ui.label(egui::RichText::new("Action").strong());
            ui.label(egui::RichText::new("Primary").strong());
            ui.label(egui::RichText::new("Secondary").strong());
            ui.end_row();
            for kind in CommandKind::ALL {
                ui.label(kind.label());
                for slot in 0..2 {
                    slot_button(ui, keymap, kind, slot, capture, notice, activity);
                }
                ui.end_row();
            }
        });
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if ui.button("Reset to defaults").clicked() {
            *keymap = Keymap::defaults(Platform::current());
            *capture = None;
            *notice = None;
            activity.keymap_changed = true;
        }
        if capture.is_some() {
            ui.label(
                egui::RichText::new("Press the new keys…").color(ui.visuals().strong_text_color()),
            );
        } else if let Some(text) = notice.as_deref() {
            ui.label(egui::RichText::new(text).small());
        }
    });
}

/// One slot of the controls table. Shows the chord, or "—" when empty,
/// or "Press keys…" while capturing. A click starts capturing; a right
/// click clears the slot.
fn slot_button(
    ui: &mut egui::Ui,
    keymap: &mut Keymap,
    kind: CommandKind,
    slot: usize,
    capture: &mut Option<(CommandKind, usize)>,
    notice: &mut Option<String>,
    activity: &mut FormActivity,
) {
    let chord = keymap.chords_for(kind).get(slot).copied();
    let capturing = *capture == Some((kind, slot));
    let text = if capturing {
        egui::RichText::new("Press keys…")
            .italics()
            .color(ui.visuals().strong_text_color())
    } else {
        match chord {
            Some(chord) => egui::RichText::new(describe_chord(chord)).monospace(),
            None => egui::RichText::new("—").weak(),
        }
    };
    let mut button = egui::Button::new(text).min_size(egui::Vec2::new(140.0, 24.0));
    if capturing {
        let selection = ui.visuals().selection;
        button = button.fill(selection.bg_fill).stroke(selection.stroke);
    }
    let response = ui.add(button).on_hover_text(if chord.is_some() {
        "Click to change, right-click to clear"
    } else {
        "Click to set"
    });
    if response.clicked() {
        *capture = Some((kind, slot));
        *notice = None;
    } else if response.secondary_clicked() && chord.is_some() {
        keymap.set_slot(kind, slot, None);
        if capturing {
            *capture = None;
        }
        *notice = None;
        activity.keymap_changed = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_channel_row_is_for_a_brand_with_two_channels() {
        let two = UpdateSource {
            manifest_url: "https://updates.example/latest.toml",
            developer_manifest_url: Some("https://updates.example/developer/latest.toml"),
        };
        let one = UpdateSource {
            developer_manifest_url: None,
            ..two
        };
        assert!(offers_channels(Some(&two)));
        assert!(!offers_channels(Some(&one)));
        // A brand that never updates has nothing to choose.
        assert!(!offers_channels(None));
    }

    #[test]
    fn a_developer_build_following_stable_says_when_it_will_move() {
        let note = channel_note(
            Some(Channel::Developer),
            Channel::Stable,
            &UpdateStatus::UpToDate,
        );
        assert_eq!(
            note,
            Some(
                "This developer build is newer than what the stable channel offers. \
                 It moves to stable at the next stable release."
            )
        );
        // Not before a check has said so: the build may be older than stable.
        assert_eq!(
            channel_note(
                Some(Channel::Developer),
                Channel::Stable,
                &UpdateStatus::Idle
            ),
            None
        );
        assert_eq!(
            channel_note(
                Some(Channel::Developer),
                Channel::Stable,
                &UpdateStatus::Checking
            ),
            None
        );
        // Not for a build already on the channel it follows, or one with no stamp.
        assert_eq!(
            channel_note(
                Some(Channel::Stable),
                Channel::Stable,
                &UpdateStatus::UpToDate
            ),
            None
        );
        assert_eq!(
            channel_note(
                Some(Channel::Developer),
                Channel::Developer,
                &UpdateStatus::UpToDate
            ),
            None
        );
        assert_eq!(
            channel_note(None, Channel::Stable, &UpdateStatus::UpToDate),
            None
        );
        // A stable build following Developer just updates: nothing to explain.
        assert_eq!(
            channel_note(
                Some(Channel::Stable),
                Channel::Developer,
                &UpdateStatus::UpToDate
            ),
            None
        );
    }

    fn edited() -> FormActivity {
        FormActivity {
            edited: true,
            ..Default::default()
        }
    }

    fn committed() -> FormActivity {
        FormActivity {
            committed: true,
            ..Default::default()
        }
    }

    fn toggled() -> FormActivity {
        FormActivity {
            edited: true,
            committed: true,
            ..Default::default()
        }
    }

    fn rebound() -> FormActivity {
        FormActivity {
            keymap_changed: true,
            ..Default::default()
        }
    }

    const SETTINGS_CHANGED: SettingsOutcome = SettingsOutcome::Changed {
        settings: true,
        keymap: false,
    };
    const KEYMAP_CHANGED: SettingsOutcome = SettingsOutcome::Changed {
        settings: false,
        keymap: true,
    };

    #[test]
    fn an_edit_without_a_blur_marks_dirty_and_reports_nothing() {
        assert_eq!(
            after_frame(false, edited()),
            (true, SettingsOutcome::Nothing)
        );
    }

    #[test]
    fn a_blur_without_an_edit_reports_nothing() {
        assert_eq!(
            after_frame(false, committed()),
            (false, SettingsOutcome::Nothing)
        );
    }

    #[test]
    fn a_toggle_reports_a_change_at_once() {
        assert_eq!(after_frame(false, toggled()), (false, SETTINGS_CHANGED));
    }

    #[test]
    fn an_edit_then_a_blur_reports_a_change_and_clears_dirty() {
        let (dirty, outcome) = after_frame(false, edited());
        assert_eq!(outcome, SettingsOutcome::Nothing);
        assert_eq!(after_frame(dirty, committed()), (false, SETTINGS_CHANGED));
    }

    #[test]
    fn a_keymap_change_is_reported_and_leaves_a_pending_edit_alone() {
        assert_eq!(after_frame(false, rebound()), (false, KEYMAP_CHANGED));
        assert_eq!(after_frame(true, rebound()), (true, KEYMAP_CHANGED));
        let both = FormActivity {
            edited: true,
            committed: true,
            keymap_changed: true,
        };
        assert_eq!(
            after_frame(false, both),
            (
                false,
                SettingsOutcome::Changed {
                    settings: true,
                    keymap: true
                }
            )
        );
    }

    #[test]
    fn an_edit_then_a_close_saves() {
        let (dirty, _) = after_frame(false, edited());
        assert_eq!(on_close(dirty), SettingsOutcome::Close { save: true });
    }

    #[test]
    fn a_close_while_clean_does_not_save() {
        assert_eq!(on_close(false), SettingsOutcome::Close { save: false });
    }

    #[test]
    fn a_close_after_a_committed_change_does_not_save_again() {
        let (dirty, outcome) = after_frame(false, toggled());
        assert_eq!(outcome, SETTINGS_CHANGED);
        assert_eq!(on_close(dirty), SettingsOutcome::Close { save: false });
    }

    #[test]
    fn a_bare_domain_is_stored_as_a_full_https_url() {
        let mut text = "example.com".to_string();
        assert!(normalise_url_setting(&mut text));
        assert_eq!(text, "https://example.com/");
    }

    #[test]
    fn surrounding_space_is_trimmed_from_a_stored_url() {
        let mut text = "  www.example.com/path ".to_string();
        assert!(normalise_url_setting(&mut text));
        assert_eq!(text, "https://www.example.com/path");
    }

    #[test]
    fn a_valid_url_is_left_unchanged() {
        let mut text = "https://example.com/a".to_string();
        assert!(!normalise_url_setting(&mut text));
        assert_eq!(text, "https://example.com/a");
    }

    #[test]
    fn text_that_is_not_a_url_is_kept_as_typed() {
        for raw in ["not a url", "javascript:alert(1)", ""] {
            let mut text = raw.to_string();
            assert!(!normalise_url_setting(&mut text), "{raw:?}");
            assert_eq!(text, raw);
            assert!(location_input_to_url(&text).is_none(), "{raw:?} is flagged");
        }
    }

    #[test]
    fn capturing_waits_through_modifiers_and_binds_the_full_chord() {
        assert_eq!(
            capture_action(Code::ControlLeft, Modifiers::CONTROL),
            CaptureAction::Ignore
        );
        assert_eq!(
            capture_action(Code::ShiftRight, Modifiers::CONTROL | Modifiers::SHIFT),
            CaptureAction::Ignore
        );
        assert_eq!(
            capture_action(Code::KeyT, Modifiers::CONTROL | Modifiers::SHIFT),
            CaptureAction::Bind(KeyChord::new(
                Modifiers::CONTROL | Modifiers::SHIFT,
                Code::KeyT
            ))
        );
        // Lock keys held do not end up in the chord.
        assert_eq!(
            capture_action(Code::F5, Modifiers::CAPS_LOCK),
            CaptureAction::Bind(KeyChord::new(Modifiers::empty(), Code::F5))
        );
    }

    #[test]
    fn bare_escape_cancels_and_bare_backspace_clears_but_with_modifiers_they_bind() {
        assert_eq!(
            capture_action(Code::Escape, Modifiers::empty()),
            CaptureAction::Cancel
        );
        assert_eq!(
            capture_action(Code::Backspace, Modifiers::empty()),
            CaptureAction::Clear
        );
        assert_eq!(
            capture_action(Code::Delete, Modifiers::empty()),
            CaptureAction::Clear
        );
        assert_eq!(
            capture_action(Code::Escape, Modifiers::CONTROL),
            CaptureAction::Bind(KeyChord::new(Modifiers::CONTROL, Code::Escape))
        );
        assert_eq!(
            capture_action(Code::Backspace, Modifiers::ALT),
            CaptureAction::Bind(KeyChord::new(Modifiers::ALT, Code::Backspace))
        );
    }

    fn store_id(url: &url::Url) -> Option<String> {
        (url.host_str() == Some("store.example"))
            .then(|| url.path().trim_start_matches('/').to_string())
    }

    const SUPPORT: ExtensionSupport = ExtensionSupport {
        store_name: "Test Store",
        store_url: "https://store.example/",
        store_item_id: store_id,
        side_panels: false,
    };

    #[test]
    fn the_store_field_takes_a_store_page_url_or_a_bare_id() {
        assert_eq!(
            store_item_from_input(" https://store.example/abc ", &SUPPORT).as_deref(),
            Some("abc")
        );
        let id = "kgbhhnicmcdeehinjjcncccelhaomnae";
        assert_eq!(store_item_from_input(id, &SUPPORT).as_deref(), Some(id));
        assert_eq!(
            store_item_from_input("https://other.example/x", &SUPPORT),
            None
        );
        assert_eq!(store_item_from_input("not an id", &SUPPORT), None);
        assert_eq!(store_item_from_input("", &SUPPORT), None);
    }

    #[test]
    fn the_blocked_sites_field_takes_a_host_or_a_url_and_refuses_junk() {
        assert_eq!(
            site_from_input("youtube.com").as_deref(),
            Some("youtube.com")
        );
        assert_eq!(
            site_from_input(" https://www.youtube.com/watch?v=1 ").as_deref(),
            Some("youtube.com")
        );
        assert_eq!(
            site_from_input("news.bbc.co.uk").as_deref(),
            Some("bbc.co.uk")
        );
        assert_eq!(
            site_from_input("localhost:8080").as_deref(),
            Some("localhost")
        );
        assert_eq!(site_from_input("co.uk"), None);
        assert_eq!(site_from_input("not a site"), None);
        assert_eq!(site_from_input("about:blank"), None);
        assert_eq!(site_from_input(""), None);
    }

    #[test]
    fn the_blocked_sites_field_submits_a_block_or_a_notice() {
        assert_eq!(
            blocked_field_submit("https://www.youtube.com/"),
            Ok(Command::BlockSites(vec!["youtube.com".to_string()]))
        );
        assert_eq!(
            blocked_field_submit("junk text"),
            Err("Not a site.".to_string())
        );
    }

    #[test]
    fn pinning_in_settings_keeps_order_and_is_idempotent() {
        let mut settings = Settings::default();
        set_pinned(&mut settings, "a", true);
        set_pinned(&mut settings, "b", true);
        set_pinned(&mut settings, "a", true);
        assert_eq!(settings.pinned_extensions, vec!["a", "b"]);
        set_pinned(&mut settings, "a", false);
        set_pinned(&mut settings, "a", false);
        assert_eq!(settings.pinned_extensions, vec!["b"]);
    }

    #[test]
    fn the_notice_names_the_action_that_lost_the_chord_and_warns_on_bare_keys() {
        let ctrl_t = KeyChord::new(Modifiers::CONTROL, Code::KeyT);
        assert_eq!(binding_notice(ctrl_t, None), None);
        let note = binding_notice(ctrl_t, Some((ctrl_t, CommandKind::NewTab))).unwrap();
        assert!(note.contains("Ctrl+T"), "{note}");
        assert!(note.contains("New tab"), "{note}");
        let bare = KeyChord::new(Modifiers::empty(), Code::KeyA);
        let note = binding_notice(bare, None).unwrap();
        assert!(note.contains("no modifier"), "{note}");
    }

    fn extension_command(
        name: &str,
        description: &str,
        chord: Option<KeyChord>,
    ) -> ExtensionCommand {
        ExtensionCommand {
            name: name.to_string(),
            description: description.to_string(),
            chord,
        }
    }

    fn extension_named(
        id: &str,
        name: &str,
        enabled: bool,
        commands: Vec<ExtensionCommand>,
    ) -> Extension {
        Extension {
            id: id.to_string(),
            name: name.to_string(),
            version: "1".to_string(),
            description: String::new(),
            enabled,
            icon: None,
            action_title: None,
            side_panel: false,
            commands,
        }
    }

    /// The row of command `command` of extension `owner` in `extensions`,
    /// as the Extensions section draws it, no shortcut switched off.
    fn row_of(
        keymap: &Keymap,
        extensions: &[Extension],
        owner: usize,
        command: usize,
    ) -> (String, Option<String>) {
        row_with(keymap, extensions, &ShortcutsOff::default(), owner, command)
    }

    /// The same row with the shortcuts in `off` switched off.
    fn row_with(
        keymap: &Keymap,
        extensions: &[Extension],
        off: &ShortcutsOff,
        owner: usize,
        command: usize,
    ) -> (String, Option<String>) {
        let chords = input::extension_chords(extensions, off);
        let owner = &extensions[owner];
        shortcut_row(
            keymap,
            extensions,
            &chords,
            owner,
            &owner.commands[command],
            off,
        )
    }

    /// The shortcuts switched off: each `(extension, command)` given.
    fn switched_off(shortcuts: &[(&str, &str)]) -> ShortcutsOff {
        let mut off = ShortcutsOff::default();
        for (extension, command) in shortcuts {
            off.set(extension, command, true);
        }
        off
    }

    /// A picture of the Extensions section, for judging the rows by eye:
    /// `cargo test -p osmena-shell sheet -- --ignored` writes it to
    /// `target/sheets` (or `OSMENA_SHEET_DIR`), light and dark. The first
    /// extension has a shortcut switched off, one on, one the keymap
    /// holds, a command with no keys and one whose description is longer
    /// than the column; the second loses a chord to the first; the third
    /// is disabled, with a shortcut that is switched off besides.
    #[test]
    #[ignore = "writes pictures of the settings window's Extensions section to target/sheets"]
    fn sheet_of_the_extensions_section() {
        let keymap = Keymap::defaults(Platform::MacOs);
        let cmd_shift_x = KeyChord::new(Modifiers::META | Modifiers::SHIFT, Code::KeyX);
        let cmd_shift_l = KeyChord::new(Modifiers::META | Modifiers::SHIFT, Code::KeyL);
        let cmd_shift_f = KeyChord::new(Modifiers::META | Modifiers::SHIFT, Code::KeyF);
        let cmd_t = KeyChord::new(Modifiers::META, Code::KeyT);
        let mut vault = extension_named(
            "vault",
            "Vault",
            true,
            vec![
                extension_command("_execute_action", "", Some(cmd_shift_x)),
                extension_command("lock", "Lock the vault", Some(cmd_shift_l)),
                extension_command("new-item", "New item", Some(cmd_t)),
                extension_command("generate", "Generate a password", None),
                extension_command(
                    "autofill",
                    "Autofill the last used login for the current site",
                    Some(cmd_shift_f),
                ),
            ],
        );
        vault.description = "Passwords, kept".to_string();
        let extensions = [
            vault,
            extension_named(
                "notes",
                "Notes",
                true,
                vec![extension_command("save", "Save a note", Some(cmd_shift_l))],
            ),
            extension_named(
                "reader",
                "Reader",
                false,
                vec![extension_command(
                    "open",
                    "Open the reader",
                    Some(cmd_shift_x),
                )],
            ),
        ];
        let support = ExtensionSupport {
            store_name: "Store",
            store_url: "https://store.example/",
            store_item_id: store_id,
            side_panels: false,
        };
        let dir = match std::env::var_os("OSMENA_SHEET_DIR") {
            Some(dir) => std::path::PathBuf::from(dir),
            None => {
                std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/sheets")
            }
        };
        for dark in [false, true] {
            let mut settings = Settings {
                chrome_color: osmena_core::ChromeColor::Shell,
                pinned_extensions: vec!["vault".to_string()],
                extension_shortcuts_off: switched_off(&[
                    ("vault", "_execute_action"),
                    ("reader", "open"),
                ]),
                ..Settings::default()
            };
            let mut store_input = String::new();
            let mut store_notice = None;
            let mut commands = Vec::new();
            let size = egui::Vec2::new(720.0, 520.0);
            let picture = crate::raster::render(2.0, size, dark, egui::Color32::WHITE, |ui| {
                theme::tint(ui.ctx(), settings.chrome_color);
                let mut section = ExtensionsSection {
                    extensions: &extensions,
                    support: &support,
                    store_input: &mut store_input,
                    store_notice: &mut store_notice,
                    commands: &mut commands,
                };
                egui::CentralPanel::default().show_inside(ui, |ui| {
                    ui.heading("Extensions");
                    ui.add_space(8.0);
                    let mut activity = FormActivity::default();
                    draw_extensions(ui, &mut settings, &mut section, &keymap, &mut activity);
                });
            });
            let theme = if dark { "dark" } else { "light" };
            picture.save_png(&dir.join(format!("settings-extensions-{theme}.png")));
        }
    }

    #[test]
    #[ignore = "writes pictures of the settings window's General section to target/sheets"]
    fn sheet_of_the_general_section() {
        let dir = match std::env::var_os("OSMENA_SHEET_DIR") {
            Some(dir) => std::path::PathBuf::from(dir),
            None => {
                std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/sheets")
            }
        };
        for dark in [false, true] {
            let mut settings = Settings {
                chrome_color: osmena_core::ChromeColor::Shell,
                ..Settings::default()
            };
            let size = egui::Vec2::new(720.0, 620.0);
            let picture = crate::raster::render(2.0, size, dark, egui::Color32::WHITE, |ui| {
                theme::tint(ui.ctx(), settings.chrome_color);
                egui::CentralPanel::default().show_inside(ui, |ui| {
                    ui.heading("General");
                    ui.add_space(8.0);
                    let mut activity = FormActivity::default();
                    draw_general(ui, &mut settings, &mut activity);
                });
            });
            let theme = if dark { "dark" } else { "light" };
            picture.save_png(&dir.join(format!("settings-general-{theme}.png")));
        }
    }

    /// The test brand of this module's sheets: the shell's test brand
    /// (`profiles.rs`), with a build and an update source set per case.
    static SHEET_BRAND: Brand = Brand {
        name: "Test",
        binary: "test",
        data_dir: "Test",
        homepage: "https://home.example/",
        chrome_color: osmena_core::ChromeColor::Slate,
        icon_png: &[],
        version: "0.1.0",
        build: None,
        channel: None,
        updates: None,
        google_client_id: None,
    };

    #[test]
    #[ignore = "writes pictures of the settings window's Updates section to target/sheets"]
    fn sheet_of_the_updates_section() {
        let dir = match std::env::var_os("OSMENA_SHEET_DIR") {
            Some(dir) => std::path::PathBuf::from(dir),
            None => {
                std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/sheets")
            }
        };
        let two = UpdateSource {
            manifest_url: "https://updates.example/latest.toml",
            developer_manifest_url: Some("https://updates.example/developer/latest.toml"),
        };
        let one = UpdateSource {
            developer_manifest_url: None,
            ..two
        };
        let cases = [
            (
                "stable",
                two,
                Some(Channel::Stable),
                131,
                Channel::Stable,
                UpdateStatus::UpToDate,
            ),
            (
                "developer",
                two,
                Some(Channel::Developer),
                140,
                Channel::Developer,
                UpdateStatus::Idle,
            ),
            (
                "waiting",
                two,
                Some(Channel::Developer),
                140,
                Channel::Stable,
                UpdateStatus::UpToDate,
            ),
            (
                "one-channel",
                one,
                None,
                131,
                Channel::Stable,
                UpdateStatus::UpToDate,
            ),
        ];
        for (name, source, stamp, build, followed, status) in cases {
            let brand = Brand {
                build: Some(build),
                channel: stamp,
                updates: Some(source),
                ..SHEET_BRAND
            };
            for dark in [false, true] {
                let mut settings = Settings {
                    chrome_color: osmena_core::ChromeColor::Shell,
                    ..Settings::default()
                };
                let size = egui::Vec2::new(720.0, 260.0);
                let picture = crate::raster::render(2.0, size, dark, egui::Color32::WHITE, |ui| {
                    theme::tint(ui.ctx(), settings.chrome_color);
                    egui::CentralPanel::default().show_inside(ui, |ui| {
                        ui.heading("Updates");
                        ui.add_space(8.0);
                        let mut activity = FormActivity::default();
                        let mut commands = Vec::new();
                        let section = UpdatesSection {
                            brand: &brand,
                            status: &status,
                            channel: followed,
                            can_update: true,
                        };
                        draw_updates(ui, &mut settings, section, &mut activity, &mut commands);
                    });
                });
                let theme = if dark { "dark" } else { "light" };
                picture.save_png(&dir.join(format!("settings-updates-{name}-{theme}.png")));
            }
        }
    }

    /// The row is cut at the column's width, from its end: the keys
    /// stand first, so no description is long enough to hide them.
    #[test]
    fn a_row_leads_with_its_keys_so_a_long_description_cannot_hide_them() {
        let keymap = Keymap::defaults(Platform::Windows);
        let ctrl_shift_l = KeyChord::new(Modifiers::CONTROL | Modifiers::SHIFT, Code::KeyL);
        let long = "Autofill the last used login for the current site";
        let row = single_row(
            &keymap,
            extension_command("autofill", long, Some(ctrl_shift_l)),
        );
        assert_eq!(row, (format!("Ctrl+Shift+L: {long}"), None));
        assert!(row.0.starts_with("Ctrl+Shift+L: "), "{}", row.0);
        // Off, and held by the keymap: the keys lead there too.
        let extensions = [extension_named(
            "vault",
            "Vault",
            true,
            vec![extension_command("autofill", long, Some(ctrl_shift_l))],
        )];
        let off = switched_off(&[("vault", "autofill")]);
        let row = row_with(&keymap, &extensions, &off, 0, 0);
        assert!(row.0.starts_with("Ctrl+Shift+L: "), "{}", row.0);
        let ctrl_t = KeyChord::new(Modifiers::CONTROL, Code::KeyT);
        let row = single_row(&keymap, extension_command("autofill", long, Some(ctrl_t)));
        assert!(row.0.starts_with("Ctrl+T: "), "{}", row.0);
        // And that there are none is said first as well.
        let row = single_row(&keymap, extension_command("autofill", long, None));
        assert_eq!(row.0, format!("No shortcut: {long}"));
    }

    /// The pointer over a switch is told the whole row, which the column
    /// may have cut, and then what the switch does.
    #[test]
    fn a_switchs_hover_is_the_whole_row_and_what_the_switch_does() {
        let hover = switch_hover("Ctrl+Shift+L: Autofill the last used login");
        assert_eq!(
            hover,
            format!("Ctrl+Shift+L: Autofill the last used login\n{SHORTCUT_SWITCH_HINT}")
        );
    }

    #[test]
    fn a_switched_off_shortcut_keeps_its_keys_in_the_row_and_says_it_is_off() {
        let keymap = Keymap::defaults(Platform::Windows);
        let ctrl_shift_x = KeyChord::new(Modifiers::CONTROL | Modifiers::SHIFT, Code::KeyX);
        let extensions = [extension_named(
            "vault",
            "Vault",
            true,
            vec![
                extension_command("_execute_action", "", Some(ctrl_shift_x)),
                extension_command("lock", "Lock the vault", Some(ctrl_shift_x)),
            ],
        )];
        let off = switched_off(&[("vault", "_execute_action")]);
        assert_eq!(
            row_with(&keymap, &extensions, &off, 0, 0),
            (
                "Ctrl+Shift+X: Activate the extension".to_string(),
                Some("Off: Ctrl+Shift+X is left to the page".to_string())
            )
        );
        // The keys are then the next command's that declares them, and
        // its row is live; a named command is switched off the same way.
        assert_eq!(
            row_with(&keymap, &extensions, &off, 0, 1),
            ("Ctrl+Shift+X: Lock the vault".to_string(), None)
        );
        let both = switched_off(&[("vault", "_execute_action"), ("vault", "lock")]);
        assert_eq!(
            row_with(&keymap, &extensions, &both, 0, 1),
            (
                "Ctrl+Shift+X: Lock the vault".to_string(),
                Some("Off: Ctrl+Shift+X is left to the page".to_string())
            )
        );
    }

    #[test]
    fn a_switched_off_shortcut_holds_no_chord_for_a_later_extension() {
        let keymap = Keymap::defaults(Platform::Windows);
        let ctrl_e = KeyChord::new(Modifiers::CONTROL, Code::KeyE);
        let extensions = [
            extension_named(
                "reader",
                "Reader",
                true,
                vec![extension_command("open", "Open the reader", Some(ctrl_e))],
            ),
            extension_named(
                "notes",
                "Notes",
                true,
                vec![extension_command("save", "Save a note", Some(ctrl_e))],
            ),
        ];
        let off = switched_off(&[("reader", "open")]);
        assert_eq!(
            row_with(&keymap, &extensions, &off, 1, 0),
            ("Ctrl+E: Save a note".to_string(), None)
        );
        // The other way about, the earlier one is live and the later is
        // off by the user's choice, which is what its row says.
        let off = switched_off(&[("notes", "save")]);
        assert_eq!(
            row_with(&keymap, &extensions, &off, 0, 0),
            ("Ctrl+E: Open the reader".to_string(), None)
        );
        assert_eq!(
            row_with(&keymap, &extensions, &off, 1, 0),
            (
                "Ctrl+E: Save a note".to_string(),
                Some("Off: Ctrl+E is left to the page".to_string())
            )
        );
    }

    #[test]
    fn the_keymap_line_stands_for_a_switched_off_shortcut_too() {
        let keymap = Keymap::defaults(Platform::Windows);
        let ctrl_t = KeyChord::new(Modifiers::CONTROL, Code::KeyT);
        let extensions = [extension_named(
            "reader",
            "Reader",
            true,
            vec![extension_command("open", "Open the reader", Some(ctrl_t))],
        )];
        let off = switched_off(&[("reader", "open")]);
        assert_eq!(
            row_with(&keymap, &extensions, &off, 0, 0),
            (
                "Ctrl+T: Open the reader".to_string(),
                Some("Not active: Ctrl+T is the shortcut for New tab".to_string())
            )
        );
    }

    #[test]
    fn a_switched_off_shortcut_of_a_disabled_extension_says_it_is_off() {
        let keymap = Keymap::defaults(Platform::Windows);
        let ctrl_e = KeyChord::new(Modifiers::CONTROL, Code::KeyE);
        let extensions = [extension_named(
            "reader",
            "Reader",
            false,
            vec![extension_command("open", "Open the reader", Some(ctrl_e))],
        )];
        let off = switched_off(&[("reader", "open")]);
        assert_eq!(
            row_with(&keymap, &extensions, &off, 0, 0).1.as_deref(),
            Some("Off: Ctrl+E is left to the page")
        );
    }

    /// The row's switch: none where there are no keys to switch, else
    /// whether the shortcut is on, whatever else holds the keys.
    #[test]
    fn a_row_has_a_switch_only_where_the_extension_suggests_keys() {
        let ctrl_e = KeyChord::new(Modifiers::CONTROL, Code::KeyE);
        let ctrl_t = KeyChord::new(Modifiers::CONTROL, Code::KeyT);
        let reader = extension_named(
            "reader",
            "Reader",
            true,
            vec![
                extension_command("open", "Open the reader", Some(ctrl_e)),
                extension_command("close", "Close the reader", None),
                extension_command("new", "New note", Some(ctrl_t)),
            ],
        );
        let none = ShortcutsOff::default();
        assert_eq!(
            shortcut_switch(&reader, &reader.commands[0], &none),
            Some(true)
        );
        assert_eq!(shortcut_switch(&reader, &reader.commands[1], &none), None);
        assert_eq!(
            shortcut_switch(&reader, &reader.commands[2], &none),
            Some(true)
        );
        let off = switched_off(&[("reader", "open"), ("reader", "close"), ("reader", "new")]);
        assert_eq!(
            shortcut_switch(&reader, &reader.commands[0], &off),
            Some(false)
        );
        assert_eq!(shortcut_switch(&reader, &reader.commands[1], &off), None);
        // Held by the keymap (Ctrl+T): the switch still shows and can be
        // set, for the day the keymap lets the keys go.
        assert_eq!(
            shortcut_switch(&reader, &reader.commands[2], &off),
            Some(false)
        );
        // Another extension's switch is not this one's.
        let other = switched_off(&[("notes", "open")]);
        assert_eq!(
            shortcut_switch(&reader, &reader.commands[0], &other),
            Some(true)
        );
    }

    /// Flipping the row's switch is a command, for `dispatch` to carry out.
    #[test]
    fn flipping_a_rows_switch_asks_for_the_shortcut_by_extension_and_command() {
        let reader = extension_named(
            "reader",
            "Reader",
            true,
            vec![extension_command("open", "Open the reader", None)],
        );
        assert_eq!(
            switch_command(&reader, &reader.commands[0], false),
            Command::SetExtensionShortcut {
                extension: "reader".to_string(),
                command: "open".to_string(),
                enabled: false,
            }
        );
    }

    /// The row of one command of an extension that is the only one installed.
    fn single_row(keymap: &Keymap, command: ExtensionCommand) -> (String, Option<String>) {
        row_of(
            keymap,
            &[extension_named("solo", "Solo", true, vec![command])],
            0,
            0,
        )
    }

    #[test]
    fn a_shortcut_row_names_the_keys_and_who_took_them() {
        let keymap = Keymap::defaults(Platform::Windows);
        let ctrl_e = KeyChord::new(Modifiers::CONTROL, Code::KeyE);
        let ctrl_t = KeyChord::new(Modifiers::CONTROL, Code::KeyT);
        // Free: the description and the keys, nothing to add.
        assert_eq!(
            single_row(
                &keymap,
                extension_command("toggle", "Toggle the panel", Some(ctrl_e))
            ),
            ("Ctrl+E: Toggle the panel".to_string(), None)
        );
        // Overridden: the same line, and the action that has the keys.
        assert_eq!(
            single_row(
                &keymap,
                extension_command("toggle", "Toggle the panel", Some(ctrl_t))
            ),
            (
                "Ctrl+T: Toggle the panel".to_string(),
                Some("Not active: Ctrl+T is the shortcut for New tab".to_string())
            )
        );
        // No key suggested.
        assert_eq!(
            single_row(
                &keymap,
                extension_command("toggle", "Toggle the panel", None)
            ),
            ("No shortcut: Toggle the panel".to_string(), None)
        );
        // No description: the reserved names read as what they do, any
        // other name stands for itself.
        assert_eq!(
            single_row(
                &keymap,
                extension_command("_execute_action", " ", Some(ctrl_e))
            )
            .0,
            "Ctrl+E: Activate the extension"
        );
        assert_eq!(
            single_row(
                &keymap,
                extension_command("_execute_side_panel", "", Some(ctrl_e))
            )
            .0,
            "Ctrl+E: Open the side panel"
        );
        assert_eq!(
            single_row(&keymap, extension_command("save-page", "", None)).0,
            "No shortcut: save-page"
        );
    }

    #[test]
    fn a_blank_name_on_the_taker_falls_back_to_its_id() {
        let keymap = Keymap::defaults(Platform::Windows);
        let ctrl_e = KeyChord::new(Modifiers::CONTROL, Code::KeyE);
        let extensions = [
            extension_named(
                "reader",
                "  ",
                true,
                vec![extension_command("open", "Open the reader", Some(ctrl_e))],
            ),
            extension_named(
                "notes",
                "Notes",
                true,
                vec![extension_command("save", "Save a note", Some(ctrl_e))],
            ),
        ];
        assert_eq!(
            row_of(&keymap, &extensions, 1, 0),
            (
                "Ctrl+E: Save a note".to_string(),
                Some("Not active: Ctrl+E is reader's shortcut".to_string())
            )
        );
    }

    #[test]
    fn a_later_extension_is_not_active_where_an_earlier_one_holds_the_chord() {
        let keymap = Keymap::defaults(Platform::Windows);
        let ctrl_e = KeyChord::new(Modifiers::CONTROL, Code::KeyE);
        let extensions = [
            extension_named(
                "reader",
                "Reader",
                true,
                vec![extension_command("open", "Open the reader", Some(ctrl_e))],
            ),
            extension_named(
                "notes",
                "Notes",
                true,
                vec![extension_command("save", "Save a note", Some(ctrl_e))],
            ),
        ];
        // The first holder: live, no line.
        assert_eq!(
            row_of(&keymap, &extensions, 0, 0),
            ("Ctrl+E: Open the reader".to_string(), None)
        );
        // The later one: its key runs the earlier extension's command.
        assert_eq!(
            row_of(&keymap, &extensions, 1, 0),
            (
                "Ctrl+E: Save a note".to_string(),
                Some("Not active: Ctrl+E is Reader's shortcut".to_string())
            )
        );
    }

    #[test]
    fn a_second_command_of_one_extension_is_not_active_where_its_first_holds_the_chord() {
        let keymap = Keymap::defaults(Platform::Windows);
        let ctrl_e = KeyChord::new(Modifiers::CONTROL, Code::KeyE);
        let extensions = [extension_named(
            "reader",
            "Reader",
            true,
            vec![
                extension_command("open", "Open the reader", Some(ctrl_e)),
                extension_command("close", "Close the reader", Some(ctrl_e)),
            ],
        )];
        assert_eq!(
            row_of(&keymap, &extensions, 0, 0),
            ("Ctrl+E: Open the reader".to_string(), None)
        );
        assert_eq!(
            row_of(&keymap, &extensions, 0, 1),
            (
                "Ctrl+E: Close the reader".to_string(),
                Some("Not active: Ctrl+E is the shortcut for Open the reader".to_string())
            )
        );
    }

    #[test]
    fn a_later_extension_declaring_a_chord_with_a_lock_key_is_not_active_either() {
        let keymap = Keymap::defaults(Platform::Windows);
        let ctrl_e = KeyChord::new(Modifiers::CONTROL, Code::KeyE);
        // The same chord, with Caps Lock held in the manifest's struct.
        let ctrl_e_locked = KeyChord {
            modifiers: Modifiers::CONTROL | Modifiers::CAPS_LOCK,
            code: Code::KeyE,
        };
        let extensions = [
            extension_named(
                "reader",
                "Reader",
                true,
                vec![extension_command("open", "Open the reader", Some(ctrl_e))],
            ),
            extension_named(
                "notes",
                "Notes",
                true,
                vec![extension_command(
                    "save",
                    "Save a note",
                    Some(ctrl_e_locked),
                )],
            ),
        ];
        assert_eq!(
            row_of(&keymap, &extensions, 1, 0),
            (
                "Ctrl+E: Save a note".to_string(),
                Some("Not active: Ctrl+E is Reader's shortcut".to_string())
            )
        );
    }

    #[test]
    fn a_disabled_extension_is_not_active_and_holds_no_chord_for_a_later_one() {
        let keymap = Keymap::defaults(Platform::Windows);
        let ctrl_e = KeyChord::new(Modifiers::CONTROL, Code::KeyE);
        let extensions = [
            extension_named(
                "reader",
                "Reader",
                false,
                vec![extension_command("open", "Open the reader", Some(ctrl_e))],
            ),
            extension_named(
                "notes",
                "Notes",
                true,
                vec![extension_command("save", "Save a note", Some(ctrl_e))],
            ),
        ];
        assert_eq!(
            row_of(&keymap, &extensions, 0, 0),
            (
                "Ctrl+E: Open the reader".to_string(),
                Some("Not active: the extension is off".to_string())
            )
        );
        // The later extension's key does fire, so its row is live.
        assert_eq!(
            row_of(&keymap, &extensions, 1, 0),
            ("Ctrl+E: Save a note".to_string(), None)
        );
    }

    #[test]
    fn the_keymap_override_wins_over_an_extension_holding_the_chord() {
        let keymap = Keymap::defaults(Platform::Windows);
        let ctrl_t = KeyChord::new(Modifiers::CONTROL, Code::KeyT);
        let keymap_line = "Not active: Ctrl+T is the shortcut for New tab";
        let live = [
            extension_named(
                "reader",
                "Reader",
                true,
                vec![extension_command("open", "Open the reader", Some(ctrl_t))],
            ),
            extension_named(
                "notes",
                "Notes",
                true,
                vec![extension_command("save", "Save a note", Some(ctrl_t))],
            ),
        ];
        assert_eq!(
            row_of(&keymap, &live, 1, 0),
            (
                "Ctrl+T: Save a note".to_string(),
                Some(keymap_line.to_string())
            )
        );
        let disabled = [extension_named(
            "reader",
            "Reader",
            false,
            vec![extension_command("open", "Open the reader", Some(ctrl_t))],
        )];
        assert_eq!(
            row_of(&keymap, &disabled, 0, 0),
            (
                "Ctrl+T: Open the reader".to_string(),
                Some(keymap_line.to_string())
            )
        );
    }
}
