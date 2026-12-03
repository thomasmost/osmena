//! The Diagnostics panel: an overlay over the window, like the Launch
//! Panel, that is read and worked by keys alone. The shell hands it a
//! `DiagnosticsView`; it answers with `Command`s. The rows and the keys
//! are pure functions, tested here; `chrome/diagnostics_tests.rs` drives
//! the drawn panel.

use std::path::PathBuf;
use std::time::Duration;

use egui::{Align2, Color32, FontId, Id, Margin, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use osmena_core::diagnostics::{
    DiagnosticsView, Fact, Finding, Incident, InputFacts, PointerTest, Severity, WindowFacts,
    hold_name, side_name,
};
use osmena_core::{Command, Window, WindowId};

use crate::chrome::{ChromeContext, ChromeState, Palette};
use crate::launch::{ENTRANCE_RISE, ENTRANCE_SECS};
use crate::theme;

/// The panel's widest; narrower windows get what is left of 48 points.
const PANEL_WIDTH: f32 = 720.0;
const PANEL_PADDING: f32 = 18.0;
const ROW_HEIGHT: f32 = 24.0;
/// Where a line's value starts, from the row's left edge.
const VALUE_COLUMN: f32 = 230.0;
/// The space a label keeps clear of the value's column.
const LABEL_GUTTER: f32 = 12.0;

/// The keys of this frame that are the open panel's, taken out of egui's
/// input together with every other key and text event: while the panel is
/// open nothing of the chrome (the strip's Escape, the address bar, a
/// question's field, the Launch Panel) reads a key. Called once a frame,
/// first thing in `chrome::draw`. Empty, and the input untouched, while the
/// panel is closed.
pub(crate) fn take_keys(ctx: &egui::Context, state: &ChromeState) -> Vec<PanelKey> {
    if !state.diagnostics_open() {
        return Vec::new();
    }
    // The closure touches its argument alone: `input_mut` holds the
    // context's lock for writing.
    ctx.input_mut(|input| {
        let mut keys = Vec::new();
        input.events.retain(|event| match event {
            egui::Event::Key {
                key,
                pressed,
                modifiers,
                ..
            } => {
                if *pressed && let Some(key) = PanelKey::of(*key, *modifiers) {
                    keys.push(key);
                }
                false
            }
            egui::Event::Text(_) => false,
            _ => true,
        });
        keys
    })
}

/// Draw the panel over the window, when open, and return the commands it
/// produced. `keys` are this frame's, from [`take_keys`]. A press of the
/// pointer outside the panel does not close it: the pointer test counts
/// presses anywhere in the window. Escape and the command close.
pub(crate) fn draw_panel(
    ui: &mut Ui,
    window: &Window,
    context: &ChromeContext<'_>,
    state: &mut ChromeState,
    keys: Vec<PanelKey>,
) -> Vec<Command> {
    let Some(mut panel) = state.diagnostics.take() else {
        return Vec::new();
    };
    let ctx = ui.ctx().clone();
    let content = ctx.content_rect();
    let palette = Palette::new(context.color, ui.visuals().dark_mode);
    let mut commands = Vec::new();
    let mut close = false;

    let area_id = Id::new(("diagnostics", window.id));
    let layer = egui::LayerId::new(egui::Order::Foreground, area_id);
    let entrance = area_id.with("entrance");
    if panel.fresh {
        ctx.animate_value_with_time(entrance, 0.0, 0.0);
        // The keyboard is the panel's: a field of the chrome that had it
        // would otherwise keep its caret and its selection.
        ctx.memory_mut(|memory| {
            if let Some(id) = memory.focused() {
                memory.surrender_focus(id);
            }
        });
        // Over a question or the Launch Panel that is open already.
        ctx.move_to_top(layer);
        panel.fresh = false;
    }
    let t = ctx.animate_value_with_time(entrance, 1.0, ENTRANCE_SECS);
    let t = 1.0 - (1.0 - t).powi(3);

    let list = |panel: &DiagnosticsPanel| {
        rows(
            context.diagnostics,
            context.profile_dir,
            window.id,
            &panel.open,
        )
    };
    let mut shown = list(&panel);
    for key in keys {
        let outcome = press(&mut panel, &shown, key, window.id);
        commands.extend(outcome.command);
        close |= outcome.close;
        shown = list(&panel);
    }
    panel.focus = panel.focus.min(shown.len().saturating_sub(1));

    ctx.layer_painter(layer).rect_filled(
        content,
        0.0,
        Color32::from_black_alpha((96.0 * t).round() as u8),
    );
    let width = (content.width() - 48.0).clamp(280.0, PANEL_WIDTH);
    let top = content.top() + content.height() * 0.06;
    let top_left = Pos2::new(
        content.center().x - width / 2.0,
        top + ENTRANCE_RISE * (1.0 - t),
    );
    let max_height = (content.bottom() - top - 24.0).max(120.0);
    let inner = width - 2.0 * PANEL_PADDING;
    let mut clicked: Option<usize> = None;
    egui::Area::new(area_id)
        .order(egui::Order::Foreground)
        .fixed_pos(top_left)
        .show(&ctx, |ui| {
            ui.set_opacity(t);
            egui::Frame::new()
                .fill(palette.surface)
                .stroke(Stroke::new(1.0_f32, palette.hairline))
                .corner_radius(theme::PANEL)
                .shadow(theme::PANEL_SHADOW)
                .inner_margin(Margin::same(PANEL_PADDING as i8))
                .show(ui, |ui| {
                    ui.set_width(inner);
                    title_row(ui, &palette, inner);
                    // An explicit height, as the Launch Panel's box has:
                    // an area sizes its ui by its own last frame.
                    let box_height = max_height - 2.0 * PANEL_PADDING - 2.0 * ROW_HEIGHT;
                    // Always the box's height: a list that shrinks to its
                    // first frame's content (none yet) would show a few rows.
                    egui::ScrollArea::vertical()
                        .max_height(box_height)
                        .min_scrolled_height(box_height)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for (index, row) in shown.iter().enumerate() {
                                let focused = index == panel.focus;
                                let response = draw_row(ui, &palette, inner, row, focused);
                                if focused && panel.reveal {
                                    ui.scroll_to_rect(response.rect, None);
                                }
                                if response.clicked() {
                                    clicked = Some(index);
                                }
                            }
                        });
                    hint_row(ui, &palette, inner);
                });
        });
    panel.reveal = false;
    // A click on a row is the focus moved there and Enter: the pointer
    // may work the panel, and nothing in it needs one.
    if let Some(index) = clicked {
        panel.focus = index;
        let outcome = press(&mut panel, &shown, PanelKey::Enter, window.id);
        commands.extend(outcome.command);
    }
    if !close {
        state.diagnostics = Some(panel);
    }
    commands
}

