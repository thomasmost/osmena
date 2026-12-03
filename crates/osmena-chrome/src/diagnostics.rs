//! The Diagnostics panel: an overlay over the window, like the Launch
//! Panel, that is read and worked by keys alone. The shell hands it a
//! `DiagnosticsView`; it answers with `Command`s. The rows and the keys
//! are pure functions, tested here; `chrome/diagnostics_tests.rs` drives
//! the drawn panel.

use std::path::PathBuf;
use std::time::Duration;

use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{
    Align2, Color32, FontFamily, FontId, Id, Margin, Painter, Pos2, Rect, Response, Sense, Stroke,
    Ui, Vec2,
};
use osmena_core::diagnostics::{
    DiagnosticsView, Fact, Finding, Incident, InputFacts, PointerTest, Severity, WindowFacts,
    hold_name, side_name, title_length_text,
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
/// The fewest lines the detail block under the list is given while the window
/// has the room for them: see [`detail_lines`].
const MIN_DETAIL_LINES: usize = 5;
/// The fewest rows the list keeps, for as long as the window has the room.
const MIN_LIST_ROWS: usize = 3;
/// The owner the core's engine rule gives its findings (`OWNER_ENGINE` in
/// osmena-core's diagnostics): the longest owner the core builds, so the
/// detail block is sized to hold it whole.
pub(crate) const ENGINE_OWNER: &str = "the engine crate's Engine::diagnose and TabHost::diagnose (the traits: crates/osmena-engine/src/lib.rs)";
/// The title of the reference finding: the longest title the core's rules
/// build that quotes no window's title. It is the capture rule's title for a
/// capture held on a tab the window does not show (`view_finding` in
/// osmena-core's diagnostics), with the window and its profile named as the
/// rule names them. The panel is sized for this finding shown with
/// [`ENGINE_OWNER`], the longest owner, so the sizing takes the worst of both.
/// A test ties both texts to the core's own output.
pub(crate) const REFERENCE_TITLE: &str = "Window 1 of profile \"default\": the pointer capture belongs to tab 12, which is not what the window shows";
/// The detail of the reference finding, as that rule builds it: two buttons
/// held for a minute and twelve seconds, on tab 12, with the window on tab 1.
pub(crate) const REFERENCE_DETAIL: &str = "Held for 1 min 12 s with Left, Right. The window shows tab 1. This is ordinary while the button is truly down across a tab switch, and a wedge otherwise.";
/// The text size of the rows and of the detail block.
const ROW_TEXT: f32 = 13.0;
/// The text size of the hint row, the owner line and the words of an
/// action's Enter.
const HINT_TEXT: f32 = 12.0;
/// The height of the hairline between the list and the detail block.
const HAIRLINE_HEIGHT: f32 = 1.0;
/// The hint under the rows: what each key does, and what Enter does on
/// each kind of row (an action runs, a heading folds, an incident with a
/// report shows it, a line does nothing).
pub(crate) const HINT: &str =
    "Up and Down move. Enter runs, folds or shows. S save, C copy, O folder, R reset. Esc closes.";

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
            egui::Event::Text(_)
            | egui::Event::Paste(_)
            | egui::Event::Copy
            | egui::Event::Cut
            | egui::Event::Ime(_) => false,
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
    let backdrop_id = area_id.with("backdrop");
    let backdrop = egui::LayerId::new(egui::Order::Foreground, backdrop_id);
    let entrance = area_id.with("entrance");
    if panel.fresh {
        ctx.animate_value_with_time(entrance, 0.0, 0.0);
        panel.fresh = false;
    }
    // Over whatever is open under it, on every frame: a question or the
    // Launch Panel opened after the panel is under it too. The backdrop goes
    // up first, so it is above all of that and the panel above the backdrop.
    ctx.move_to_top(backdrop);
    ctx.move_to_top(layer);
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
    let detail = shown.get(panel.focus).and_then(detail_of);
    // A row with no detail says what Enter does on it, in the same block.
    let cannot = context
        .diagnostics
        .and_then(|view| view.cannot_save.as_deref());
    let band = match detail {
        Some(_) => None,
        None => shown
            .get(panel.focus)
            .and_then(|row| enter_does(row, cannot)),
    };

    // The backdrop dims the window and takes its presses: a press beside the
    // panel reaches nothing under it, and closes nothing (the pointer test
    // counts it from the window's events).
    egui::Area::new(backdrop_id)
        .order(egui::Order::Foreground)
        .fixed_pos(content.min)
        .show(&ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(content.size(), Sense::click_and_drag());
            ui.painter().rect_filled(rect, 0.0, palette.scrim(t));
        });
    let width = panel_width(content.width());
    let top = content.top() + content.height() * 0.06;
    let top_left = Pos2::new(
        content.center().x - width / 2.0,
        top + ENTRANCE_RISE * (1.0 - t),
    );
    let max_height = (content.bottom() - top - 24.0).max(120.0);
    let inner = width - 2.0 * PANEL_PADDING;
    // The block's lines and the list's box follow the window and the measured
    // text, never the focus, so the list does not move as the focus does.
    // Whole points, as the rest of the panel's heights.
    let measures = measure(&ctx, &palette, inner);
    let separators = 2.0 * SECTION_GAP + HAIRLINE_HEIGHT + HINT_GAP;
    // One row of the hint is the row height it always was; each further row
    // adds a line of the hint's text.
    let hint_height =
        (ROW_HEIGHT + (measures.hint_rows.max(1) - 1) as f32 * measures.hint_line).ceil();
    let block_space =
        (max_height - 2.0 * PANEL_PADDING - ROW_HEIGHT - separators - hint_height).floor();
    let lines = detail_lines(
        block_space,
        ROW_HEIGHT,
        measures.line_height,
        measures.owner_rows,
        measures.head_rows,
    );
    let fit = BlockFit {
        lines,
        height: (lines as f32 * measures.line_height).ceil(),
    };
    let box_height = (block_space - fit.height).floor();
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
                    // The parts are placed by their own heights alone, so the
                    // top and bottom margins are the padding, equal.
                    ui.spacing_mut().item_spacing.y = 0.0;
                    title_row(ui, &palette, inner);
                    // An explicit height, as the Launch Panel's box has:
                    // an area sizes its ui by its own last frame.
                    // Whole points: a fractional list lets the scroll stop a
                    // row short of its edge.
                    // Always the box's height: a list that shrinks to its
                    // first frame's content (none yet) would show a few rows.
                    // The list clips its rows at its own edge. egui's default
                    // margin would show the row past it under the detail block,
                    // and scroll the focus to that margin rather than the edge.
                    ui.visuals_mut().clip_rect_margin = 0.0;
                    // The fade egui paints at the list's edges where rows lie
                    // beyond them: the focus is revealed clear of it.
                    let fade = ui.spacing().scroll.fade.size;
                    let shown_count = shown.len();
                    let scrolled = egui::ScrollArea::vertical()
                        .max_height(box_height)
                        .min_scrolled_height(box_height)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for (index, row) in shown.iter().enumerate() {
                                let focused = index == panel.focus;
                                let response = draw_row(
                                    ui,
                                    &palette,
                                    inner,
                                    row,
                                    focused,
                                    row_id(window.id, index),
                                );
                                if focused && panel.reveal {
                                    let reveal =
                                        reveal_rect(response.rect, index, shown_count, fade);
                                    ui.scroll_to_rect(reveal, None);
                                }
                                if response.clicked() {
                                    clicked = Some(index);
                                }
                            }
                        });
                    // The list's visible rect, by id, for the scenes that hold
                    // the focus in view.
                    ui.interact(scrolled.inner_rect, list_id(window.id), Sense::hover());
                    ui.add_space(SECTION_GAP);
                    hairline(ui, &palette, inner, hairline_id(window.id));
                    ui.add_space(SECTION_GAP);
                    detail_block(
                        ui,
                        &palette,
                        inner,
                        fit,
                        detail_id(window.id),
                        detail.as_ref(),
                        band.as_deref(),
                    );
                    ui.add_space(HINT_GAP);
                    hint_row(ui, &palette, inner, hint_height, hint_id(window.id));
                });
        });
    // The keyboard is the panel's on every frame. A field of the chrome that
    // had it keeps its caret and selection otherwise, and one that asked for
    // it this frame would keep it into the next. This runs after everything
    // under the panel is drawn, so no field keeps the focus.
    ctx.memory_mut(|memory| {
        if let Some(id) = memory.focused() {
            memory.surrender_focus(id);
        }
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

/// The most rows the key hint wraps to; past them it is cut with an ellipsis.
const HINT_MAX_ROWS: usize = 3;

/// The layout of the key hint at `width`: wrapped at spaces, so no word is
/// split, to at most [`HINT_MAX_ROWS`] rows.
fn hint_job(palette: &Palette, width: f32) -> LayoutJob {
    let mut job = LayoutJob::simple(
        HINT.to_string(),
        FontId::proportional(HINT_TEXT),
        palette.hint,
        width,
    );
    job.wrap.break_anywhere = false;
    job.wrap.max_rows = HINT_MAX_ROWS;
    job.wrap.overflow_character = Some('\u{2026}');
    job
}

/// The key hint under the detail block, `height` high: its text is centred
/// across the height, which for one row is where a single line sits.
fn hint_row(ui: &mut Ui, palette: &Palette, inner: f32, height: f32, id: Id) {
    let (rect, _) = allocate_as(ui, Vec2::new(inner, height), id, Sense::hover());
    let galley = ui.painter().layout_job(hint_job(palette, inner));
    let top = rect.center().y - galley.size().y / 2.0;
    ui.painter()
        .with_clip_rect(rect)
        .galley(Pos2::new(rect.left(), top), galley, palette.hint);
}

/// Allocates `size` in the flow of `ui` and gives the space a response under
/// `id`, so a scene can read where it was drawn.
fn allocate_as(ui: &mut Ui, size: Vec2, id: Id, sense: Sense) -> (Rect, Response) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let response = ui.interact(rect, id, sense);
    (rect, response)
}

/// The hairline between the list and the detail block: one point high, across
/// the panel's inner width.
fn hairline(ui: &mut Ui, palette: &Palette, inner: f32, id: Id) {
    let (rect, _) = allocate_as(ui, Vec2::new(inner, HAIRLINE_HEIGHT), id, Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.center().y,
        Stroke::new(1.0_f32, palette.hairline),
    );
}

/// The rect to scroll the focused row into view by: the row, with the fade's
/// size above it and below it where rows lie beyond it, so the fade never
/// veils the focus. The first and the last row have nothing beyond them on
/// one side, and the fade is not painted there.
fn reveal_rect(row: Rect, index: usize, count: usize, fade: f32) -> Rect {
    let above = if index > 0 { fade } else { 0.0 };
    let below = if index + 1 < count { fade } else { 0.0 };
    Rect::from_min_max(
        Pos2::new(row.left(), row.top() - above),
        Pos2::new(row.right(), row.bottom() + below),
    )
}

/// The whole text of a row, for the detail block under the list: a line's
/// label and value, an incident's or a notice's text. An action and a
/// heading have none.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Detail {
    /// The label, or the text of an incident or a notice.
    pub(crate) head: String,
    /// The value of a line, or a finding's detail; empty for the rows with no
    /// second part.
    pub(crate) body: String,
    /// How the body is coloured.
    pub(crate) tone: Tone,
    /// A finding's owner, shown on a line of its own under the rest.
    pub(crate) owner: Option<String>,
}

/// The detail of `row`, or `None` for a row that has none to show.
pub(crate) fn detail_of(row: &Row) -> Option<Detail> {
    match row {
        Row::Action(_) | Row::Heading { .. } => None,
        Row::Notice { text, tone } => Some(Detail {
            head: text.clone(),
            body: String::new(),
            tone: *tone,
            owner: None,
        }),
        Row::Finding {
            title,
            detail,
            owner,
            tone,
        } => Some(Detail {
            head: title.clone(),
            body: detail.clone(),
            tone: *tone,
            owner: Some(owner.to_string()),
        }),
        Row::Line { label, value, tone } => Some(Detail {
            head: label.clone(),
            body: value.clone(),
            tone: *tone,
            owner: None,
        }),
        Row::Incident { text, .. } => Some(Detail {
            head: text.clone(),
            body: String::new(),
            tone: Tone::Plain,
            owner: None,
        }),
    }
}

/// The layout of a detail's head and body: the head in the medium family, the
/// body on the next line in the tone's colour, wrapped to `width` and cut
/// after `max_rows` lines with an ellipsis.
fn detail_job(detail: &Detail, palette: &Palette, width: f32, max_rows: usize) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.append(
        &detail.head,
        0.0,
        TextFormat::simple(
            FontId::new(ROW_TEXT, FontFamily::Name(theme::MEDIUM.into())),
            palette.ink,
        ),
    );
    if !detail.body.is_empty() {
        job.append(
            "\n",
            0.0,
            TextFormat::simple(FontId::proportional(ROW_TEXT), palette.ink),
        );
        job.append(
            &detail.body,
            0.0,
            TextFormat::simple(
                FontId::proportional(ROW_TEXT),
                tone_colour(palette, detail.tone),
            ),
        );
    }
    job.wrap = TextWrapping {
        max_width: width,
        max_rows,
        break_anywhere: false,
        overflow_character: Some('\u{2026}'),
    };
    job
}