/// The title of the panel.
fn title_row(ui: &mut Ui, palette: &Palette, inner: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(inner, ROW_HEIGHT), Sense::hover());
    ui.painter().with_clip_rect(rect).text(
        Pos2::new(rect.left(), rect.center().y),
        Align2::LEFT_CENTER,
        "Diagnostics",
        FontId::new(16.0, egui::FontFamily::Name(theme::MEDIUM.into())),
        palette.ink,
    );
}

/// The key hint under the rows.
fn hint_row(ui: &mut Ui, palette: &Palette, inner: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(inner, ROW_HEIGHT), Sense::hover());
    ui.painter().with_clip_rect(rect).text(
        Pos2::new(rect.left(), rect.center().y),
        Align2::LEFT_CENTER,
        "Up and Down move. Enter opens. S save, C copy, O folder, R reset. Esc closes.",
        FontId::proportional(12.0),
        palette.ink.gamma_multiply(0.6),
    );
}

/// One row of the panel, drawn across `inner` points; the focused row is
/// filled with the selection colour, a hovered one with the hover colour.
fn draw_row(
    ui: &mut Ui,
    palette: &Palette,
    inner: f32,
    row: &Row,
    focused: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(inner, ROW_HEIGHT), Sense::click());
    let painter = ui.painter().with_clip_rect(rect);
    if focused {
        painter.rect_filled(rect, theme::CORNER, palette.selection);
    } else if response.hovered() {
        painter.rect_filled(rect, theme::CORNER, palette.hover);
    }
    let tone_color = |tone: &Tone| match tone {
        Tone::Plain => palette.ink,
        Tone::Warning => ui.visuals().warn_fg_color,
        Tone::Error => ui.visuals().error_fg_color,
    };
    let centre = rect.center().y;
    match row {
        Row::Action(action) => {
            painter.text(
                Pos2::new(rect.left() + 10.0, centre),
                Align2::LEFT_CENTER,
                action.label(),
                FontId::proportional(13.0),
                palette.ink,
            );
            painter.text(
                Pos2::new(rect.right() - 10.0, centre),
                Align2::RIGHT_CENTER,
                action.letter().to_string(),
                FontId::proportional(13.0),
                palette.accent,
            );
        }
        Row::Notice { text, tone } => {
            painter.text(
                Pos2::new(rect.left() + 10.0, centre),
                Align2::LEFT_CENTER,
                text,
                FontId::proportional(13.0),
                tone_color(tone),
            );
        }
        Row::Heading {
            section,
            open,
            count,
        } => {
            painter.text(
                Pos2::new(rect.left() + 10.0, centre),
                Align2::LEFT_CENTER,
                format!("{} · {count}", section.title()),
                FontId::new(13.0, egui::FontFamily::Name(theme::MEDIUM.into())),
                palette.ink,
            );
            let hint = if *open {
                "Enter folds"
            } else {
                "Enter unfolds"
            };
            painter.text(
                Pos2::new(rect.right() - 10.0, centre),
                Align2::RIGHT_CENTER,
                hint,
                FontId::proportional(12.0),
                palette.ink.gamma_multiply(0.6),
            );
            painter.hline(
                rect.x_range(),
                rect.bottom(),
                Stroke::new(1.0_f32, palette.hairline),
            );
        }
        Row::Line { label, value, tone } => {
            // A label is cut short of the value's column, so that a long
            // title never runs into the value beside it.
            let label_clip = Rect::from_min_max(
                rect.min,
                Pos2::new(rect.left() + VALUE_COLUMN - LABEL_GUTTER, rect.bottom()),
            );
            ui.painter().with_clip_rect(label_clip).text(
                Pos2::new(rect.left() + 22.0, centre),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(13.0),
                palette.ink.gamma_multiply(0.75),
            );
            painter.text(
                Pos2::new(rect.left() + VALUE_COLUMN, centre),
                Align2::LEFT_CENTER,
                value,
                FontId::proportional(13.0),
                tone_color(tone),
            );
        }
        Row::Incident { text, report } => {
            painter.text(
                Pos2::new(rect.left() + 22.0, centre),
                Align2::LEFT_CENTER,
                text,
                FontId::proportional(13.0),
                palette.ink,
            );
            if report.is_some() {
                painter.text(
                    Pos2::new(rect.right() - 10.0, centre),
                    Align2::RIGHT_CENTER,
                    "Enter shows the report",
                    FontId::proportional(12.0),
                    palette.accent,
                );
            }
        }
    }
    response
}