/// The layout of a finding's owner: its own line in the hint colour, wrapped
/// to `width` at spaces, so that no path is split inside a word, and cut after
/// `max_rows` lines with an ellipsis, so that no row is cut inside. A word
/// longer than the width breaks inside itself, which no owner the core builds
/// does at the panel's width.
pub(crate) fn owner_job(owner: &str, palette: &Palette, width: f32, max_rows: usize) -> LayoutJob {
    let mut job = LayoutJob::simple(
        owner.to_string(),
        FontId::proportional(HINT_TEXT),
        palette.hint,
        width,
    );
    job.wrap.break_anywhere = false;
    job.wrap.overflow_character = Some('\u{2026}');
    job.wrap.max_rows = max_rows;
    job
}

/// The lines the detail block under the list is given, for `available` points
/// that the list and the block share. The block wants the reference finding's
/// head and the owner whole, and at least [`MIN_DETAIL_LINES`]; the list keeps
/// [`MIN_LIST_ROWS`] rows while the window has the room for them. The block
/// never gets fewer than the owner's rows and one line of head, or two lines.
/// The rows are measured by the caller at the panel's width, and the focus
/// does not enter, so the list does not move as the focus does.
pub(crate) fn detail_lines(
    available: f32,
    row_height: f32,
    line_height: f32,
    owner_rows: usize,
    head_rows: usize,
) -> usize {
    let wanted = (head_rows + owner_rows).max(MIN_DETAIL_LINES);
    let room = ((available - MIN_LIST_ROWS as f32 * row_height) / line_height)
        .floor()
        .max(0.0) as usize;
    wanted.min(room).max(owner_rows + 1).max(2)
}

/// The detail block's size in one frame: its lines, and its height in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct BlockFit {
    /// The lines the block is given, from [`detail_lines`].
    pub(crate) lines: usize,
    /// The block's height: its lines, in whole points.
    pub(crate) height: f32,
}

/// What the panel's text takes at `inner` points wide, measured with the
/// fonts, which only [`measure`] reads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Measures {
    /// The rows the engine's owner takes, the longest owner the core builds.
    pub(crate) owner_rows: usize,
    /// The rows the reference finding's title and detail take.
    pub(crate) head_rows: usize,
    /// The rows the key hint takes, at most [`HINT_MAX_ROWS`].
    pub(crate) hint_rows: usize,
    /// The height of one line of the detail block's text, in points.
    pub(crate) line_height: f32,
    /// The height of one line of the key hint, in points.
    pub(crate) hint_line: f32,
}

/// Measures the panel's text at `inner` points wide. Each measurement is a
/// call of `fonts_mut` whose closure touches the fonts and plain values alone.
pub(crate) fn measure(ctx: &egui::Context, palette: &Palette, inner: f32) -> Measures {
    let owner_rows = ctx.fonts_mut(|f| {
        f.layout_job(owner_job(ENGINE_OWNER, palette, inner, usize::MAX))
            .rows
            .len()
    });
    let head = reference_detail();
    let head_rows = ctx.fonts_mut(|f| {
        f.layout_job(detail_job(&head, palette, inner, usize::MAX))
            .rows
            .len()
    });
    let hint_rows = ctx.fonts_mut(|f| f.layout_job(hint_job(palette, inner)).rows.len());
    let line_height = ctx.fonts_mut(|f| f.row_height(&FontId::proportional(ROW_TEXT)));
    let hint_line = ctx.fonts_mut(|f| f.row_height(&FontId::proportional(HINT_TEXT)));
    Measures {
        owner_rows,
        head_rows,
        hint_rows,
        line_height,
        hint_line,
    }
}

/// The reference finding as a detail: the text the panel is sized for.
fn reference_detail() -> Detail {
    Detail {
        head: REFERENCE_TITLE.into(),
        body: REFERENCE_DETAIL.into(),
        tone: Tone::Warning,
        owner: None,
    }
}

/// The width of the panel in a window `content` points wide.
pub(crate) fn panel_width(content: f32) -> f32 {
    (content - 48.0).clamp(280.0, PANEL_WIDTH)
}