/// How many rows Page Up and Page Down move by.
pub(crate) const PAGE: usize = 10;

/// A part of the panel that Enter on its heading folds and unfolds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Section {
    Findings,
    Input,
    PointerTest,
    Incidents,
    Tabs,
}

impl Section {
    /// The heading's words.
    pub(crate) fn title(self) -> &'static str {
        match self {
            Section::Findings => "Findings",
            Section::Input => "Input in this window",
            Section::PointerTest => "Pointer test",
            Section::Incidents => "Incidents of this run",
            Section::Tabs => "Tabs and views",
        }
    }
}

/// One of the panel's four actions, each with a letter that runs it
/// from any row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Save,
    Copy,
    Reveal,
    Reset,
}

impl Action {
    /// The actions, in the order the panel lists them.
    pub(crate) const ALL: [Action; 4] = [Action::Save, Action::Copy, Action::Reveal, Action::Reset];

    /// The button's words.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Action::Save => "Save report",
            Action::Copy => "Copy report",
            Action::Reveal => "Show reports folder",
            Action::Reset => "Reset input",
        }
    }

    /// The letter that runs the action from any row.
    pub(crate) fn letter(self) -> char {
        match self {
            Action::Save => 'S',
            Action::Copy => 'C',
            Action::Reveal => 'O',
            Action::Reset => 'R',
        }
    }

    /// The command the action sends for `window`.
    pub(crate) fn command(self, window: WindowId) -> Command {
        match self {
            Action::Save => Command::SaveDiagnosticReport(window),
            Action::Copy => Command::CopyDiagnosticReport(window),
            Action::Reveal => Command::RevealDiagnostics(None),
            Action::Reset => Command::ResetInput(window),
        }
    }
}

/// How a line is coloured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tone {
    Plain,
    Warning,
    Error,
}

/// One row of the panel. The focus moves over every row; Enter acts on
/// an action, a heading, and an incident that has a report.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Row {
    /// One of the four actions.
    Action(Action),
    /// What the last save did, or why nothing can be saved.
    Notice { text: String, tone: Tone },
    /// A section's heading, with its line count and whether it is open.
    Heading {
        section: Section,
        open: bool,
        count: usize,
    },
    /// A labelled fact or finding.
    Line {
        label: String,
        value: String,
        tone: Tone,
    },
    /// An incident of this run, with its report when it has one.
    Incident {
        text: String,
        report: Option<PathBuf>,
    },
}

/// The panel's state while it is open.
#[derive(Clone, Debug, PartialEq)]
pub struct DiagnosticsPanel {
    /// The row the keys act on: an index into the panel's rows.
    pub(crate) focus: usize,
    /// The sections unfolded.
    pub(crate) open: Vec<Section>,
    /// The focused row is scrolled into sight by the next frame.
    pub(crate) reveal: bool,
    /// The first frame: the entrance starts and the keyboard is taken
    /// from whatever field of the chrome had it.
    pub(crate) fresh: bool,
}

impl DiagnosticsPanel {
    /// A new panel with the focus on the first row and every section open.
    pub(crate) fn new() -> DiagnosticsPanel {
        DiagnosticsPanel {
            focus: 0,
            open: vec![
                Section::Findings,
                Section::Input,
                Section::PointerTest,
                Section::Incidents,
            ],
            reveal: true,
            fresh: true,
        }
    }

    /// Unfold a section that is folded, fold one that is open.
    fn toggle(&mut self, section: Section) {
        match self.open.iter().position(|s| *s == section) {
            Some(index) => {
                self.open.remove(index);
            }
            None => self.open.push(section),
        }
    }
}

/// A key the panel answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PanelKey {
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    Enter,
    Escape,
    /// An unmodified letter, in upper case.
    Letter(char),
}

impl PanelKey {
    /// The panel's key for an egui key press, or `None` for one it does
    /// not answer. A press with Ctrl, Alt or Cmd is a chord, never the
    /// panel's.
    pub(crate) fn of(key: egui::Key, modifiers: egui::Modifiers) -> Option<PanelKey> {
        if modifiers.ctrl || modifiers.alt || modifiers.command || modifiers.mac_cmd {
            return None;
        }
        Some(match key {
            egui::Key::ArrowUp => PanelKey::Up,
            egui::Key::ArrowDown => PanelKey::Down,
            egui::Key::Home => PanelKey::Home,
            egui::Key::End => PanelKey::End,
            egui::Key::PageUp => PanelKey::PageUp,
            egui::Key::PageDown => PanelKey::PageDown,
            egui::Key::Enter => PanelKey::Enter,
            egui::Key::Escape => PanelKey::Escape,
            egui::Key::S => PanelKey::Letter('S'),
            egui::Key::C => PanelKey::Letter('C'),
            egui::Key::O => PanelKey::Letter('O'),
            egui::Key::R => PanelKey::Letter('R'),
            _ => return None,
        })
    }
}

/// What a key did besides moving the focus.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Outcome {
    /// The command the key asks for, if any.
    pub(crate) command: Option<Command>,
    /// Whether the key closes the panel.
    pub(crate) close: bool,
}

/// Apply `key` to the panel showing `rows` over `window`.
pub(crate) fn press(
    panel: &mut DiagnosticsPanel,
    rows: &[Row],
    key: PanelKey,
    window: WindowId,
) -> Outcome {
    let last = rows.len().saturating_sub(1);
    let mut outcome = Outcome::default();
    match key {
        PanelKey::Up => panel.focus = panel.focus.saturating_sub(1),
        PanelKey::Down => panel.focus += 1,
        PanelKey::Home => panel.focus = 0,
        PanelKey::End => panel.focus = last,
        PanelKey::PageUp => panel.focus = panel.focus.saturating_sub(PAGE),
        PanelKey::PageDown => panel.focus += PAGE,
        PanelKey::Enter => match rows.get(panel.focus) {
            Some(Row::Action(action)) => outcome.command = Some(action.command(window)),
            Some(Row::Heading { section, .. }) => panel.toggle(*section),
            Some(Row::Incident {
                report: Some(path), ..
            }) => outcome.command = Some(Command::RevealDiagnostics(Some(path.clone()))),
            _ => {}
        },
        PanelKey::Escape => outcome.close = true,
        PanelKey::Letter(letter) => {
            if let Some(action) = Action::ALL.into_iter().find(|a| a.letter() == letter) {
                outcome.command = Some(action.command(window));
                if let Some(index) = rows.iter().position(|row| *row == Row::Action(action)) {
                    panel.focus = index;
                }
            }
        }
    }
    panel.focus = panel.focus.min(last);
    panel.reveal = true;
    outcome
}

/// The panel's rows for `view`, as seen from `window` of the profile
/// whose directory is `profile`, with the sections in `open` unfolded:
/// the four actions, the notice about saving, then each section's
/// heading with its lines under it when it is open.
pub(crate) fn rows(
    view: Option<&DiagnosticsView>,
    profile: &str,
    window: WindowId,
    open: &[Section],
) -> Vec<Row> {
    let mut rows: Vec<Row> = Action::ALL.into_iter().map(Row::Action).collect();
    let Some(view) = view else {
        rows.push(Row::Line {
            label: "Gathering facts".into(),
            value: String::new(),
            tone: Tone::Plain,
        });
        return rows;
    };
    if let Some(why) = &view.cannot_save {
        rows.push(Row::Notice {
            text: format!("Reports cannot be saved: {why}"),
            tone: Tone::Error,
        });
    } else if let Some(path) = &view.last_saved {
        rows.push(Row::Notice {
            text: format!("Saved {} (its path is on the clipboard)", path.display()),
            tone: Tone::Plain,
        });
    }
    let facts = window_facts(view, profile, window);
    let sections = [
        (Section::Findings, finding_lines(&view.findings)),
        (
            Section::Input,
            match facts {
                Some(facts) => input_lines(&facts.input),
                None => vec![Row::Line {
                    label: "No facts for this window yet".into(),
                    value: String::new(),
                    tone: Tone::Plain,
                }],
            },
        ),
        (Section::PointerTest, pointer_test_lines(&view.pointer_test)),
        (Section::Incidents, incident_rows(&view.incidents)),
        (Section::Tabs, tab_lines(view, profile, window)),
    ];
    for (section, lines) in sections {
        let is_open = open.contains(&section);
        rows.push(Row::Heading {
            section,
            open: is_open,
            count: lines.len(),
        });
        if is_open {
            rows.extend(lines);
        }
    }
    rows
}

/// The window's facts, found by profile and then by id: core ids are per
/// profile, and a snapshot holds every open profile.
fn window_facts<'a>(
    view: &'a DiagnosticsView,
    profile: &str,
    window: WindowId,
) -> Option<&'a WindowFacts> {
    view.snapshot
        .as_ref()?
        .profiles
        .iter()
        .find(|p| p.name == profile)?
        .windows
        .iter()
        .find(|w| w.id == window)
}

/// The profile's own facts, found by its directory name.
fn profile_engine<'a>(view: &'a DiagnosticsView, profile: &str) -> Option<&'a [Fact]> {
    view.snapshot
        .as_ref()?
        .profiles
        .iter()
        .find(|p| p.name == profile)
        .map(|p| p.engine.as_slice())
}

/// One line per finding, or one saying there is none.
fn finding_lines(findings: &[Finding]) -> Vec<Row> {
    if findings.is_empty() {
        return vec![Row::Line {
            label: "Nothing looks wrong".into(),
            value: String::new(),
            tone: Tone::Plain,
        }];
    }
    findings
        .iter()
        .map(|finding| Row::Line {
            label: finding.title.clone(),
            value: format!("{} ({})", finding.detail, finding.owner),
            tone: match finding.severity {
                Severity::Error => Tone::Error,
                Severity::Warning => Tone::Warning,
                Severity::Note => Tone::Plain,
            },
        })
        .collect()
}