/// The detail block under the list, `fit.height` high whether or not `detail`
/// has anything in it. With no detail, `band` (what Enter does on the row)
/// is said in its first line, in the hint colour, so the block never reads
/// as a hole.
fn detail_block(
    ui: &mut Ui,
    palette: &Palette,
    inner: f32,
    fit: BlockFit,
    id: Id,
    detail: Option<&Detail>,
    band: Option<&str>,
) {
    let (rect, _) = allocate_as(ui, Vec2::new(inner, fit.height), id, Sense::hover());
    let painter = ui.painter().with_clip_rect(rect);
    if let Some(detail) = detail {
        // The owner is laid out first, in all of the block's lines but one, so
        // that the head always has a line. The head and body get what lines
        // the owner leaves: the ellipsis falls on the head, never on the owner.
        let owner = detail.owner.as_deref().map(|owner| {
            ui.painter().layout_job(owner_job(
                owner,
                palette,
                inner,
                fit.lines.saturating_sub(1).max(1),
            ))
        });
        let owner_rows = owner.as_ref().map_or(0, |galley| galley.rows.len());
        let head = ui.painter().layout_job(detail_job(
            detail,
            palette,
            inner,
            fit.lines.saturating_sub(owner_rows).max(1),
        ));
        let head_height = head.size().y;
        painter.galley(rect.min, head, palette.ink);
        if let Some(owner) = owner {
            painter.galley(rect.min + Vec2::new(0.0, head_height), owner, palette.hint);
        }
    } else if let Some(band) = band {
        cut_text(
            &painter,
            rect.min,
            Align2::LEFT_TOP,
            band,
            FontId::proportional(HINT_TEXT),
            palette.hint,
            inner,
        );
    }
}

/// The colour a tone draws its text in, from the palette.
fn tone_colour(palette: &Palette, tone: Tone) -> Color32 {
    match tone {
        Tone::Plain => palette.ink,
        Tone::Warning => palette.warning,
        Tone::Error => palette.error,
    }
}

/// The fill a row of the list is drawn on: the selection when the row is
/// focused, the hover fill when only the pointer is on it, the surface
/// otherwise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RowFill {
    /// The panel's surface: an unfocused row the pointer is not on.
    Surface,
    /// The hover fill: an unfocused row under the pointer.
    Hover,
    /// The selection: the focused row.
    Selection,
}

impl RowFill {
    /// The fill of a row that is focused, or hovered, or neither.
    pub(crate) fn of(focused: bool, hovered: bool) -> RowFill {
        if focused {
            RowFill::Selection
        } else if hovered {
            RowFill::Hover
        } else {
            RowFill::Surface
        }
    }

    /// The colour the fill is painted in.
    pub(crate) fn colour(self, palette: &Palette) -> Color32 {
        match self {
            RowFill::Surface => palette.surface,
            RowFill::Hover => palette.hover,
            RowFill::Selection => palette.selection,
        }
    }
}

/// The colours a row's text is drawn in, on the fill the row is drawn on.
/// `draw_row` takes every colour of its text from here.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RowInks {
    /// The ink: a label, an action's words, a heading's words.
    pub(crate) ink: Color32,
    /// The secondary ink: a line's label and a heading's hint.
    pub(crate) secondary: Color32,
    /// The accent: an action's key letter and an incident's hint.
    pub(crate) accent: Color32,
    /// The colour of an error tone's text.
    pub(crate) error: Color32,
    /// The colour of a warning tone's text.
    pub(crate) warning: Color32,
}

impl RowInks {
    /// The colours for a row drawn on `fill`.
    pub(crate) fn on(palette: &Palette, fill: RowFill) -> RowInks {
        RowInks {
            ink: palette.ink,
            secondary: palette.secondary_ink(fill != RowFill::Surface),
            accent: palette.accent,
            error: palette.error,
            warning: palette.warning,
        }
    }

    /// The colour of text in `tone`.
    pub(crate) fn tone(&self, tone: Tone) -> Color32 {
        match tone {
            Tone::Plain => self.ink,
            Tone::Warning => self.warning,
            Tone::Error => self.error,
        }
    }

    /// Every colour, named, for the contrast test.
    #[cfg(test)]
    pub(crate) fn parts(&self) -> [(&'static str, Color32); 5] {
        [
            ("ink", self.ink),
            ("secondary ink", self.secondary),
            ("accent", self.accent),
            ("error", self.error),
            ("warning", self.warning),
        ]
    }
}

/// `text` on one line at `anchor`, aligned by `align`, cut at `width` with
/// an ellipsis when it does not fit, so the cut is shown and never silent.
fn cut_text(
    painter: &Painter,
    anchor: Pos2,
    align: Align2,
    text: &str,
    font: FontId,
    colour: Color32,
    width: f32,
) {
    let mut job = LayoutJob::simple_singleline(text.to_string(), font, colour);
    job.wrap = TextWrapping {
        max_width: width,
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('\u{2026}'),
    };
    let galley = painter.layout_job(job);
    let top_left = align.anchor_size(anchor, galley.size()).min;
    painter.galley(top_left, galley, colour);
}

/// The id of the list's row `index`, as the rows are drawn: the scenes read
/// where a row was drawn through it.
pub(crate) fn row_id(window: WindowId, index: usize) -> Id {
    Id::new(("diagnostics-row", window, index))
}

/// The id of the list's visible rect, which the scenes read.
pub(crate) fn list_id(window: WindowId) -> Id {
    Id::new(("diagnostics-list", window))
}

/// The id of the hairline between the list and the detail block.
pub(crate) fn hairline_id(window: WindowId) -> Id {
    Id::new(("diagnostics-hairline", window))
}

/// The id of the detail block under the list.
pub(crate) fn detail_id(window: WindowId) -> Id {
    Id::new(("diagnostics-detail", window))
}

/// The id of the hint row under the detail block.
pub(crate) fn hint_id(window: WindowId) -> Id {
    Id::new(("diagnostics-hint", window))
}

/// The owners the core's rules name, for the tests: the text of each `OWNER_`
/// constant of osmena-core's diagnostics, with the engine's as [`ENGINE_OWNER`].
/// `every_owner_the_core_builds_is_listed_here` ties this list to the rules.
#[cfg(test)]
pub(crate) const CORE_OWNERS: [&str; 8] = [
    "crates/osmena-chrome/src/routing.rs",
    "crates/osmena-chrome/src/chrome.rs",
    "crates/osmena-shell/src/window.rs",
    "crates/osmena-shell/src/app.rs",
    "crates/osmena-shell/src/diagnostics/system.rs",
    "crates/osmena-shell/src/shell.rs",
    "crates/osmena-core/src/model.rs",
    ENGINE_OWNER,
];

/// The space between the list and the hairline, and between the hairline
/// and the detail block.
pub(crate) const SECTION_GAP: f32 = 8.0;
/// The space between the detail block and the hint row.
pub(crate) const HINT_GAP: f32 = 6.0;

/// What Enter does on `row`, said in the detail block when the row has no
/// detail of its own. Each action's words are what [`press`] sends for it;
/// `None` for a row Enter does nothing on. While reports cannot be saved
/// (`cannot_save`, the reason the view gives), Save says that it tries, with
/// that reason, since the notice above the list says it cannot.
pub(crate) fn enter_does(row: &Row, cannot_save: Option<&str>) -> Option<String> {
    let words = match row {
        Row::Action(Action::Save) => match cannot_save {
            Some(why) => format!("Enter tries to save a report; {why}"),
            None => "Enter saves a report".to_string(),
        },
        Row::Action(Action::Copy) => "Enter copies the report to the clipboard".to_string(),
        Row::Action(Action::Reveal) => "Enter shows the reports folder".to_string(),
        Row::Action(Action::Reset) => "Enter resets this window's input".to_string(),
        Row::Heading { open: true, .. } => "Enter folds this section".to_string(),
        Row::Heading { open: false, .. } => "Enter unfolds this section".to_string(),
        Row::Incident {
            report: Some(_), ..
        } => "Enter shows the report".to_string(),
        Row::Incident { report: None, .. }
        | Row::Notice { .. }
        | Row::Line { .. }
        | Row::Finding { .. } => return None,
    };
    Some(words)
}

/// One row of the panel, drawn across `inner` points under `id`; the focused
/// row is filled with the selection colour, a hovered one with the hover
/// colour.
fn draw_row(
    ui: &mut Ui,
    palette: &Palette,
    inner: f32,
    row: &Row,
    focused: bool,
    id: Id,
) -> egui::Response {
    let (rect, response) = allocate_as(ui, Vec2::new(inner, ROW_HEIGHT), id, Sense::click());
    let painter = ui.painter().with_clip_rect(rect);
    let fill = RowFill::of(focused, response.hovered());
    if fill != RowFill::Surface {
        painter.rect_filled(rect, theme::CORNER, fill.colour(palette));
    }
    // Every colour the row's text takes is one of these, on the fill above.
    let inks = RowInks::on(palette, fill);
    let tone_color = |tone: &Tone| inks.tone(*tone);
    let centre = rect.center().y;
    match row {
        Row::Action(action) => {
            painter.text(
                Pos2::new(rect.left() + 10.0, centre),
                Align2::LEFT_CENTER,
                action.label(),
                FontId::proportional(ROW_TEXT),
                inks.ink,
            );
            painter.text(
                Pos2::new(rect.right() - 10.0, centre),
                Align2::RIGHT_CENTER,
                action.letter().to_string(),
                FontId::proportional(ROW_TEXT),
                inks.accent,
            );
        }
        Row::Notice { text, tone } => {
            cut_text(
                &painter,
                Pos2::new(rect.left() + 10.0, centre),
                Align2::LEFT_CENTER,
                text,
                FontId::proportional(ROW_TEXT),
                tone_color(tone),
                inner - 20.0,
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
                FontId::new(ROW_TEXT, egui::FontFamily::Name(theme::MEDIUM.into())),
                inks.ink,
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
                FontId::proportional(HINT_TEXT),
                inks.secondary,
            );
            painter.hline(
                rect.x_range(),
                rect.bottom(),
                Stroke::new(1.0_f32, palette.hairline),
            );
        }
        Row::Line { label, value, tone } => {
            draw_line(&painter, rect, &inks, label, value, *tone);
        }
        Row::Finding {
            title,
            detail,
            owner,
            tone,
        } => {
            // The list shows the detail with its owner; the detail block shows
            // the owner whole on a line of its own.
            let value = format!("{detail} ({owner})");
            draw_line(&painter, rect, &inks, title, &value, *tone);
        }
        Row::Incident { text, report } => {
            // The text stops short of the report's label at the right.
            let hint = "Enter shows the report";
            let hint_font = FontId::proportional(HINT_TEXT);
            let hint_width = match report {
                Some(_) => {
                    let job = LayoutJob::simple_singleline(
                        hint.to_string(),
                        hint_font.clone(),
                        inks.accent,
                    );
                    painter.layout_job(job).size().x + LABEL_GUTTER
                }
                None => 0.0,
            };
            cut_text(
                &painter,
                Pos2::new(rect.left() + 22.0, centre),
                Align2::LEFT_CENTER,
                text,
                FontId::proportional(ROW_TEXT),
                inks.ink,
                inner - 22.0 - 10.0 - hint_width,
            );
            if report.is_some() {
                painter.text(
                    Pos2::new(rect.right() - 10.0, centre),
                    Align2::RIGHT_CENTER,
                    hint,
                    hint_font,
                    inks.accent,
                );
            }
        }
    }
    response
}

/// A labelled line of the list: the label cut short of the value's column,
/// so that a long title never runs into the value beside it, and the value
/// cut at the row's right edge. The whole of either is in the detail block.
fn draw_line(painter: &Painter, rect: Rect, inks: &RowInks, label: &str, value: &str, tone: Tone) {
    let centre = rect.center().y;
    cut_text(
        painter,
        Pos2::new(rect.left() + 22.0, centre),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(ROW_TEXT),
        inks.secondary,
        VALUE_COLUMN - LABEL_GUTTER - 22.0,
    );
    cut_text(
        painter,
        Pos2::new(rect.left() + VALUE_COLUMN, centre),
        Align2::LEFT_CENTER,
        value,
        FontId::proportional(ROW_TEXT),
        inks.tone(tone),
        rect.width() - VALUE_COLUMN - 10.0,
    );
}

/// How many rows Page Up and Page Down move by.
pub(crate) const PAGE: usize = 10;

/// A part of the panel that Enter on its heading folds and unfolds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Section {
    /// The findings the rules built, worst first.
    Findings,
    /// The window's input: where a press would go and what holds the pointer.
    Input,
    /// The pointer test's counts and what the system reports of the pointer.
    PointerTest,
    /// The incidents of this run, newest first.
    Incidents,
    /// The window's tabs and their views, and the profile's engine.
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
    /// Save a report of the window, as `Command::SaveDiagnosticReport`.
    Save,
    /// Copy the report of the window to the clipboard.
    Copy,
    /// Show the reports folder in the system's file manager.
    Reveal,
    /// Reset the window's input, as `Command::ResetInput`.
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
    /// The ink: a fact with nothing wrong with it.
    Plain,
    /// The warning colour: a fact with a concern, or a warning finding.
    Warning,
    /// The error colour: an error finding, or a save that cannot be made.
    Error,
}