/// The window's input, as the rows of the Input section.
fn input_lines(input: &InputFacts) -> Vec<Row> {
    let line = |label: &str, value: String| Row::Line {
        label: label.into(),
        value,
        tone: Tone::Plain,
    };
    let capture = match &input.capture {
        None => "none".to_string(),
        Some(capture) => {
            let view = match capture.view {
                Some(id) => format!(", view {}", id.0),
                None => String::new(),
            };
            format!(
                "{} holds {} for {}{}",
                side_name(capture.side),
                capture.buttons.join(", "),
                ago(capture.held_for),
                view
            )
        }
    };
    let holds = if input.holds.is_empty() {
        "none".to_string()
    } else {
        input
            .holds
            .iter()
            .map(hold_name)
            .collect::<Vec<_>>()
            .join(", ")
    };
    let system = match &input.system_buttons {
        None => "not asked on this system".to_string(),
        Some(buttons) if buttons.is_empty() => "none".to_string(),
        Some(buttons) => buttons.join(", "),
    };
    let pointer_at = match input.cursor {
        Some((x, y)) => format!("({x:.0}, {y:.0})"),
        None => "outside the window".to_string(),
    };
    let mut rows = vec![
        line("A press would go to", side_name(input.side).to_string()),
        line("Capture", capture),
        line("Holds on the pointer", holds),
        line("Buttons down (system)", system),
        line("Pointer events", counted(&input.pointer_events)),
        line("Key events", counted(&input.key_events)),
        line("Pointer at", pointer_at),
        line(
            "The chrome draws the page area",
            if input.chrome_draws_page { "yes" } else { "no" }.to_string(),
        ),
        line(
            "Keyboard in view",
            match input.keyboard_view {
                Some(id) => id.0.to_string(),
                None => "the chrome".to_string(),
            },
        ),
    ];
    rows.extend(input.chrome.iter().map(fact_line));
    rows
}

/// A count of events and how long ago the last one was.
fn counted(events: &osmena_core::diagnostics::EventCount) -> String {
    match events.since_last {
        Some(since) => format!("{}, last {} ago", events.count, ago(since)),
        None => format!("{}, none yet", events.count),
    }
}

/// The pointer test's counts and what the system reports of the pointer.
fn pointer_test_lines(test: &PointerTest) -> Vec<Row> {
    let mut rows = vec![
        Row::Line {
            label: "Moves received".into(),
            value: test.moves.to_string(),
            tone: Tone::Plain,
        },
        Row::Line {
            label: "Presses received".into(),
            value: test.presses.to_string(),
            tone: Tone::Plain,
        },
        Row::Line {
            label: "Wheel steps received".into(),
            value: test.wheel.to_string(),
            tone: Tone::Plain,
        },
    ];
    rows.extend(test.system.iter().map(fact_line));
    rows
}

/// The incidents, newest first; one line saying there are none.
fn incident_rows(incidents: &[Incident]) -> Vec<Row> {
    if incidents.is_empty() {
        return vec![Row::Line {
            label: "None".into(),
            value: String::new(),
            tone: Tone::Plain,
        }];
    }
    incidents
        .iter()
        .rev()
        .map(|incident| Row::Incident {
            text: format!(
                "{} at {}: {}{}",
                incident.kind.slug(),
                ago(incident.uptime),
                incident.summary,
                if incident.healed { " (healed)" } else { "" }
            ),
            report: incident.report.clone(),
        })
        .collect()
}

/// The window's tabs with their state, the views over them, and the
/// profile's engine.
fn tab_lines(view: &DiagnosticsView, profile: &str, window: WindowId) -> Vec<Row> {
    let mut rows = Vec::new();
    if let Some(facts) = window_facts(view, profile, window) {
        for tab in &facts.tabs {
            rows.push(Row::Line {
                label: format!("Tab {}", tab.id.0),
                value: format!("{} ({})", tab.title, tab.address),
                tone: Tone::Plain,
            });
            rows.extend(tab.state.iter().map(fact_line));
        }
        for (id, facts) in &facts.views {
            rows.push(Row::Line {
                label: format!("View {}", id.0),
                value: String::new(),
                tone: Tone::Plain,
            });
            rows.extend(facts.iter().map(fact_line));
        }
    }
    if let Some(engine) = profile_engine(view, profile) {
        rows.push(Row::Line {
            label: "Engine".into(),
            value: String::new(),
            tone: Tone::Plain,
        });
        rows.extend(engine.iter().map(fact_line));
    }
    rows
}

/// One fact as a line; a fact with a concern is a warning with its reason.
fn fact_line(fact: &Fact) -> Row {
    Row::Line {
        label: fact.label.clone(),
        value: match &fact.concern {
            Some(why) => format!("{} ({why})", fact.value),
            None => fact.value.clone(),
        },
        tone: if fact.concern.is_some() {
            Tone::Warning
        } else {
            Tone::Plain
        },
    }
}

/// A duration as the panel says it: milliseconds, seconds, or minutes.
fn ago(d: Duration) -> String {
    if d < Duration::from_secs(1) {
        format!("{} ms", d.as_millis())
    } else if d < Duration::from_secs(60) {
        format!("{:.1} s", d.as_secs_f32())
    } else {
        format!("{} min {} s", d.as_secs() / 60, d.as_secs() % 60)
    }
}

/// A view with something in every section, for the tests and the sheet:
/// profile "default", window 1 with tabs 1 and 2, a capture on the page
/// holding Left for 31 s with the system reporting no button down, one
/// finding of each severity, a stall (healed, no report) and an
/// input-wedge incident with a report.
#[cfg(test)]
pub(crate) fn sample_view() -> DiagnosticsView {
    use osmena_core::TabId;
    use osmena_core::diagnostics::{
        CaptureFacts, EventCount, IncidentKind, PointerHold, PointerSide, ProfileFacts, Snapshot,
        TabFacts,
    };

    fn fact(label: &str, value: &str) -> Fact {
        Fact {
            label: label.into(),
            value: value.into(),
            concern: None,
        }
    }
    let view_facts = vec![Fact {
        label: "drag session".into(),
        value: "open for 31 s".into(),
        concern: Some("no button is down".into()),
    }];
    DiagnosticsView {
        snapshot: Some(Snapshot {
            uptime: Duration::from_secs(95),
            process: vec![fact("pid", "64021")],
            system: Vec::new(),
            system_windows: Vec::new(),
            profiles: vec![ProfileFacts {
                name: "default".into(),
                engine: vec![fact("live views", "2")],
                windows: vec![WindowFacts {
                    id: WindowId(1),
                    focused: true,
                    fullscreen: false,
                    active: TabId(1),
                    input: InputFacts {
                        cursor: Some((412.0, 388.0)),
                        side: PointerSide::Page,
                        capture: Some(CaptureFacts {
                            side: PointerSide::Page,
                            view: Some(TabId(1)),
                            buttons: vec!["Left".into()],
                            held_for: Duration::from_secs(31),
                        }),
                        holds: vec![PointerHold::Diagnostics],
                        system_buttons: Some(Vec::new()),
                        pointer_events: EventCount {
                            count: 1204,
                            since_last: Some(Duration::from_millis(40)),
                        },
                        key_events: EventCount {
                            count: 88,
                            since_last: Some(Duration::from_millis(900)),
                        },
                        chrome_draws_page: false,
                        keyboard_view: Some(TabId(1)),
                        chrome: vec![fact("egui focus", "none")],
                    },
                    tabs: vec![
                        TabFacts {
                            id: TabId(1),
                            title: "Page 1".into(),
                            address: "https://site1.example/".into(),
                            state: vec![fact("loading", "no")],
                        },
                        TabFacts {
                            id: TabId(2),
                            title: "Page 2".into(),
                            address: "https://site2.example/".into(),
                            state: Vec::new(),
                        },
                    ],
                    views: vec![(TabId(1), view_facts)],
                }],
            }],
        }),
        findings: vec![
            Finding {
                severity: Severity::Error,
                title: "The capture holds a button the system reports up".into(),
                detail: "a press that never got its release".into(),
                owner: "crates/osmena-chrome/src/routing.rs",
            },
            Finding {
                severity: Severity::Warning,
                title: "A hold has nothing to justify it".into(),
                detail: "the pointer is kept from the page with no panel open".into(),
                owner: "crates/osmena-chrome/src/chrome.rs",
            },
            Finding {
                severity: Severity::Note,
                title: "No pointer event for 4 s".into(),
                detail: "the pointer may be outside the window".into(),
                owner: "crates/osmena-shell/src/window.rs",
            },
        ],
        incidents: vec![
            Incident {
                kind: IncidentKind::Stall,
                at_unix: 1_796_225_500,
                uptime: Duration::from_secs(31),
                summary: "stall 2.4 s in pump/engine.spin".into(),
                healed: true,
                report: None,
            },
            Incident {
                kind: IncidentKind::InputWedge,
                at_unix: 1_796_225_540,
                uptime: Duration::from_secs(71),
                summary: "Left held by the page with no button down".into(),
                healed: true,
                report: Some(PathBuf::from("/d/20261202-153207-input-wedge.md")),
            },
        ],
        pointer_test: PointerTest {
            moves: 37,
            presses: 2,
            wheel: 0,
            system: vec![fact("pointer in window (system)", "(455, 402)")],
        },
        last_saved: None,
        cannot_save: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use osmena_core::diagnostics::{PointerHold, PointerSide};
    use osmena_core::{Command, WindowId};
    use std::path::PathBuf;

    fn sample_rows() -> Vec<Row> {
        rows(
            Some(&sample_view()),
            "default",
            WindowId(1),
            &DiagnosticsPanel::new().open,
        )
    }

    #[test]
    fn the_rows_are_the_actions_then_each_section_under_its_heading() {
        let shown = sample_rows();
        for (index, action) in Action::ALL.into_iter().enumerate() {
            assert_eq!(shown[index], Row::Action(action));
        }
        let headings: Vec<Section> = shown
            .iter()
            .filter_map(|row| match row {
                Row::Heading { section, .. } => Some(*section),
                _ => None,
            })
            .collect();
        assert_eq!(
            headings,
            vec![
                Section::Findings,
                Section::Input,
                Section::PointerTest,
                Section::Incidents,
                Section::Tabs
            ]
        );
        let findings = shown
            .iter()
            .find(|row| {
                matches!(
                    row,
                    Row::Heading {
                        section: Section::Findings,
                        ..
                    }
                )
            })
            .expect("the Findings heading");
        assert_eq!(
            *findings,
            Row::Heading {
                section: Section::Findings,
                open: true,
                count: 3
            }
        );
        // Tab 1 and its one state fact, Tab 2, View 1 and its fact, and
        // Engine with its fact: seven lines, none shown while folded.
        let tabs = shown.len() - 1;
        assert_eq!(
            shown[tabs],
            Row::Heading {
                section: Section::Tabs,
                open: false,
                count: 7,
            }
        );
    }

    #[test]
    fn a_folded_section_keeps_its_heading_and_loses_its_lines() {
        let view = sample_view();
        let open = rows(
            Some(&view),
            "default",
            WindowId(1),
            &DiagnosticsPanel::new().open,
        );
        let folded = rows(Some(&view), "default", WindowId(1), &[]);
        assert_eq!(folded.len(), 9);
        let headings_open: Vec<Row> = open
            .iter()
            .filter(|row| matches!(row, Row::Heading { .. }))
            .cloned()
            .collect();
        let headings_folded: Vec<Row> = folded
            .iter()
            .filter(|row| matches!(row, Row::Heading { .. }))
            .cloned()
            .collect();
        assert_eq!(headings_folded.len(), 5);
        for (folded_row, open_row) in headings_folded.iter().zip(&headings_open) {
            let (Row::Heading { count: a, .. }, Row::Heading { count: b, .. }) =
                (folded_row, open_row)
            else {
                panic!("both are headings");
            };
            assert_eq!(a, b);
            assert!(matches!(folded_row, Row::Heading { open: false, .. }));
        }
    }

    #[test]
    fn findings_carry_their_owner_and_their_severitys_tone() {
        let shown = sample_rows();
        let Row::Line { value, tone, .. } = &shown[5] else {
            panic!("the first finding is a line");
        };
        assert_eq!(*tone, Tone::Error);
        assert!(value.ends_with("(crates/osmena-chrome/src/routing.rs)"));
        let Row::Line { tone, .. } = &shown[7] else {
            panic!("the third finding is a line");
        };
        assert_eq!(*tone, Tone::Plain);
    }

    #[test]
    fn the_input_section_says_where_a_press_would_go_and_what_holds_the_pointer() {
        let shown = sample_rows();
        let line = |label: &str| -> String {
            shown
                .iter()
                .find_map(|row| match row {
                    Row::Line {
                        label: l, value, ..
                    } if l == label => Some(value.clone()),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("a line named {label}"))
        };
        assert_eq!(line("A press would go to"), side_name(PointerSide::Page));
        assert_eq!(
            line("Capture"),
            format!(
                "{} holds Left for 31.0 s, view 1",
                side_name(PointerSide::Page)
            )
        );
        assert_eq!(
            line("Holds on the pointer"),
            hold_name(&PointerHold::Diagnostics)
        );
        assert_eq!(line("Buttons down (system)"), "none");
    }

    #[test]
    fn a_fact_with_a_concern_is_a_warning_with_its_reason() {
        let fact = Fact {
            label: "drag session".into(),
            value: "open for 31 s".into(),
            concern: Some("no button is down".into()),
        };
        assert_eq!(
            fact_line(&fact),
            Row::Line {
                label: "drag session".into(),
                value: "open for 31 s (no button is down)".into(),
                tone: Tone::Warning,
            }
        );
    }

    #[test]
    fn incidents_are_newest_first_and_carry_their_reports() {
        let shown = sample_rows();
        let incidents: Vec<&Row> = shown
            .iter()
            .filter(|row| matches!(row, Row::Incident { .. }))
            .collect();
        let Row::Incident { text, report } = incidents[0] else {
            panic!("an incident");
        };
        assert!(report.is_some());
        assert!(text.starts_with("input-wedge at 1 min 11 s:"));
        assert!(text.ends_with("(healed)"));
        let Row::Incident { report, .. } = incidents[1] else {
            panic!("an incident");
        };
        assert!(report.is_none());
    }

    #[test]
    fn the_facts_are_this_profiles_window_not_another_profiles_of_the_same_id() {
        let mut view = sample_view();
        let snapshot = view.snapshot.as_mut().expect("a snapshot");
        let mut work = snapshot.profiles[0].clone();
        work.name = "work".into();
        work.windows[0].input.side = PointerSide::Chrome;
        snapshot.profiles.insert(0, work);
        let press_side = |profile: &str| -> String {
            rows(
                Some(&view),
                profile,
                WindowId(1),
                &DiagnosticsPanel::new().open,
            )
            .iter()
            .find_map(|row| match row {
                Row::Line { label, value, .. } if label == "A press would go to" => {
                    Some(value.clone())
                }
                _ => None,
            })
            .unwrap_or_default()
        };
        assert_eq!(press_side("default"), side_name(PointerSide::Page));
        assert_eq!(press_side("work"), side_name(PointerSide::Chrome));
        assert!(
            rows(Some(&view), "gone", WindowId(1), &DiagnosticsPanel::new().open)
                .iter()
                .any(|row| matches!(row, Row::Line { label, .. } if label == "No facts for this window yet"))
        );
    }

    #[test]
    fn the_panel_says_when_reports_cannot_be_saved() {
        let mut view = sample_view();
        view.cannot_save = Some("the folder could not be made".into());
        let shown = rows(Some(&view), "default", WindowId(1), &[]);
        assert_eq!(
            shown[4],
            Row::Notice {
                text: "Reports cannot be saved: the folder could not be made".into(),
                tone: Tone::Error,
            }
        );
        let mut view = sample_view();
        view.last_saved = Some(PathBuf::from("/d/x.md"));
        let shown = rows(Some(&view), "default", WindowId(1), &[]);
        let Row::Notice { text, tone } = &shown[4] else {
            panic!("a notice");
        };
        assert!(text.starts_with("Saved /d/x.md"));
        assert_eq!(*tone, Tone::Plain);
        let plain = sample_view();
        let shown = rows(Some(&plain), "default", WindowId(1), &[]);
        assert!(matches!(
            shown[4],
            Row::Heading {
                section: Section::Findings,
                ..
            }
        ));
    }

    #[test]
    fn with_no_view_the_actions_are_still_there() {
        let shown = rows(None, "default", WindowId(1), &[]);
        assert_eq!(shown.len(), 5);
        assert_eq!(
            shown[4],
            Row::Line {
                label: "Gathering facts".into(),
                value: String::new(),
                tone: Tone::Plain,
            }
        );
    }

    #[test]
    fn the_arrow_keys_reach_every_row_and_stop_at_the_ends() {
        let shown = sample_rows();
        let last = shown.len() - 1;
        assert!(shown.len() > PAGE);
        let mut panel = DiagnosticsPanel::new();
        let mut visited = Vec::new();
        for _ in 0..shown.len() + 3 {
            press(&mut panel, &shown, PanelKey::Down, WindowId(1));
            visited.push(panel.focus);
        }
        visited.dedup();
        assert_eq!(visited, (1..shown.len()).collect::<Vec<usize>>());
        assert_eq!(panel.focus, last);

        let mut panel = DiagnosticsPanel::new();
        press(&mut panel, &shown, PanelKey::Up, WindowId(1));
        assert_eq!(panel.focus, 0);
        press(&mut panel, &shown, PanelKey::End, WindowId(1));
        assert_eq!(panel.focus, last);
        press(&mut panel, &shown, PanelKey::Home, WindowId(1));
        assert_eq!(panel.focus, 0);
        press(&mut panel, &shown, PanelKey::PageDown, WindowId(1));
        assert_eq!(panel.focus, PAGE.min(last));
        press(&mut panel, &shown, PanelKey::End, WindowId(1));
        press(&mut panel, &shown, PanelKey::PageUp, WindowId(1));
        assert_eq!(panel.focus, last - PAGE);
    }

    #[test]
    fn enter_runs_an_action_folds_a_heading_and_reveals_an_incidents_report() {
        let shown = sample_rows();
        let mut panel = DiagnosticsPanel::new();
        let outcome = press(&mut panel, &shown, PanelKey::Enter, WindowId(1));
        assert_eq!(
            outcome,
            Outcome {
                command: Some(Command::SaveDiagnosticReport(WindowId(1))),
                close: false,
            }
        );

        let findings = shown
            .iter()
            .position(|row| {
                matches!(
                    row,
                    Row::Heading {
                        section: Section::Findings,
                        ..
                    }
                )
            })
            .expect("the Findings heading");
        panel.focus = findings;
        let outcome = press(&mut panel, &shown, PanelKey::Enter, WindowId(1));
        assert_eq!(outcome, Outcome::default());
        assert!(!panel.open.contains(&Section::Findings));
        press(&mut panel, &shown, PanelKey::Enter, WindowId(1));
        assert!(panel.open.contains(&Section::Findings));

        let incident = shown
            .iter()
            .position(|row| {
                matches!(
                    row,
                    Row::Incident {
                        report: Some(_),
                        ..
                    }
                )
            })
            .expect("an incident with a report");
        panel.focus = incident;
        let outcome = press(&mut panel, &shown, PanelKey::Enter, WindowId(1));
        assert_eq!(
            outcome.command,
            Some(Command::RevealDiagnostics(Some(PathBuf::from(
                "/d/20261202-153207-input-wedge.md"
            ))))
        );

        let line = shown
            .iter()
            .position(|row| matches!(row, Row::Line { .. }))
            .expect("a line");
        panel.focus = line;
        assert_eq!(
            press(&mut panel, &shown, PanelKey::Enter, WindowId(1)),
            Outcome::default()
        );
    }

    #[test]
    fn the_letters_run_the_actions_from_any_row() {
        let shown = sample_rows();
        let mut panel = DiagnosticsPanel::new();
        panel.focus = shown.len() - 1;
        let cases = [
            ('S', Command::SaveDiagnosticReport(WindowId(1)), 0),
            ('C', Command::CopyDiagnosticReport(WindowId(1)), 1),
            ('O', Command::RevealDiagnostics(None), 2),
            ('R', Command::ResetInput(WindowId(1)), 3),
        ];
        for (letter, command, focus) in cases {
            let outcome = press(&mut panel, &shown, PanelKey::Letter(letter), WindowId(1));
            assert_eq!(outcome.command, Some(command));
            assert_eq!(panel.focus, focus);
        }
    }

    #[test]
    fn escape_closes_and_runs_nothing() {
        let shown = sample_rows();
        let mut panel = DiagnosticsPanel::new();
        assert_eq!(
            press(&mut panel, &shown, PanelKey::Escape, WindowId(1)),
            Outcome {
                command: None,
                close: true,
            }
        );
    }

    #[test]
    fn a_chord_is_not_the_panels_key() {
        assert_eq!(PanelKey::of(egui::Key::S, egui::Modifiers::COMMAND), None);
        assert_eq!(PanelKey::of(egui::Key::S, egui::Modifiers::CTRL), None);
        assert_eq!(PanelKey::of(egui::Key::S, egui::Modifiers::ALT), None);
        assert_eq!(
            PanelKey::of(egui::Key::S, egui::Modifiers::NONE),
            Some(PanelKey::Letter('S'))
        );
        assert_eq!(PanelKey::of(egui::Key::D, egui::Modifiers::NONE), None);
    }

    #[test]
    fn the_focus_is_held_inside_fewer_rows() {
        let shown = rows(Some(&sample_view()), "default", WindowId(1), &[]);
        assert_eq!(shown.len(), 9);
        let mut panel = DiagnosticsPanel::new();
        panel.focus = 40;
        press(&mut panel, &shown, PanelKey::Up, WindowId(1));
        assert_eq!(panel.focus, 8);
    }

    #[test]
    fn tab_lines_come_from_the_window_and_name_each_view() {
        let view = sample_view();
        let shown = rows(Some(&view), "default", WindowId(1), &[Section::Tabs]);
        let tab_one = shown
            .iter()
            .position(|row| matches!(row, Row::Line { label, .. } if label == "Tab 1"));
        assert!(tab_one.is_some());
        let view_line = shown
            .iter()
            .any(|row| matches!(row, Row::Line { label, .. } if label == "View 1"));
        assert!(view_line);
    }
}