/// One row of the panel. The focus moves over every row; Enter acts on
/// an action, a heading, and an incident that has a report.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Row {
    /// One of the four actions.
    Action(Action),
    /// What the last save did, or why nothing can be saved.
    Notice {
        /// The words of the notice.
        text: String,
        /// How the words are coloured.
        tone: Tone,
    },
    /// A section's heading, with its line count and whether it is open.
    Heading {
        /// The section the heading names.
        section: Section,
        /// Whether the section's lines are shown under it.
        open: bool,
        /// How many lines the section has, shown or not.
        count: usize,
    },
    /// A finding of the rules: its title, its detail and the file that owns
    /// it. The owner is its own part, so the detail block can show it whole.
    Finding {
        /// The finding's title.
        title: String,
        /// What the finding says of the title.
        detail: String,
        /// The file the finding's rule lives in.
        owner: &'static str,
        /// How the finding is coloured, by its severity.
        tone: Tone,
    },
    /// A labelled fact.
    Line {
        /// What the line is about.
        label: String,
        /// The fact itself, or a finding's detail and owner.
        value: String,
        /// How the value is coloured.
        tone: Tone,
    },
    /// An incident of this run, with its report when it has one.
    Incident {
        /// The incident's kind, age, summary and whether it healed.
        text: String,
        /// The report the incident was written to, if one was.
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
    /// The first frame: the entrance starts from nothing.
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
    /// The Up arrow.
    Up,
    /// The Down arrow.
    Down,
    /// The Home key.
    Home,
    /// The End key.
    End,
    /// The Page Up key.
    PageUp,
    /// The Page Down key.
    PageDown,
    /// The Enter key.
    Enter,
    /// The Escape key.
    Escape,
    /// A letter, in upper case, whether or not Shift was held.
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
        .map(|finding| Row::Finding {
            title: finding.title.clone(),
            detail: finding.detail.clone(),
            owner: finding.owner,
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
                value: format!("{} {}", tab.address, title_length_text(tab.title_length)),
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

/// An error as long as the rules build one: the capture holds two buttons
/// the system reports up, the window named in full, and its owner.
#[cfg(test)]
pub(crate) fn longest_finding() -> Finding {
    Finding {
        severity: Severity::Error,
        title: "Window 1 of profile \"default\": the pointer capture holds Left, Right, which the system reports up".into(),
        detail: "Held for 1 min 12 s by the page side, view 12. Every pointer event goes there until the button is released; the system says it already was.".into(),
        owner: "crates/osmena-chrome/src/routing.rs",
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
                            title_length: 6,
                            address: "https://site1.example/".into(),
                            state: vec![fact("loading", "no")],
                        },
                        TabFacts {
                            id: TabId(2),
                            title_length: 6,
                            address: "https://site2.example/".into(),
                            state: Vec::new(),
                        },
                    ],
                    views: vec![(TabId(1), view_facts)],
                }],
            }],
        }),
        findings: vec![
            longest_finding(),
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
    use osmena_core::ChromeColor;
    use osmena_core::diagnostics::{
        CaptureFacts, EventCount, PointerHold, PointerSide, ProfileFacts, Snapshot, SystemWindow,
        TabFacts, findings,
    };
    use osmena_core::{Command, FolderId, TabId, WindowId};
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
        let Row::Finding {
            detail,
            owner,
            tone,
            ..
        } = &shown[5]
        else {
            panic!("the first finding is a finding");
        };
        assert_eq!(*tone, Tone::Error);
        assert_eq!(*owner, "crates/osmena-chrome/src/routing.rs");
        assert!(!detail.is_empty());
        let Row::Finding { tone, .. } = &shown[7] else {
            panic!("the third finding is a finding");
        };
        assert_eq!(*tone, Tone::Plain);
    }

    #[test]
    fn a_finding_has_its_owner_as_its_own_part_of_its_detail() {
        let finding = Row::Finding {
            title: "A title".into(),
            detail: "The detail".into(),
            owner: "crates/osmena-chrome/src/diagnostics.rs",
            tone: Tone::Warning,
        };
        assert_eq!(
            detail_of(&finding),
            Some(Detail {
                head: "A title".into(),
                body: "The detail".into(),
                tone: Tone::Warning,
                owner: Some("crates/osmena-chrome/src/diagnostics.rs".into()),
            })
        );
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

    #[test]
    fn a_line_has_its_whole_label_and_value_as_its_detail() {
        let row = Row::Line {
            label: "Window 1 of profile \"default\": a long title".into(),
            value: "a long detail (crates/osmena-chrome/src/routing.rs)".into(),
            tone: Tone::Error,
        };
        assert_eq!(
            detail_of(&row),
            Some(Detail {
                head: "Window 1 of profile \"default\": a long title".into(),
                body: "a long detail (crates/osmena-chrome/src/routing.rs)".into(),
                tone: Tone::Error,
                owner: None,
            })
        );
    }

    #[test]
    fn an_incident_and_a_notice_have_their_whole_text_as_their_detail() {
        let incident = Row::Incident {
            text: "input-wedge at 1 min 11 s: Left held by the page (healed)".into(),
            report: Some(PathBuf::from("/d/x.md")),
        };
        assert_eq!(
            detail_of(&incident).map(|d| d.head),
            Some("input-wedge at 1 min 11 s: Left held by the page (healed)".into())
        );
        let notice = Row::Notice {
            text: "Reports cannot be saved: the folder could not be made".into(),
            tone: Tone::Error,
        };
        assert_eq!(
            detail_of(&notice),
            Some(Detail {
                head: "Reports cannot be saved: the folder could not be made".into(),
                body: String::new(),
                tone: Tone::Error,
                owner: None,
            })
        );
    }

    #[test]
    fn an_action_and_a_heading_have_no_detail() {
        assert_eq!(detail_of(&Row::Action(Action::Save)), None);
        let heading = Row::Heading {
            section: Section::Findings,
            open: true,
            count: 3,
        };
        assert_eq!(detail_of(&heading), None);
    }

    #[test]
    fn the_detail_job_wraps_to_the_detail_lines_and_cuts_with_an_ellipsis() {
        let palette = Palette::new(ChromeColor::Shell, false);
        let detail = Detail {
            head: "head".into(),
            body: "body".into(),
            tone: Tone::Plain,
            owner: None,
        };
        let job = detail_job(&detail, &palette, 300.0, 3);
        assert_eq!(job.text, "head\nbody");
        assert_eq!(job.wrap.max_rows, 3);
        assert_eq!(job.wrap.max_width, 300.0);
        assert_eq!(job.wrap.overflow_character, Some('\u{2026}'));
    }

    #[test]
    fn the_owner_wraps_at_spaces_and_is_cut_only_with_an_ellipsis() {
        let palette = Palette::new(ChromeColor::Shell, false);
        let job = owner_job(ENGINE_OWNER, &palette, 300.0, 3);
        assert_eq!(job.text, ENGINE_OWNER);
        assert_eq!(job.wrap.max_width, 300.0);
        assert!(
            !job.wrap.break_anywhere,
            "the owner wraps at spaces: break_anywhere would split a path inside a word"
        );
        assert_eq!(
            job.wrap.max_rows, 3,
            "the owner is cut after the rows given"
        );
        assert_eq!(job.wrap.overflow_character, Some('\u{2026}'));
    }

    #[test]
    fn a_wide_tall_window_gives_the_block_five_lines_or_what_the_reference_needs() {
        assert_eq!(detail_lines(1000.0, 24.0, 16.0, 1, 3), 5);
        assert_eq!(detail_lines(1000.0, 24.0, 16.0, 2, 6), 8);
    }

    #[test]
    fn a_narrow_tall_window_gives_the_head_and_the_owner_whole() {
        assert_eq!(detail_lines(1000.0, 24.0, 16.0, 3, 7), 10);
    }

    #[test]
    fn a_short_window_caps_the_block_so_the_list_keeps_three_rows() {
        // Three list rows and six lines of block: the block gets six, and one
        // point more of height gives no seventh line until a whole line fits.
        let available = 3.0 * 24.0 + 6.0 * 16.0;
        assert_eq!(detail_lines(available, 24.0, 16.0, 3, 7), 6);
        assert_eq!(detail_lines(available + 15.0, 24.0, 16.0, 3, 7), 6);
        assert_eq!(detail_lines(available + 16.0, 24.0, 16.0, 3, 7), 7);
    }

    #[test]
    fn a_window_too_short_for_that_still_gives_the_owner_and_one_line_of_head() {
        let available = 3.0 * 24.0 + 2.0 * 16.0;
        assert_eq!(detail_lines(available, 24.0, 16.0, 3, 7), 4);
        assert_eq!(detail_lines(0.0, 24.0, 16.0, 0, 0), 2);
    }

    #[test]
    fn the_reference_finding_is_the_one_the_core_builds_for_its_capture_rule() {
        // A capture held on tab 12, which the window does not show: the rule
        // quotes the window and its profile, and nothing else of a window's.
        let mut window = quiet_window(1, 1);
        window.input.capture = Some(CaptureFacts {
            side: PointerSide::Page,
            view: Some(TabId(12)),
            buttons: vec!["Left".into(), "Right".into()],
            held_for: Duration::from_secs(72),
        });
        window.views.push((TabId(12), Vec::new()));
        let found = findings(&snapshot_of(vec![profile_with(window, Vec::new())]));
        assert_eq!(found.len(), 1, "the capture is the one finding: {found:?}");
        assert_eq!(found[0].title, REFERENCE_TITLE);
        assert_eq!(found[0].detail, REFERENCE_DETAIL);
    }

    #[test]
    fn the_engine_owner_is_the_one_the_core_gives_an_engine_fact() {
        let engine = vec![Fact::new("live views", "2").concerning("no window shows them")];
        let found = findings(&snapshot_of(vec![profile_with(quiet_window(1, 1), engine)]));
        let owners: Vec<&str> = found.iter().map(|finding| finding.owner).collect();
        assert_eq!(owners, vec![ENGINE_OWNER]);
    }

    #[test]
    fn every_owner_the_core_builds_is_listed_here() {
        // One snapshot that trips every rule that names an owner.
        let mut held = quiet_window(1, 1);
        held.focused = true;
        held.input.key_events = EventCount {
            count: 9,
            since_last: Some(Duration::from_secs(2)),
        };
        held.input.capture = Some(CaptureFacts {
            side: PointerSide::Page,
            view: Some(TabId(12)),
            buttons: vec!["Left".into()],
            held_for: Duration::from_secs(72),
        });
        held.views.push((TabId(12), Vec::new()));
        held.input.holds.push(PointerHold::FolderList(FolderId(7)));
        held.input
            .chrome
            .push(Fact::new("egui focus", "none").concerning("a field keeps it"));
        held.tabs[0]
            .state
            .push(Fact::new("loading", "no").concerning("stuck"));
        let mut snapshot = snapshot_of(vec![profile_with(
            held,
            vec![Fact::new("live views", "2").concerning("none")],
        )]);
        snapshot
            .process
            .push(Fact::new("pid", "1").concerning("stale"));
        let system = |class: &str, under_pointer: bool, modal: bool, browser: Option<WindowId>| {
            SystemWindow {
                class: class.into(),
                title: osmena_core::diagnostics::WindowTitle::Length(0),
                frame: [0.0, 0.0, 10.0, 10.0],
                visible: true,
                alpha: 1.0,
                level: 0,
                ignores_pointer: false,
                key: false,
                has_sheet: browser.is_some(),
                modal,
                under_pointer,
                browser_window: browser,
            }
        };
        snapshot.system_windows = vec![
            system("Panel", true, false, None),
            system("Dialog", false, true, None),
            system("Browser", false, false, Some(WindowId(1))),
        ];
        let mut owners: Vec<&str> = findings(&snapshot)
            .iter()
            .map(|finding| finding.owner)
            .collect();
        owners.sort_unstable();
        owners.dedup();
        let mut listed = CORE_OWNERS.to_vec();
        listed.sort_unstable();
        assert_eq!(owners, listed);
    }

    /// A window with nothing in it: one tab, `active` shown, no input.
    fn quiet_window(id: u64, active: u64) -> WindowFacts {
        WindowFacts {
            id: WindowId(id),
            focused: false,
            fullscreen: false,
            active: TabId(active),
            input: InputFacts {
                cursor: None,
                side: PointerSide::Page,
                capture: None,
                holds: Vec::new(),
                system_buttons: None,
                pointer_events: EventCount::default(),
                key_events: EventCount::default(),
                chrome_draws_page: false,
                keyboard_view: None,
                chrome: Vec::new(),
            },
            tabs: vec![TabFacts {
                id: TabId(active),
                title_length: 4,
                address: "https://a.example/".into(),
                state: Vec::new(),
            }],
            views: Vec::new(),
        }
    }

    /// A profile named "default" with `window` and `engine` facts.
    fn profile_with(window: WindowFacts, engine: Vec<Fact>) -> ProfileFacts {
        ProfileFacts {
            name: "default".into(),
            engine,
            windows: vec![window],
        }
    }

    /// A snapshot of `profiles`, after the pointer has been quiet a while.
    fn snapshot_of(profiles: Vec<ProfileFacts>) -> Snapshot {
        Snapshot {
            uptime: Duration::from_secs(95),
            profiles,
            ..Snapshot::default()
        }
    }

    #[test]
    fn the_hint_says_what_enter_does_on_each_kind_of_row() {
        assert!(HINT.contains("Enter runs, folds or shows."));
    }

    #[test]
    fn enter_says_what_it_does_on_each_kind_of_row() {
        // Each action's words are what `press` sends for it.
        let said = |row: &Row| enter_does(row, None);
        assert_eq!(
            said(&Row::Action(Action::Save)).as_deref(),
            Some("Enter saves a report")
        );
        assert_eq!(
            said(&Row::Action(Action::Copy)).as_deref(),
            Some("Enter copies the report to the clipboard")
        );
        assert_eq!(
            said(&Row::Action(Action::Reveal)).as_deref(),
            Some("Enter shows the reports folder")
        );
        assert_eq!(
            said(&Row::Action(Action::Reset)).as_deref(),
            Some("Enter resets this window's input")
        );
        let heading = |open| Row::Heading {
            section: Section::Findings,
            open,
            count: 3,
        };
        assert_eq!(
            said(&heading(true)).as_deref(),
            Some("Enter folds this section")
        );
        assert_eq!(
            said(&heading(false)).as_deref(),
            Some("Enter unfolds this section")
        );
        let with_report = Row::Incident {
            text: "input-wedge at 1 min 11 s: Left held by the page (healed)".into(),
            report: Some(PathBuf::from("/d/x.md")),
        };
        assert_eq!(
            said(&with_report).as_deref(),
            Some("Enter shows the report")
        );
        let without = Row::Incident {
            text: "stall at 31 s: a pause (healed)".into(),
            report: None,
        };
        assert_eq!(said(&without), None);
        let line = Row::Line {
            label: "Moves received".into(),
            value: "37".into(),
            tone: Tone::Plain,
        };
        assert_eq!(said(&line), None);
        let notice = Row::Notice {
            text: "Saved /d/x.md".into(),
            tone: Tone::Plain,
        };
        assert_eq!(said(&notice), None);
    }

    #[test]
    fn save_says_it_tries_while_reports_cannot_be_saved() {
        // The notice above the list says the folder could not be made, so the
        // line under the list must not promise a save.
        let save = Row::Action(Action::Save);
        assert_eq!(
            enter_does(&save, Some("the folder could not be made")).as_deref(),
            Some("Enter tries to save a report; the folder could not be made")
        );
        assert_eq!(
            enter_does(
                &Row::Action(Action::Copy),
                Some("the folder could not be made")
            )
            .as_deref(),
            Some("Enter copies the report to the clipboard"),
            "the other actions say what they do whatever the save"
        );
    }
}
