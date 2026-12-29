//! The window chrome: tab strip, toolbar, bookmarks bar, status overlay,
//! and crash panel. Pure functions of the model that return the commands
//! the user issued.

use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::Duration;

use egui::emath::GuiRounding;
use egui::{
    Align2, Button, Color32, CornerRadius, FontFamily, FontId, Frame, Id, Key, Margin, Panel, Pos2,
    Rect, RichText, Sense, Stroke, StrokeKind, TextStyle, TextureHandle, TextureOptions, Ui, Vec2,
};
use keyboard_types::Code;
use osmena_core::profile::DEFAULT_PROFILE_NAME;
use osmena_core::{
    Avatar, BlockedPage, Bookmark, Bookmarks, Brand, ChromeColor, Command, CommandKind, Completion,
    EngineInfo, Extension, Favicon, Folder, FolderIcon, FolderId, FolderTarget, History, KeyChord,
    Keymap, LaunchData, LaunchSettings, LoadFailure, LoadState, ProfileForm, Prompt, RgbaImage,
    StripItem, Suggestion, SuggestionCache, SuggestionSource, Tab, TabId, UpdateStatus,
    UrlTemplate, Window, WindowId, completion,
};
use url::{ParseError, Url};

use osmena_core::diagnostics::PointerHold;
use osmena_core::download::{DownloadState, Downloads, describe_download};
use osmena_core::extension::SidePanel;

use crate::favicon;
use crate::icons::{self, Icon};
use crate::menus::bookmark_label;
use crate::routing::PanelRects;
use crate::theme;

/// The widest a title is drawn in a folder's drop-down list.
const FOLDER_LIST_TITLE_MAX_CHARS: usize = 36;
/// The square a tab's icon is drawn in, in points; the texture is
/// fitted to the pixels that square covers (`favicon::fit`).
const FAVICON_SIZE: f32 = 16.0;
/// Tab geometry, in points.
const TAB_HEIGHT: f32 = 32.0;
/// Every tab in the strip is `TAB_WIDTH` wide until the strip runs out
/// of room; then all of them shrink alike ([`tab_share`]), each down
/// to its own least width ([`tab_min_width`]), after which the strip
/// scrolls. `TAB_MIN_WIDTH` is the least of a tab that shows its icon
/// and nothing else; the active tab never goes under
/// `TAB_ACTIVE_MIN_WIDTH`, which is what keeps its close control
/// beside the icon.
const TAB_WIDTH: f32 = 200.0;
const TAB_MIN_WIDTH: f32 = 40.0;
const TAB_ACTIVE_MIN_WIDTH: f32 = 64.0;
/// Narrower than this, an inactive tab shows its close control only
/// while hovered, so its title keeps the room.
const TAB_CLOSE_MIN_WIDTH: f32 = 110.0;
const TAB_PADDING_X: f32 = 12.0;
const TAB_CORNER: u8 = theme::CORNER;
/// The tab titles' font: a notch under the body text.
const TAB_FONT_SIZE: f32 = 11.5;

/// The letter a strip label's band is measured from: a capital, from
/// its top to the baseline. See [`text_top_centered`].
const TEXT_BAND: &str = "H";
const CLOSE_SIZE: f32 = 18.0;
/// How far the close control reaches into the tab's right padding,
/// so its hover ring has room without pushing the title.
const CLOSE_INSET: f32 = 4.0;
/// The gap between a tab's icon and its title.
const TAB_ICON_GAP: f32 = 6.0;
/// The least room a tab's title is drawn in: under this (about two
/// glyphs) the title is left out and the icon speaks for the tab.
const TAB_TITLE_MIN: f32 = 24.0;
/// How far a title that does not fit fades out before its room ends.
const TAB_TITLE_FADE: f32 = 20.0;
/// The recording mark on a tab whose page is using the microphone or
/// the camera: a red dot left of the icon, its diameter, the gap to
/// the icon, and how long one fade out and back in takes.
const REC_DOT: f32 = 8.0;
const REC_GAP: f32 = 5.0;
const REC_PERIOD_SECS: f64 = 2.4;
/// A red that reads on every swatch's tabs, light or dark.
const REC_RED: Color32 = Color32::from_rgb(226, 54, 54);
/// The "+" button on the strip.
const MENU_WIDTH: f32 = 28.0;
/// How far the tabs fade into the strip at an end of the row that has
/// more tabs scrolled out of sight beyond it, and how long the fade
/// takes to come and go.
const STRIP_FADE_WIDTH: f32 = 36.0;
const STRIP_FADE_SECS: f32 = 0.12;
/// Between the last tab and the "+".
const PLUS_GAP: f32 = 4.0;
/// The least width of the strip's drag area, the stretch right of the
/// "+" that moves a frameless window: however many tabs there are,
/// this much of the strip is never theirs.
const GRAB_MIN_WIDTH: f32 = 56.0;
/// The grip painted at the drag area's left end, beside the "+": rows
/// and columns of dots, their pitch and their size, in points.
const GRIP_ROWS: usize = 3;
const GRIP_COLUMNS: usize = 6;
const GRIP_PITCH: f32 = 5.0;
const GRIP_DOT: f32 = 2.0;
/// From the "+" to the grip's first column.
const GRIP_INSET: f32 = 8.0;
/// One window control (minimize, maximize, close) on a frameless window.
const CONTROL_WIDTH: f32 = 40.0;
/// Room for macOS's traffic lights at the left of a frameless strip.
const TRAFFIC_LIGHTS_INSET: f32 = 72.0;
/// A toolbar button for an extension's action, and the icon inside it.
const ACTION_SIZE: f32 = 28.0;
const ACTION_ICON: f32 = 16.0;
/// The side of a glyph's button on a popup's surface, and of one that
/// shares a row with small text buttons.
const POPUP_ACTION: f32 = 24.0;
const POPUP_SMALL_ACTION: f32 = 20.0;
/// The padding inside the address bar: a notch taller than a settings
/// field, so the pill is as tall as the buttons beside it.
const ADDRESS_MARGIN: Margin = Margin {
    left: (ADDRESS_LEAD_INSET + FAVICON_SIZE + ADDRESS_LEAD_GAP) as i8,
    right: 12,
    top: 7,
    bottom: 7,
};
/// The icon at the address bar's left end (`AddressLead`): how far in
/// from the pill's edge it starts, and the gap before the text.
const ADDRESS_LEAD_INSET: f32 = 10.0;
const ADDRESS_LEAD_GAP: f32 = 6.0;
/// The widest a folder's name is drawn in the strip.
const FOLDER_NAME_MAX_CHARS: usize = 18;
/// How long a tab or chip takes to slide to a new place in the strip.
const STRIP_SLIDE_SECS: f32 = 0.12;

/// How near an end of the row's view the pointer of a drag scrolls the
/// row towards what is out of sight there.
const DRAG_SCROLL_EDGE: f32 = 32.0;

/// How fast such a drag scrolls the row, in points a second: about
/// twelve of the narrowest tabs, steady for as long as it is held.
const DRAG_SCROLL_SPEED: f32 = 480.0;
/// The Launch Panel's field's font size.
pub(crate) const LAUNCHER_FONT_SIZE: f32 = 22.0;
/// The widest a history match's title and address are drawn.
pub(crate) const SUGGESTION_TITLE_MAX_CHARS: usize = 64;
pub(crate) const SUGGESTION_URL_MAX_CHARS: usize = 90;
/// Inside a suggestion row, around its text.
pub(crate) const SUGGESTION_PADDING: f32 = 4.0;
/// The icon at the left of a suggestion row (a star for a bookmark).
pub(crate) const SUGGESTION_ICON: f32 = 14.0;

/// The bookmarks bar: its chips' height, the gap between them, the
/// padding inside one, the widest title drawn in one, and the width of
/// the "»" chip that holds what did not fit.
const BAR_CHIP_HEIGHT: f32 = 24.0;
const BAR_CHIP_GAP: f32 = 2.0;
const BAR_CHIP_PADDING: f32 = 6.0;
const BAR_TITLE_MAX_CHARS: usize = 24;
const BAR_OVERFLOW_WIDTH: f32 = 28.0;
/// The bookmark popover's width.
const BOOKMARK_POPOVER_WIDTH: f32 = 340.0;
/// The find bar's field width, and its inset from the page's top-right
/// corner.
const FIND_FIELD_WIDTH: f32 = 220.0;
const FIND_BAR_INSET: f32 = 12.0;
/// The downloads popover: its width, how many rows it shows before
/// scrolling, and the widest file name drawn in a row.
const DOWNLOADS_POPOVER_WIDTH: f32 = 400.0;
const DOWNLOADS_LIST_HEIGHT: f32 = 380.0;
const DOWNLOAD_NAME_MAX_CHARS: usize = 44;
/// The toolbar's avatar button: the disc inside it, and the discs the
/// profile dialog offers.
const AVATAR_RADIUS: f32 = 10.0;
/// The size an avatar's glyph is set at, as a multiple of its disc's
/// radius. The drawings are made on a grid of 16 for a disc of 20: on
/// the toolbar's disc a unit of the grid is a point.
const AVATAR_GLYPH: f32 = 1.6;
const AVATAR_CHOICE_RADIUS: f32 = 16.0;
const AVATAR_PREVIEW_RADIUS: f32 = 28.0;
/// How many avatars per row in the profile dialog.
const AVATAR_COLUMNS: usize = 6;
/// Between the avatars of the profile dialog, and between its swatches.
const AVATAR_SPACING: f32 = 6.0;
const SWATCH_SIZE: f32 = 26.0;
const SWATCH_SPACING: f32 = 4.0;
/// The "Restart to update" pill in the toolbar: a green that reads on
/// every swatch's toolbar, light or dark, with white text.
const UPDATE_PILL: Color32 = Color32::from_rgb(31, 112, 72);
const UPDATE_PILL_HOVER: Color32 = Color32::from_rgb(42, 134, 88);

/// The shades the chrome paints with, all derived from the profile's
/// [`ChromeColor`]: the tab strip is the swatch at its top and fades to
/// the toolbar's fill at its bottom edge ([`Palette::strip_at`]), where
/// a one-pixel edge (`strip_edge`) separates it from the toolbar; tabs
/// are the swatch lifted halfway and more to white (opaque, so they
/// never rely on the gradient behind them for contrast), and the active
/// tab shares the toolbar's fill, which is the swatch washed most of
/// the way to the page background, and flares out over that edge
/// ([`active_tab_body`]), so it reads as part of the toolbar. The ink
/// on any tab comes from its fill ([`Palette::ink_on`]): dark on the
/// lifted fills, light only on a dark-mode toolbar; the strip's other
/// glyphs pick `text_on_strip` by the swatch's luminance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub strip: Color32,
    pub toolbar: Color32,
    pub text_on_strip: Color32,
    /// The one-pixel line along the strip's bottom edge, under every
    /// tab but the active one, whose outline continues it.
    pub strip_edge: Color32,
    pub tab_idle: Color32,
    pub tab_hover: Color32,
    pub tab_selected: Color32,
    pub tab_outline: Color32,
    /// The profile's accent: the deep shade of the swatch's family in
    /// light mode, its pastel in dark mode. The focus ring of every
    /// field, the lit chips, the links.
    pub accent: Color32,
    /// Selected text, and the picked row of a list: the page's colour
    /// moved part of the way to the accent, opaque so text stays
    /// legible over it.
    pub selection: Color32,
    /// What a popup or a sheet over the page is drawn on: the page's
    /// colour tinted a little by the swatch.
    pub surface: Color32,
    /// A card on the surface (a tile of the Launch Panel): the surface
    /// a shade further towards the swatch.
    pub card: Color32,
    /// The faint line around a popup.
    pub hairline: Color32,
    /// The address bar and the Launch Panel's field at rest: the
    /// toolbar's fill a shade darker, so the pill shows without a line.
    pub field: Color32,
    /// The same field while it has the keyboard: the page's colour,
    /// with the accent ring around it.
    pub field_focus: Color32,
    /// The fill behind a toolbar icon button under the pointer.
    pub hover: Color32,
    /// The text colour on the surface and the cards.
    pub ink: Color32,
    /// The text of an error line of the Diagnostics panel: a red, which
    /// reads on the surface and on the selection at AA.
    pub error: Color32,
    /// The text of a warning line of the Diagnostics panel: an amber, which
    /// reads on the surface and on the selection at AA.
    pub warning: Color32,
    /// The key hint of the Diagnostics panel, the owner's line and what Enter
    /// does: the ink moved towards the surface, short of the ink's full
    /// strength, and held at AA on the surface. On a lit row (focused or
    /// hovered) it gives way to the ink (see [`Palette::secondary_ink`]).
    pub hint: Color32,
}

impl Palette {
    pub fn new(color: ChromeColor, dark_mode: bool) -> Palette {
        let [r, g, b] = color.rgb();
        let strip = Color32::from_rgb(r, g, b);
        let page = if dark_mode {
            Color32::from_gray(32)
        } else {
            Color32::WHITE
        };
        let light_strip = luminance(strip) > 0.55;
        let veil = if light_strip {
            Color32::BLACK
        } else {
            Color32::WHITE
        };
        let veil_alpha = |a: u8| Color32::from_rgba_unmultiplied(veil.r(), veil.g(), veil.b(), a);
        let toolbar = blend(strip, page, 0.84);
        let accent = accent_for(color, dark_mode);
        let (surface, card, hairline, field, field_focus, hover, selection) = if dark_mode {
            let surface = blend(Color32::from_gray(38), strip, 0.12);
            (
                surface,
                blend(surface, Color32::WHITE, 0.05),
                Color32::from_white_alpha(24),
                blend(toolbar, Color32::WHITE, 0.08),
                blend(toolbar, Color32::WHITE, 0.14),
                blend(toolbar, Color32::WHITE, 0.12),
                blend(page, accent, 0.30),
            )
        } else {
            let surface = blend(page, strip, 0.06);
            (
                surface,
                blend(surface, strip, 0.10),
                Color32::from_black_alpha(22),
                blend(toolbar, Color32::BLACK, 0.06),
                page,
                blend(toolbar, Color32::BLACK, 0.10),
                blend(page, accent, 0.26),
            )
        };
        let ink = if dark_mode {
            Color32::from_gray(222)
        } else {
            Color32::from_gray(40)
        };
        // The tones are hues moved towards the ink: the contrast test holds
        // each on the surface and the selection of every swatch.
        let (error, warning) = if dark_mode {
            // Pale: the selection is dark, so a tone reads on it only at
            // a high luminance.
            (
                Color32::from_rgb(255, 214, 206),
                Color32::from_rgb(255, 226, 150),
            )
        } else {
            (
                Color32::from_rgb(150, 20, 20),
                Color32::from_rgb(120, 62, 0),
            )
        };
        let hint = blend(ink, surface, 0.2);
        Palette {
            strip,
            toolbar,
            text_on_strip: if light_strip {
                Color32::from_gray(24)
            } else {
                Color32::WHITE
            },
            accent,
            selection,
            surface,
            card,
            hairline,
            field,
            field_focus,
            hover,
            ink,
            error,
            warning,
            hint,
            // The edge sits where the strip has faded to the toolbar's
            // fill, so it contrasts with that, not with the swatch.
            strip_edge: if dark_mode {
                Color32::from_white_alpha(56)
            } else {
                Color32::from_black_alpha(48)
            },
            // Lifted from the swatch towards white, idle the least and
            // selected the most, all short of the active tab's wash.
            tab_idle: blend(strip, Color32::WHITE, 0.5),
            tab_hover: blend(strip, Color32::WHITE, 0.6),
            tab_selected: blend(strip, Color32::WHITE, 0.7),
            tab_outline: veil_alpha(180),
        }
    }

    /// The colour of secondary text on a row of the Diagnostics panel, a
    /// line's label or a heading's hint: the hint on the surface, and on a lit
    /// row (focused, or under the pointer, so on the selection or the hover
    /// fill) the ink, since the hint falls short of AA on those fills.
    pub fn secondary_ink(&self, lit: bool) -> Color32 {
        if lit { self.ink } else { self.hint }
    }

    /// The text colour that reads on `fill`: near-black on a light
    /// fill, near-white on a dark one.
    pub fn ink_on(&self, fill: Color32) -> Color32 {
        if luminance(fill) > 0.55 {
            Color32::from_gray(24)
        } else {
            Color32::from_gray(230)
        }
    }

    /// The veil over the window under an open overlay, `t` of the way in
    /// (0 when it starts, 1 when it is in full).
    pub fn scrim(&self, t: f32) -> Color32 {
        Color32::from_black_alpha((96.0 * t).round() as u8)
    }

    /// A field's fill: at rest, or while it has the keyboard.
    pub fn field_at(&self, focused: bool) -> Color32 {
        if focused {
            self.field_focus
        } else {
            self.field
        }
    }

    /// The strip's fill `t` of the way down it (0 at the top, 1 at the
    /// bottom edge): the swatch, easing into the toolbar's fill so the
    /// two meet without a line. The ease is quadratic: the top half
    /// stays close to the swatch, which keeps the tab titles legible on
    /// it, and the fade happens under the tabs' lower half.
    pub fn strip_at(&self, t: f32) -> Color32 {
        let t = t.clamp(0.0, 1.0);
        blend(self.strip, self.toolbar, t * t)
    }
}

/// `rect` filled with the strip's colour curve top to bottom: `bands`
/// quads of vertex colours, which egui interpolates, so the quadratic
/// ease keeps its shape instead of flattening into one ramp. The curve
/// reaches the toolbar's fill `ease_end` of the way down (1 for the
/// strip itself). The bands span only that top part, so every band
/// edge sits on the curve, where [`Palette::strip_at`] of the band's
/// share of the curve gives its colour; one quad in the toolbar's fill
/// covers the rest, from `ease_end` to the bottom, and is absent when
/// `ease_end` is 1.
fn gradient_mesh(rect: Rect, palette: &Palette, bands: u32, ease_end: f32) -> egui::Mesh {
    let mut mesh = egui::Mesh::default();
    let y_at = |share: f32| rect.top() + rect.height() * share;
    for band in 0..bands {
        let u0 = band as f32 / bands as f32;
        let u1 = (band + 1) as f32 / bands as f32;
        push_quad(
            &mut mesh,
            rect,
            y_at(u0 * ease_end),
            y_at(u1 * ease_end),
            palette.strip_at(u0),
            palette.strip_at(u1),
        );
    }
    if ease_end < 1.0 {
        let fill = palette.strip_at(1.0);
        push_quad(&mut mesh, rect, y_at(ease_end), rect.bottom(), fill, fill);
    }
    mesh
}

/// Which end of the scrolling tabs a fade is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FadeSide {
    Left,
    Right,
}

/// Whether tabs are out of sight past the left and the right end of a
/// row `content` wide, seen through a view `viewport` wide scrolled by
/// `offset`. Half a point of slack, so rounding leaves no fade on a
/// row that fits or is scrolled home.
fn scroll_overflow(offset: f32, viewport: f32, content: f32) -> (bool, bool) {
    (offset > 0.5, offset + viewport < content - 0.5)
}

/// The veil over an end of the scrolling tabs: the strip's own fill
/// (its colour curve down `strip`, as [`gradient_mesh`] paints it
/// behind the tabs), solid at the outer edge of `area` and clear at the
/// inner one, so the tabs there fade into the strip. `strength` (0 to
/// 1) scales it, for the fade's coming and going.
fn strip_fade(
    area: Rect,
    strip: Rect,
    palette: &Palette,
    side: FadeSide,
    strength: f32,
) -> egui::Mesh {
    const BANDS: u32 = 8;
    let (solid_x, clear_x) = match side {
        FadeSide::Left => (area.left(), area.right()),
        FadeSide::Right => (area.right(), area.left()),
    };
    let mut mesh = egui::Mesh::default();
    for band in 0..BANDS {
        let u0 = band as f32 / BANDS as f32;
        let u1 = (band + 1) as f32 / BANDS as f32;
        let (y0, y1) = (
            strip.top() + strip.height() * u0,
            strip.top() + strip.height() * u1,
        );
        let (c0, c1) = (
            palette.strip_at(u0).gamma_multiply(strength),
            palette.strip_at(u1).gamma_multiply(strength),
        );
        let base = mesh.vertices.len() as u32;
        mesh.colored_vertex(Pos2::new(solid_x, y0), c0);
        mesh.colored_vertex(Pos2::new(clear_x, y0), Color32::TRANSPARENT);
        mesh.colored_vertex(Pos2::new(clear_x, y1), Color32::TRANSPARENT);
        mesh.colored_vertex(Pos2::new(solid_x, y1), c1);
        mesh.add_triangle(base, base + 1, base + 2);
        mesh.add_triangle(base, base + 2, base + 3);
    }
    mesh
}

/// One horizontal quad across `rect` from `y0` to `y1`, its top edge in
/// `c0` and its bottom edge in `c1`.
fn push_quad(mesh: &mut egui::Mesh, rect: Rect, y0: f32, y1: f32, c0: Color32, c1: Color32) {
    let base = mesh.vertices.len() as u32;
    mesh.colored_vertex(Pos2::new(rect.left(), y0), c0);
    mesh.colored_vertex(Pos2::new(rect.right(), y0), c0);
    mesh.colored_vertex(Pos2::new(rect.right(), y1), c1);
    mesh.colored_vertex(Pos2::new(rect.left(), y1), c1);
    mesh.add_triangle(base, base + 1, base + 2);
    mesh.add_triangle(base, base + 2, base + 3);
}

/// The strip's background: `rect` filled with [`Palette::strip_at`] from
/// top to bottom, as a mesh of horizontal bands whose vertex colours
/// egui interpolates (the bands keep the quadratic ease from flattening
/// into one linear ramp), and the one-pixel edge along its bottom,
/// which every tab but the active one stops short of, and whose
/// outline that tab continues.
fn strip_background(rect: Rect, palette: &Palette, pixels_per_point: f32) -> egui::Shape {
    let mesh = gradient_mesh(rect, palette, 8, 1.0);
    // One pixel row, the strip's last; the tabs snap to the same grid.
    let edge = strip_edge_y(rect.bottom(), pixels_per_point);
    egui::Shape::Vec(vec![
        egui::Shape::mesh(mesh),
        egui::Shape::line_segment(
            [Pos2::new(rect.left(), edge), Pos2::new(rect.right(), edge)],
            Stroke::new(1.0 / pixels_per_point, palette.strip_edge),
        ),
    ])
}

/// The centre line of the strip's edge for a strip whose bottom is at
/// `bottom`: the middle of the last pixel row above it.
fn strip_edge_y(bottom: f32, pixels_per_point: f32) -> f32 {
    bottom.round_to_pixels(pixels_per_point) - 0.5 / pixels_per_point
}

/// Points along a circle of `radius` around `centre` from angle `from`
/// to `to` (radians, y down), ends included.
fn arc(centre: Pos2, radius: f32, from: f32, to: f32) -> Vec<Pos2> {
    const STEPS: usize = 8;
    (0..=STEPS)
        .map(|i| {
            let a = from + (to - from) * i as f32 / STEPS as f32;
            Pos2::new(centre.x + radius * a.cos(), centre.y + radius * a.sin())
        })
        .collect()
}

/// The rounding of a tab's top corners.
fn top_corners() -> CornerRadius {
    CornerRadius {
        nw: TAB_CORNER,
        ne: TAB_CORNER,
        sw: 0,
        se: 0,
    }
}

/// The points of a tab's top edge inside `o`: from the bottom of the
/// left corner's arc, over both rounded corners, to the bottom of the
/// right corner's arc. The sides below them are the caller's.
fn top_outline(o: Rect) -> Vec<Pos2> {
    use std::f32::consts::{FRAC_PI_2, PI};
    let r = f32::from(TAB_CORNER);
    let mut points = arc(Pos2::new(o.left() + r, o.top() + r), r, PI, 3.0 * FRAC_PI_2);
    points.extend(arc(
        Pos2::new(o.right() - r, o.top() + r),
        r,
        3.0 * FRAC_PI_2,
        2.0 * PI,
    ));
    points
}

/// Any tab's body but the active one's: a block rounded at the top that
/// stops a pixel short of the strip's bottom, so the strip's edge runs
/// on under it, with an outline open at the bottom (like the active
/// tab's) when `outline` is given. `rect` is on the pixel grid and `px`
/// is one pixel in points; the outline runs half a pixel inside, so its
/// stroke fills whole pixels.
fn inactive_tab_body(
    rect: Rect,
    fill: Color32,
    outline: Option<Color32>,
    px: f32,
) -> Vec<egui::Shape> {
    let body = Rect::from_min_max(rect.min, Pos2::new(rect.right(), rect.bottom() - px));
    let mut shapes = vec![egui::Shape::rect_filled(body, top_corners(), fill)];
    if let Some(colour) = outline {
        let o = body.shrink(px / 2.0);
        let mut points = vec![Pos2::new(o.left(), o.bottom())];
        points.extend(top_outline(o));
        points.push(Pos2::new(o.right(), o.bottom()));
        shapes.push(egui::Shape::line(points, Stroke::new(px, colour)));
    }
    shapes
}

/// The active tab's body, shaped like Chromium's: rounded at the top,
/// and flaring out at the bottom through concave quarter circles into
/// the strip's bottom edge, in the toolbar's fill so the tab and the
/// toolbar read as one surface, with a one-pixel outline that ends at
/// that edge on either side, where the strip's own line continues it.
/// Nothing is drawn along the bottom: the fill runs a pixel past it
/// into the toolbar, whose fill is the same colour, so no seam can open
/// there however the strip's height falls on the pixel grid. The flares
/// reach `TAB_CORNER` past `rect` on each side, over the neighbouring
/// tabs, so the caller paints the result after them. `rect` is on the
/// pixel grid and `px` is one pixel in points.
fn active_tab_body(rect: Rect, palette: &Palette, px: f32) -> Vec<egui::Shape> {
    use std::f32::consts::{FRAC_PI_2, PI};
    let r = f32::from(TAB_CORNER);
    let bottom = rect.bottom();
    let below = bottom + px;
    let fill = palette.toolbar;

    // Each flare's fill is a fan from the tab's bottom corner (a pixel
    // down, with the block) over the pixel row below the edge and its
    // arc: the corner sees every point of that rim, so the fan tiles
    // the region between the side, the edge and the arc.
    let mut flares = egui::Mesh::default();
    for (corner, outer, arc) in [
        (
            Pos2::new(rect.left(), below),
            Pos2::new(rect.left() - r, below),
            arc(Pos2::new(rect.left() - r, bottom - r), r, FRAC_PI_2, 0.0),
        ),
        (
            Pos2::new(rect.right(), below),
            Pos2::new(rect.right() + r, below),
            arc(Pos2::new(rect.right() + r, bottom - r), r, FRAC_PI_2, PI),
        ),
    ] {
        let base = flares.vertices.len() as u32;
        flares.colored_vertex(corner, fill);
        flares.colored_vertex(outer, fill);
        for p in &arc {
            flares.colored_vertex(*p, fill);
        }
        for i in 0..arc.len() as u32 {
            flares.add_triangle(base, base + 1 + i, base + 2 + i);
        }
    }

    // The outline, half a pixel inside the fill: up the left flare, over
    // the top, down the right flare, ending at the edge's own row.
    let o = rect.shrink(px / 2.0);
    let mut outline = arc(Pos2::new(o.left() - r, o.bottom() - r), r, FRAC_PI_2, 0.0);
    outline.extend(top_outline(o));
    outline.extend(
        arc(Pos2::new(o.right() + r, o.bottom() - r), r, FRAC_PI_2, PI)
            .into_iter()
            .rev(),
    );
    vec![
        egui::Shape::rect_filled(
            Rect::from_min_max(rect.min, Pos2::new(rect.right(), below)),
            top_corners(),
            fill,
        ),
        egui::Shape::mesh(flares),
        egui::Shape::line(outline, Stroke::new(px, palette.strip_edge)),
    ]
}

/// The accent of a swatch: the deepest shade of its family in light
/// mode, where it has to stand on white, and the pastel in dark mode,
/// where it has to stand on near-black. A swatch outside every family
/// is its own accent.
fn accent_for(color: ChromeColor, dark_mode: bool) -> Color32 {
    let shade = ChromeColor::FAMILIES
        .iter()
        .find(|family| family.contains(&color))
        .map(|family| if dark_mode { family[0] } else { family[2] })
        .unwrap_or(color);
    let [r, g, b] = shade.rgb();
    Color32::from_rgb(r, g, b)
}

/// `a` moved `t` of the way to `b`, per channel.
pub(crate) fn blend(a: Color32, b: Color32, t: f32) -> Color32 {
    let mix = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}

/// Relative luminance in 0..1, from gamma-space channels (close enough to
/// pick a text colour).
fn luminance(c: Color32) -> f32 {
    (0.2126 * f32::from(c.r()) + 0.7152 * f32::from(c.g()) + 0.0722 * f32::from(c.b())) / 255.0
}

/// Per-window chrome state that is not part of the browser model: the
/// address bar text the user may be editing, and favicon textures.
#[derive(Default)]
pub struct ChromeState {
    pub address_text: String,
    /// True while the user has edited the address bar since the last
    /// navigation; engine URL changes then leave the text alone.
    pub address_dirty: bool,
    /// Set by `Command::FocusAddressBar`; consumed by the next frame.
    pub focus_address: bool,
    shown_tab: Option<TabId>,
    shown_url: Option<Url>,
    favicons: HashMap<TabId, CachedFavicon>,
    /// The uploaded icons of the pinned extensions, by extension id.
    extension_icons: HashMap<String, CachedFavicon>,
    /// Where each pinned extension's toolbar button was in the last
    /// frame, so the window can anchor the action's popup to it.
    action_anchors: HashMap<String, Rect>,
    /// Where the extensions menu button was in the last frame: the anchor
    /// for the popup of an action opened from the menu.
    menu_anchor: Option<Rect>,
    /// The drag of tabs along the strip in progress, if any.
    tab_drag: Option<TabDrag>,
    /// Set when a drag of tabs ends off the strip; the window takes it
    /// and works out where the tabs were dropped.
    tab_drop: Option<TabDrop>,
    /// How the strip stood in the last frame, for a drop that comes from
    /// another window.
    strip_places: StripPlaces,
    /// Set when the user asks for a menu; the window shows it as a native
    /// popup (`native_menu`) once the frame is painted.
    menu_request: Option<MenuRequest>,
    /// Set when the user used the strip as a title bar; the window acts
    /// on it once the frame is painted.
    window_request: Option<WindowRequest>,
    /// The folder whose tab list is dropped down under its chip, if any.
    open_folder: Option<FolderId>,
    /// The question being asked over the page, if any.
    prompt: Option<PromptState>,
    /// The Launch Panel, while it is open (`crate::launch`).
    pub(crate) launcher: Option<crate::launch::Launcher>,
    /// The Diagnostics panel, while it is open (`crate::diagnostics`).
    pub(crate) diagnostics: Option<crate::diagnostics::DiagnosticsPanel>,
    /// The history's matches under the address bar.
    suggest: Suggest,
    /// Where the toolbar's star was in the last frame: the bookmark
    /// popover opens under it.
    star_rect: Option<Rect>,
    /// Where the buttons of the bar over an unresponsive tab were drawn
    /// this frame; `None` when no bar was drawn.
    pub unresponsive_bar: Option<UnresponsiveBar>,
    /// Where a bookmarks-bar chip whose menu asked to edit was, so the
    /// popover opens under that chip instead of the star.
    bookmark_anchor: Option<Rect>,
    /// The uploaded favicons of bookmarked sites, by host.
    site_icons: HashMap<(String, u32), CachedFavicon>,
    /// The hosts whose icon a frame wanted and `ChromeContext::site_icons`
    /// did not have, since the shell last took them: it reads them off
    /// disk (`take_site_icon_misses`).
    site_icon_misses: Vec<String>,
    /// A chip of the bookmarks bar being dragged along it: its index.
    bar_drag: Option<usize>,
    /// The find bar's field text, synced from the model when the bar
    /// opens and sent back as `Command::FindText` as it is edited.
    find_text: String,
    /// Set by `EngineAction::FocusFind`; consumed by the next frame.
    pub focus_find: bool,
    /// Whether the find bar was drawn last frame, so opening it syncs the
    /// field from the model.
    find_shown: bool,
    /// The downloads popover is open under the toolbar's button.
    pub downloads_open: bool,
    /// Where the downloads button was in the last frame.
    downloads_rect: Option<Rect>,
    /// Holds on the pointer that a frame dropped because their cause
    /// was gone, until the window asks (`take_dropped_holds`).
    dropped_holds: Vec<PointerHold>,
}

/// The address bar's suggestions: what the user typed (the field shows
/// the picked match's address instead while one is picked), the pick,
/// and whether the list was drawn last frame, so a click on a row still
/// lands after the field lost focus to it.
#[derive(Default)]
struct Suggest {
    typed: String,
    /// The page the field filled in ahead of the typing, as the Launch
    /// Panel's field does: what Enter opens while no match is picked and
    /// the field still reads as it was completed.
    completion: Option<Completion>,
    picked: Option<usize>,
    open: bool,
    /// The matches for `typed`, kept between frames.
    matches: SuggestionCache,
}

/// A [`Prompt`] being answered: the typed text, and which existing
/// folder or group was picked instead (`None` for a new one); for the
/// profile dialog, the form as edited so far (its name is `text`).
struct PromptState {
    prompt: Prompt,
    text: String,
    existing: Option<usize>,
    /// The bookmark popover's second field: the name of a new group,
    /// when `new_group`.
    extra: String,
    new_group: bool,
    form: ProfileForm,
    /// The profile dialog's avatar tab, an index into `Avatar::PALETTES`.
    avatar_tab: usize,
    /// The text field takes focus on the first frame.
    focus: bool,
    /// The icon picked in a folder's dialog.
    icon: FolderIcon,
}

impl ChromeState {
    /// The tab drag that ended since the last call, if any.
    pub fn take_tab_drop(&mut self) -> Option<TabDrop> {
        self.tab_drop.take()
    }

    /// Where tabs dropped at `point` (egui points of this window) from
    /// another window's strip would go among this window's tabs: the
    /// `index` of `Command::MoveTabsToWindow`. `None` when the point is
    /// not over the strip (the tabs then go to the end).
    pub fn strip_drop_index(&self, point: Pos2) -> Option<usize> {
        self.strip_places.drop_index(point)
    }

    /// The sites whose icon was wanted since the last call and was not
    /// among `ChromeContext::site_icons`: a field completed to one, a
    /// chip or a tile is for one. The shell looks for them on disk and
    /// draws again when it finds any.
    pub fn take_site_icon_misses(&mut self) -> Vec<String> {
        std::mem::take(&mut self.site_icon_misses)
    }

    /// The menu the user asked for since the last call, if any.
    pub fn take_menu_request(&mut self) -> Option<MenuRequest> {
        self.menu_request.take()
    }

    /// What the user asked of the native window since the last call.
    pub fn take_window_request(&mut self) -> Option<WindowRequest> {
        self.window_request.take()
    }

    /// The toolbar button of `extension`'s action, as last drawn (egui
    /// points of this window), if it is pinned.
    pub fn action_anchor(&self, extension: &str) -> Option<Rect> {
        self.action_anchors.get(extension).copied()
    }

    /// The extensions menu button, as last drawn, if the engine has
    /// extensions.
    pub fn extensions_menu_anchor(&self) -> Option<Rect> {
        self.menu_anchor
    }

    /// Ask the user `prompt`; the answer comes back as a command from
    /// [`draw`]. A prompt already open is replaced.
    pub fn open_prompt(&mut self, prompt: Prompt) {
        let text = match &prompt {
            Prompt::MoveToFolder { suggested, .. } => suggested.clone(),
            Prompt::BookmarkTabs { .. }
            | Prompt::DeleteProfile { .. }
            | Prompt::ManageProfiles { .. }
            | Prompt::DeleteBookmarkGroup { .. }
            | Prompt::QuitWithDownloads { .. }
            | Prompt::BlockSites { .. } => String::new(),
            Prompt::RenameFolder { name, .. } => name.clone(),
            Prompt::Profile { form, .. } => form.name.clone(),
            Prompt::Bookmark { title, .. } => title.clone(),
            Prompt::RenameBookmarkGroup { group } => group.clone(),
        };
        // The popover starts on the bookmark's group.
        let existing = match &prompt {
            Prompt::Bookmark { group, groups, .. } => groups.iter().position(|g| g == group),
            _ => None,
        };
        let form = match &prompt {
            Prompt::Profile { form, .. } => form.clone(),
            _ => ProfileForm::default(),
        };
        let avatar_tab = avatar_tab_for(form.avatar);
        // A new folder starts on the palette's first icon; a folder being
        // renamed on its own.
        let icon = match &prompt {
            Prompt::RenameFolder { icon, .. } => *icon,
            _ => FolderIcon::default(),
        };
        if !matches!(prompt, Prompt::Bookmark { .. }) {
            self.bookmark_anchor = None;
        }
        self.prompt = Some(PromptState {
            prompt,
            text,
            existing,
            extra: String::new(),
            new_group: false,
            form,
            avatar_tab,
            focus: true,
            icon,
        });
        self.open_folder = None;
    }

    pub fn has_prompt(&self) -> bool {
        self.prompt.is_some()
    }

    /// Open the Launch Panel (`EngineAction::ShowLauncher`): nothing is
    /// opened until the user answers it; see `crate::launch`.
    pub fn open_launcher(&mut self) {
        self.open_launcher_for(None);
    }

    /// Open the Launch Panel for a tab that is to go in `folder`
    /// (`EngineAction::ShowLauncher`'s `folder`): what the panel opens
    /// is then sent inside `Command::NewTabInFolder`.
    pub fn open_launcher_for(&mut self, folder: Option<FolderId>) {
        self.launcher = Some(crate::launch::Launcher::new(folder));
        self.open_folder = None;
    }

    pub fn has_launcher(&self) -> bool {
        self.launcher.is_some()
    }

    /// Close the Launch Panel with nothing opened, for when the tab it
    /// was asked over is closed: a panel left over another tab would
    /// read as that tab's.
    pub fn close_launcher(&mut self) {
        self.launcher = None;
    }

    /// Open the Diagnostics panel over the window
    /// (`EngineAction::ShowDiagnostics`). A folder's list is closed, as
    /// a prompt and the Launch Panel close it.
    pub fn open_diagnostics(&mut self) {
        self.diagnostics = Some(crate::diagnostics::DiagnosticsPanel::new());
        self.open_folder = None;
    }

    /// Close the Diagnostics panel.
    pub fn close_diagnostics(&mut self) {
        self.diagnostics = None;
    }

    /// Whether the Diagnostics panel is open.
    pub fn diagnostics_open(&self) -> bool {
        self.diagnostics.is_some()
    }

    /// The command's own doing: open the panel, or close it when it is
    /// open.
    pub fn toggle_diagnostics(&mut self) {
        if self.diagnostics_open() {
            self.close_diagnostics();
        } else {
            self.open_diagnostics();
        }
    }

    /// Close what the chrome has open over the page other than a
    /// question and the Diagnostics panel: the Launch Panel, a folder's
    /// list, the address suggestions, the downloads popover
    /// (`Command::ResetInput`).
    pub fn close_overlays(&mut self) {
        self.launcher = None;
        self.open_folder = None;
        self.suggest.open = false;
        self.suggest.picked = None;
        self.downloads_open = false;
    }

    /// Every state by which the chrome keeps the pointer from the page,
    /// in one list: the snapshot shows it, `popup_open` asks it, and
    /// "Reset input" empties it. A click anywhere must reach egui while
    /// one stands (to close a list, or because a prompt is modal).
    /// `egui_popup_open` is `egui::Popup::is_any_open`, which only the
    /// window can ask without holding egui's lock.
    pub fn pointer_holds(&self, egui_popup_open: bool) -> Vec<PointerHold> {
        let mut holds = Vec::new();
        if self.prompt.is_some() {
            holds.push(PointerHold::Prompt);
        }
        if self.launcher.is_some() {
            holds.push(PointerHold::Launcher);
        }
        if self.diagnostics.is_some() {
            holds.push(PointerHold::Diagnostics);
        }
        if let Some(folder) = self.open_folder {
            holds.push(PointerHold::FolderList(folder));
        }
        if self.suggest.open {
            holds.push(PointerHold::Suggestions);
        }
        if egui_popup_open {
            holds.push(PointerHold::ChromePopup);
        }
        holds
    }

    /// Something of the chrome's own keeps the pointer (see
    /// [`ChromeState::pointer_holds`]); egui's popups report themselves
    /// through `egui::Popup::is_any_open`.
    pub fn popup_open(&self) -> bool {
        !self.pointer_holds(false).is_empty()
    }

    /// The holds dropped since the last call because nothing justified
    /// them any more; the window records them.
    pub fn take_dropped_holds(&mut self) -> Vec<PointerHold> {
        std::mem::take(&mut self.dropped_holds)
    }

    /// Drop the holds whose cause is gone: a folder's list when the
    /// folder has left the window (its last tab closed, or moved away)
    /// or the window is in full screen, where no chip is drawn to close
    /// it; the address suggestions in full screen, where no address bar
    /// is drawn. Run at the top of every frame, before anything is
    /// drawn, so a hold never outlives its cause by more than a frame.
    fn drop_stale_holds(&mut self, window: &Window) {
        if let Some(folder) = self.open_folder
            && (window.fullscreen || !window.folders.iter().any(|f| f.id == folder))
        {
            self.open_folder = None;
            self.dropped_holds.push(PointerHold::FolderList(folder));
        }
        if self.suggest.open && window.fullscreen {
            self.suggest.open = false;
            self.dropped_holds.push(PointerHold::Suggestions);
        }
    }

    /// Whether something the chrome has open takes every key while it is
    /// open, focused or not: the downloads popover, the Launch Panel, the
    /// Diagnostics panel, which is worked by keys alone, and a prompt. A
    /// prompt of buttons alone gives egui no focused widget, so the shell
    /// must send it the keys itself or its Escape never arrives. A drag of
    /// tabs counts too: Escape calls it off, and no key is the page's
    /// while the pointer holds its tab.
    pub fn takes_every_key(&self) -> bool {
        self.downloads_open
            || self.has_launcher()
            || self.has_prompt()
            || self.diagnostics_open()
            || self.tab_drag.is_some()
    }

    /// Calls off a drag of tabs without dropping it, for when its release
    /// will never come: Escape, the window losing the keyboard (Alt+Tab,
    /// a modal dialog), or full screen, which has no strip to release on.
    /// The tabs stay where they were. Egui's hold is ended too, because
    /// it lives on in egui with no release: a later move would resume the
    /// drag and a later click would drop it. `stop_dragging` clears the
    /// hold and the chrome's drag together, so neither outlives the other.
    pub fn cancel_drag(&mut self, ctx: &egui::Context) {
        self.tab_drag = None;
        ctx.stop_dragging();
    }

    /// Whether a drag of tabs is on, for the report "Reset input" writes
    /// before it calls the drag off.
    pub fn dragging_tabs(&self) -> bool {
        self.tab_drag.is_some()
    }

    /// Whether a bookmark chip is being dragged on the bar, for the same
    /// report.
    pub fn dragging_bookmark(&self) -> bool {
        self.bar_drag.is_some()
    }

    /// Ends every drag the chrome has with no drop: a drag of tabs, and a
    /// bookmark chip's drag on the bar. egui's hold of the drag ends with
    /// it (`cancel_drag`). Returns whether a drag was on. Used where no
    /// release will come to the chrome as a drop: the window's heal of a
    /// release the system took, and "Reset input".
    pub fn end_drags(&mut self, ctx: &egui::Context) -> bool {
        let was_on = self.tab_drag.is_some() || self.bar_drag.is_some();
        self.cancel_drag(ctx);
        self.bar_drag = None;
        was_on
    }

    /// "Reset input": let go of everything the chrome holds the pointer
    /// or the keys with, and return the pointer holds that were let go
    /// of. Every drag is ended with no drop (`end_drags`); the Launch
    /// Panel, a folder's list, the address suggestions and the downloads
    /// popover close. A prompt stays (a question still to be answered,
    /// and Escape closes it), and so does the Diagnostics panel, which is
    /// where the reset is asked from: that is `close_overlays`' own rule.
    pub fn reset_input(&mut self, ctx: &egui::Context) -> Vec<PointerHold> {
        let let_go: Vec<PointerHold> = self
            .pointer_holds(false)
            .into_iter()
            .filter(|hold| {
                matches!(
                    hold,
                    PointerHold::Launcher | PointerHold::FolderList(_) | PointerHold::Suggestions
                )
            })
            .collect();
        self.end_drags(ctx);
        self.close_overlays();
        let_go
    }
}

/// A menu the chrome wants shown, with where to put it (egui points of
/// this window).
#[derive(Clone, Debug, PartialEq)]
pub enum MenuRequest {
    /// The "☰" window menu, below its button at the toolbar's right
    /// end.
    Window { position: Pos2 },
    /// The extensions menu, below the puzzle-piece button.
    Extensions { position: Pos2 },
    /// The Profiles menu, below the avatar button.
    Profiles { position: Pos2 },
    /// A tab's context menu, acting on `targets`, at the pointer.
    Tab { targets: Vec<TabId>, position: Pos2 },
    /// A folder's context menu, at the pointer.
    Folder { folder: FolderId, position: Pos2 },
    /// A bookmarks-bar chip's context menu, at the pointer.
    Bookmark { url: Url, position: Pos2 },
    /// A group chip's menu in the bookmarks bar: its pages, rename and
    /// delete, below the chip.
    BookmarkGroup { group: String, position: Pos2 },
    /// The bookmarks bar's "»": the bar's bookmarks from index `from`
    /// on, which did not fit, below the chip.
    BookmarkOverflow { from: usize, position: Pos2 },
}

/// A drag of tabs that ended off the strip (detached, or outside the
/// window): the tabs to move and where the pointer was when the button
/// was released, in egui points of this window (possibly outside it,
/// since the drag held the pointer).
#[derive(Clone, Debug, PartialEq)]
pub struct TabDrop {
    pub tabs: Vec<TabId>,
    /// The folder the tabs were dragged as, by its chip: they are to
    /// stay one where they go. `None` for a drag of tabs.
    pub folder: Option<FolderId>,
    pub pointer: Pos2,
    /// Where the top-left corner of a window made for these tabs goes,
    /// in the same points, for them to stay under the pointer as they
    /// were held: such a window lays its strip out as this one does.
    pub origin: Pos2,
}

/// Where the strip's tabs stood in a frame: enough to say where a drop
/// from elsewhere falls among them.
#[derive(Clone, Debug, Default, PartialEq)]
struct StripPlaces {
    /// The strip from top to foot, as a range of heights; `None` until
    /// a strip is drawn (and while the window is full screen).
    band: Option<(f32, f32)>,
    /// Each tab (or collapsed chip, standing for its tabs) by the
    /// middle of where it is drawn, with how many tabs come before it.
    places: Vec<(f32, usize)>,
    /// How many tabs the window has.
    count: usize,
}

impl StripPlaces {
    /// The gap `point` is over: before the first tab whose middle is
    /// right of it, as a drag along the strip judges it. `None` off the
    /// strip.
    fn drop_index(&self, point: Pos2) -> Option<usize> {
        let (top, bottom) = self.band?;
        if !(top..=bottom).contains(&point.y) {
            return None;
        }
        Some(
            self.places
                .iter()
                .find(|(middle, _)| *middle >= point.x)
                .map_or(self.count, |(_, before)| *before),
        )
    }
}

/// A drag of tabs along the strip: the tabs (in strip order), the tab
/// the pointer took hold of and where on it, and where the tabs would
/// land now (the index `Command::MoveTabs` takes), as the last frame
/// worked it out.
#[derive(Clone, Debug, PartialEq)]
struct TabDrag {
    tabs: Vec<TabId>,
    /// The folder being dragged by its chip, whole: `tabs` are its
    /// tabs, and it stays a folder where it lands. `None` for a drag of
    /// tabs, which take the folder of the place they land.
    folder: Option<FolderId>,
    /// What was under the pointer when the drag began: its widget is
    /// the one egui is dragging.
    held: Held,
    /// Where on the pressed tab the pointer took hold, as a share of its
    /// width. A share and not a distance: the tab may change width under
    /// the pointer (an inactive tab becomes the active one as its drag
    /// begins and grows), and the point held must stay the point held.
    grab: f32,
    /// How far under the pressed tab's top the pointer took hold.
    grab_y: f32,
    index: usize,
    /// The pointer is more than a tab's height off the strip, or out of
    /// the window: the tabs have left the row (its gap is closed) and
    /// ride with the pointer, and a drop is the shell's to place
    /// ([`TabDrop`]).
    detached: bool,
    /// Where a window made for the dragged tabs would have its corner
    /// now (see [`TabDrop::origin`]), as the last frame worked it out.
    origin: Pos2,
    /// Where the pointer last was. A frame may see it gone (it left the
    /// window, which the system reports apart from its moves) while the
    /// button is still down and the drag still on.
    pointer: Pos2,
}

impl TabDrag {
    /// The widget egui is dragging while this drag is on.
    fn source(&self) -> Id {
        match self.held {
            Held::Tab(tab) => Id::new(("tab", tab)),
            Held::Chip(folder) => Id::new(("chip", folder)),
        }
    }
}

/// What a drag took hold of: a tab, or a folder's chip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Held {
    Tab(TabId),
    Chip(FolderId),
}

/// A tab or a chip riding with the pointer in a drag.
enum Ride<'a> {
    Tab(&'a Tab),
    Chip(&'a Chip),
}

impl Ride<'_> {
    fn is(&self, held: Held) -> bool {
        match (self, held) {
            (Ride::Tab(tab), Held::Tab(id)) => tab.id == id,
            (Ride::Chip(chip), Held::Chip(folder)) => chip.folder == folder,
            _ => false,
        }
    }
}

/// An uploaded icon texture, fitted to `px` pixels (`favicon::fit`). The
/// `Arc` is a clone of the model's pixels: holding it keeps that
/// allocation alive, so pointer equality with a new icon's pixels means
/// the same icon, never a reused address.
struct CachedFavicon {
    width: u32,
    height: u32,
    rgba: Arc<[u8]>,
    px: u32,
    texture: TextureHandle,
}

/// What the chrome needs besides the window it draws.
#[derive(Clone, Copy)]
pub struct ChromeContext<'a> {
    /// The profile's chrome colour.
    pub color: ChromeColor,
    /// The product, for the profile dialog's wording.
    pub brand: &'a Brand,
    /// The current profile: its directory name, display name and avatar.
    pub profile_dir: &'a str,
    pub profile_name: &'a str,
    pub avatar: Avatar,
    /// The engine, for what the chrome may promise (Stop).
    pub engine: &'a EngineInfo,
    /// The browser-wide engine error to show in the status area, if any.
    pub engine_error: Option<&'a str>,
    /// The shell's notice (`Browser::notice`), shown in the status area
    /// as written until dismissed.
    pub notice: Option<&'a str>,
    /// The window has no system title bar, so the tab strip stands in for
    /// it: its empty space drags the window and, except on macOS, it ends
    /// in the minimize, maximize, and close controls.
    pub frameless: bool,
    /// The window is maximized (the maximize control shows "restore").
    pub maximized: bool,
    /// The extensions whose actions sit in the toolbar, in order
    /// (`Browser::pinned_extensions`). Only drawn when the engine runs
    /// extensions (`EngineInfo::extensions`).
    pub pinned: &'a [&'a Extension],
    /// Where the user has been, for the suggestions under what they type.
    pub history: &'a History,
    /// Where the browser is with updates: the "Restart to update" pill
    /// when a build is ready, the failure in the status area.
    pub update: &'a UpdateStatus,
    /// The bookmarks: the star's state, the bar, and the suggestions.
    pub bookmarks: &'a Bookmarks,
    /// Whether the bookmarks bar is drawn under the toolbar.
    pub show_bookmarks_bar: bool,
    /// The favicons of bookmarked sites the shell has on file, by host
    /// (`Bookmarks::site_key`), for the bar's chips.
    pub site_icons: &'a HashMap<String, Favicon>,
    /// The default zoom level (`Settings::page_zoom`): the zoom chip
    /// shows when the page's differs.
    pub page_zoom: u16,
    /// `Settings::tab_sleep` as it is now, for the words of the "Memory
    /// saved" chip's popup (the time set, not the time a tab waited).
    pub tab_sleep: osmena_core::TabSleep,
    /// What is being and was downloaded: the toolbar button and its
    /// popover, when the engine downloads (`EngineInfo::downloads`).
    pub downloads: &'a Downloads,
    /// The last run ended badly and left a session: offer to restore it
    /// in a bar under the toolbar.
    pub restore_offer: bool,
    /// Offer, in a bar under the toolbar, to make this browser the
    /// system's default (`Browser::offers_default_browser`).
    pub default_browser_offer: bool,
    /// What the shell fetched for the Launch Panel's tiles.
    pub launch: &'a LaunchData,
    /// The panel's widgets and what they need (`Settings::launch`).
    pub launch_settings: &'a LaunchSettings,
    /// The address bar's search engine, for the Launch Settings.
    pub search: &'a UrlTemplate,
    /// What the Diagnostics panel shows, as the shell last built it for
    /// this window (refreshed on each beat while the panel is open). `None`
    /// when the shell has no facts to give: before its first build, and once
    /// the panel is closed.
    pub diagnostics: Option<&'a osmena_core::diagnostics::DiagnosticsView>,
}

/// The buttons of the bar over a tab whose page has stopped answering.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UnresponsiveBar {
    /// The Wait button: the page is given more time.
    pub wait: Rect,
    /// The Stop button: the page's process is ended.
    pub stop: Rect,
}

/// Something the chrome asks of the native window, recorded while drawing
/// and taken by the window after the frame (see
/// [`ChromeState::take_window_request`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WindowRequest {
    /// Start moving the window with the pointer (the title bar drag).
    Drag,
    Minimize,
    /// Maximize, or restore if already maximized.
    ToggleMaximize,
    /// Show the system's window menu at this position (egui points).
    SystemMenu {
        position: Pos2,
    },
}

/// What the status area says and the command its dismiss button
/// sends: the engine's error first, then the shell's notice as
/// written, then an update that failed, then the hover status.
fn status_line(
    engine_error: Option<&str>,
    notice: Option<&str>,
    update: &UpdateStatus,
    hover: &str,
    brand: &str,
) -> (Option<String>, Option<Command>) {
    match (engine_error, notice, update) {
        (Some(error), _, _) => (
            Some(format!("Engine error: {error}")),
            Some(Command::DismissEngineError),
        ),
        (None, Some(notice), _) => (Some(notice.to_string()), Some(Command::DismissNotice)),
        (None, None, UpdateStatus::Failed(_)) => (
            Some(update.describe(brand)),
            Some(Command::DismissUpdateFailure),
        ),
        (None, None, _) if !hover.is_empty() => (Some(hover.to_string()), None),
        (None, None, _) => (None, None),
    }
}

/// Draw the chrome for `window` and return the commands it produced.
pub fn draw(
    ui: &mut Ui,
    window: &Window,
    context: &ChromeContext<'_>,
    state: &mut ChromeState,
    keymap: &Keymap,
) -> Vec<Command> {
    let ChromeContext {
        color,
        profile_name,
        avatar,
        engine,
        engine_error,
        frameless,
        maximized,
        pinned,
        history,
        update,
        bookmarks,
        show_bookmarks_bar,
        ..
    } = *context;
    // The open Diagnostics panel has the keyboard: its keys, and every
    // other key and text event of this frame, leave egui's input here,
    // before the strip, the toolbar, a bar or a question reads one.
    let panel_keys = crate::diagnostics::take_keys(ui.ctx(), state);
    let mut commands = Vec::new();
    let active = window.active_tab();
    state.drop_stale_holds(window);
    sync_address_text(state, active.id, &active.url);
    state.star_rect = None;
    state.unresponsive_bar = None;
    state
        .favicons
        .retain(|tab, _| window.index_of(*tab).is_some());
    // The pinned actions' icons, and the icon in the side panel's
    // header, whose extension need not be pinned.
    state.extension_icons.retain(|id, _| {
        pinned.iter().any(|e| e.id == *id)
            || window
                .shown_panel()
                .is_some_and(|panel| panel.extension == *id)
    });
    state.action_anchors.clear();
    theme::tint(ui.ctx(), color);
    let palette = Palette::new(color, ui.visuals().dark_mode);

    // Full screen shows the page alone; every shortcut still works, and
    // what a shortcut opens over the page is drawn here too. A question or
    // a panel that was opened and never drawn would hold the pointer and
    // every key with nothing on screen to answer.
    if window.fullscreen {
        // No strip is drawn, so no release can end a drag: it is called off
        // here, or every key would stay the drag's until full screen ends.
        state.cancel_drag(ui.ctx());
        state.strip_places = StripPlaces::default();
        commands.extend(draw_overlays(ui, window, context, state, panel_keys));
        return commands;
    }

    // The strip's fill is painted behind the panel once its rect is
    // known: a gradient, which a `Frame` cannot fill with.
    let strip_background_slot = ui.painter().add(egui::Shape::Noop);
    let strip_frame = Frame::new()
        .fill(Color32::TRANSPARENT)
        .inner_margin(Margin {
            left: 8,
            right: 8,
            top: 6,
            bottom: 0,
        });
    // Without egui's separator line: it would run under the active tab,
    // which opens into the toolbar. The strip paints its own edge, which
    // that tab interrupts.
    let strip_panel = Panel::top("tabs")
        .frame(strip_frame)
        .show_separator_line(false);
    // Where the tabs scroll, and whether any are out of sight past its
    // left and right ends: painted over once the strip's rect is known.
    let mut tabs_view: Option<(Rect, (bool, bool))> = None;
    let strip = strip_panel.show_inside(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            if frameless && cfg!(target_os = "macos") {
                // The system's traffic lights sit over the strip's left end.
                ui.add_space(TRAFFIC_LIGHTS_INSET);
            }
            // The strip's right end holds, on a frameless window (except
            // on macOS, where the system keeps its own), the window
            // controls. The tabs scroll within what is left of them, and
            // the gap between is the title bar's drag area.
            let controls = frameless && !cfg!(target_os = "macos");
            let right_width = if controls { 3.0 * CONTROL_WIDTH } else { 0.0 }
                + 2.0 * ui.spacing().item_spacing.x;
            // The "+" and, on a frameless window, the least of the drag
            // area stand outside the scrolling tabs: however many tabs
            // there are, a new one is a click away and the window can
            // be taken hold of.
            let tabs_width = tabs_room(
                ui.available_width() - right_width,
                ui.spacing().item_spacing.x,
                frameless,
            );
            // What is left is the row's: the chips take their own
            // widths from it and the tabs share the rest (`strip_row`).
            let items = window.strip_items();
            let tab_spacing = 2.0;
            let strip_tabs = StripTabs {
                palette: &palette,
                room: tabs_width,
                left: ui.cursor().left(),
            };
            let scrolled = egui::ScrollArea::horizontal()
                .max_width(tabs_width)
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = tab_spacing;
                        strip_row(ui, window, &items, &strip_tabs, state, &mut commands);
                    });
                });
            tabs_view = Some((
                scrolled.inner_rect,
                scroll_overflow(
                    scrolled.state.offset.x,
                    scrolled.inner_rect.width(),
                    scrolled.content_size.x,
                ),
            ));
            ui.add_space(PLUS_GAP);
            let plus = plus_button(ui, &palette, window).on_hover_text(hint(
                keymap,
                CommandKind::NewTab,
                "New tab",
            ));
            if plus.clicked() {
                commands.push(Command::NewTab {
                    window: window.id,
                    url: None,
                });
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                if controls {
                    if control_button(ui, &palette, ControlGlyph::Close)
                        .on_hover_text(hint(keymap, CommandKind::CloseWindow, "Close window"))
                        .clicked()
                    {
                        commands.push(Command::CloseWindow(window.id));
                    }
                    let (glyph, label) = if maximized {
                        (ControlGlyph::Restore, "Restore")
                    } else {
                        (ControlGlyph::Maximize, "Maximize")
                    };
                    if control_button(ui, &palette, glyph)
                        .on_hover_text(label)
                        .clicked()
                    {
                        state.window_request = Some(WindowRequest::ToggleMaximize);
                    }
                    if control_button(ui, &palette, ControlGlyph::Minimize)
                        .on_hover_text("Minimize")
                        .clicked()
                    {
                        state.window_request = Some(WindowRequest::Minimize);
                    }
                }
                // Whatever is left between the tabs and the buttons moves
                // the window, as a title bar would.
                let sense = if frameless {
                    Sense::click_and_drag()
                } else {
                    Sense::hover()
                };
                let (rect, response) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width().max(0.0), TAB_HEIGHT),
                    sense,
                );
                if frameless {
                    // The grip beside the "+" says where to take hold;
                    // the whole stretch moves the window all the same.
                    let grip = grip_rect(rect);
                    let over_grip = response
                        .hover_pos()
                        .is_some_and(|p| grip.expand(GRIP_PITCH).contains(p));
                    if over_grip {
                        ui.ctx().set_cursor_icon(if response.dragged() {
                            egui::CursorIcon::Grabbing
                        } else {
                            egui::CursorIcon::Grab
                        });
                    }
                    paint_grip(ui.painter(), grip, palette.text_on_strip, over_grip);
                    if response.double_clicked() {
                        state.window_request = Some(WindowRequest::ToggleMaximize);
                    } else if response.drag_started_by(egui::PointerButton::Primary) {
                        state.window_request = Some(WindowRequest::Drag);
                    } else if response.secondary_clicked() {
                        state.window_request = Some(WindowRequest::SystemMenu {
                            position: response
                                .interact_pointer_pos()
                                .unwrap_or_else(|| rect.left_bottom()),
                        });
                    }
                }
            });
        });
    });
    ui.painter().set(
        strip_background_slot,
        strip_background(
            strip.response.rect,
            &palette,
            ui.painter().pixels_per_point(),
        ),
    );
    // Tabs scrolled out of sight leave a sign: the row fades into the
    // strip at that end instead of being cut off, which says there is
    // more that way.
    if let Some((view, (more_left, more_right))) = tabs_view {
        let strip_rect = strip.response.rect;
        let edge = strip_edge_y(strip_rect.bottom(), ui.painter().pixels_per_point());
        for (more, side) in [(more_left, FadeSide::Left), (more_right, FadeSide::Right)] {
            let t = ui.ctx().animate_bool_with_time(
                Id::new(("strip-fade", window.id, side == FadeSide::Left)),
                more,
                STRIP_FADE_SECS,
            );
            if t <= 0.0 {
                continue;
            }
            let width = STRIP_FADE_WIDTH.min(view.width() / 2.0);
            let (left, right) = match side {
                FadeSide::Left => (view.left(), view.left() + width),
                FadeSide::Right => (view.right() - width, view.right()),
            };
            // Down to the strip's edge row and not over it: the edge
            // runs on under the fade.
            let area = Rect::from_min_max(
                Pos2::new(left, strip_rect.top()),
                Pos2::new(right, edge - 0.5 / ui.painter().pixels_per_point()),
            );
            ui.painter()
                .with_clip_rect(area)
                .add(egui::Shape::mesh(strip_fade(
                    area, strip_rect, &palette, side, t,
                )));
        }
    }

    let toolbar_frame = Frame::new()
        .fill(palette.toolbar)
        .inner_margin(Margin::symmetric(8, 6));
    Panel::top("toolbar")
        .frame(toolbar_frame)
        .show_inside(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if nav_button(ui, &palette, window, Icon::Back, active.can_go_back)
                    .on_hover_text(hint(keymap, CommandKind::Back, "Back"))
                    .clicked()
                {
                    commands.push(Command::Back(active.id));
                }
                if nav_button(ui, &palette, window, Icon::Forward, active.can_go_forward)
                    .on_hover_text(hint(keymap, CommandKind::Forward, "Forward"))
                    .clicked()
                {
                    commands.push(Command::Forward(active.id));
                }
                // Reload is always available (a hung load must be recoverable);
                // Stop appears beside it while loading.
                if nav_button(ui, &palette, window, Icon::Reload, true)
                    .on_hover_text(hint(keymap, CommandKind::Reload, "Reload"))
                    .clicked()
                {
                    state.address_dirty = false;
                    commands.push(Command::Reload(active.id));
                }
                if active.load == LoadState::Loading {
                    if engine.supports_stop {
                        if nav_button(ui, &palette, window, Icon::Stop, true)
                            .on_hover_text(hint(keymap, CommandKind::Stop, "Stop"))
                            .clicked()
                        {
                            commands.push(Command::Stop(active.id));
                        }
                    } else {
                        // The button shows the state but stays disabled so
                        // the UI does not promise what the engine lacks.
                        nav_button(ui, &palette, window, Icon::Stop, false).on_disabled_hover_text(
                            format!(
                                "{} (not supported by {} {})",
                                hint(keymap, CommandKind::Stop, "Stop"),
                                engine.name,
                                engine.version
                            ),
                        );
                    }
                }

                // From the right: the window menu, the profile's avatar,
                // the extensions menu, the pinned actions (in their
                // order), then the address bar takes the rest.
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let menu = menu_button(ui, &palette, window).on_hover_text("Menu");
                    if menu.clicked() {
                        state.menu_request = Some(MenuRequest::Window {
                            position: menu.rect.left_bottom(),
                        });
                    }
                    let profile = avatar_button(ui, &palette, window, color, avatar, profile_name)
                        .on_hover_text(profile_name);
                    if profile.clicked() {
                        state.menu_request = Some(MenuRequest::Profiles {
                            position: profile.rect.left_bottom(),
                        });
                    }
                    if let UpdateStatus::Ready { update: ready, .. } = update
                        && update_pill(ui, window)
                            .on_hover_text(format!(
                                "{} {} is ready. Click to restart and install it.",
                                context.brand.name, ready.id
                            ))
                            .clicked()
                    {
                        commands.push(Command::InstallUpdate);
                    }
                    state.downloads_rect = None;
                    if engine.downloads && !context.downloads.is_empty() {
                        let button = downloads_button(ui, &palette, window, context.downloads)
                            .on_hover_text(hint(keymap, CommandKind::Downloads, "Downloads"));
                        state.downloads_rect = Some(button.rect);
                        if button.clicked() {
                            state.downloads_open = !state.downloads_open;
                        }
                    }
                    if engine.extensions.is_some() {
                        let puzzle =
                            puzzle_button(ui, &palette, window).on_hover_text("Extensions");
                        state.menu_anchor = Some(puzzle.rect);
                        if puzzle.clicked() {
                            state.menu_request = Some(MenuRequest::Extensions {
                                position: puzzle.rect.left_bottom(),
                            });
                        }
                        for extension in pinned.iter().rev() {
                            if action_button(ui, state, &palette, window, extension).clicked() {
                                commands.push(Command::OpenExtensionAction {
                                    window: window.id,
                                    extension: extension.id.clone(),
                                });
                            }
                        }
                    }
                    if active.zoom != context.page_zoom {
                        let chip = zoom_chip(ui, &palette, window, active.zoom)
                            .on_hover_text("Zoom: click to change");
                        egui::Popup::menu(&chip).show(|ui| {
                            ui.horizontal(|ui| {
                                if ui
                                    .add_enabled(
                                        active.zoom > osmena_core::ZOOM_MIN,
                                        Button::new("−"),
                                    )
                                    .on_hover_text(hint(keymap, CommandKind::ZoomOut, "Zoom out"))
                                    .clicked()
                                {
                                    commands.push(Command::ZoomOut(active.id));
                                }
                                ui.label(format!("{}%", active.zoom));
                                if ui
                                    .add_enabled(
                                        active.zoom < osmena_core::ZOOM_MAX,
                                        Button::new("+"),
                                    )
                                    .on_hover_text(hint(keymap, CommandKind::ZoomIn, "Zoom in"))
                                    .clicked()
                                {
                                    commands.push(Command::ZoomIn(active.id));
                                }
                                if ui
                                    .button("Reset")
                                    .on_hover_text(hint(
                                        keymap,
                                        CommandKind::ZoomReset,
                                        "Actual size",
                                    ))
                                    .clicked()
                                {
                                    commands.push(Command::ZoomReset(active.id));
                                }
                            });
                        });
                    }
                    if active.slept && !active.deferred {
                        let said = memory_saved_text(context.tab_sleep);
                        let chip = memory_chip(ui, &palette, window)
                            .on_hover_text("This tab was asleep: click for more");
                        egui::Popup::menu(&chip).show(|ui| {
                            ui.set_max_width(260.0);
                            ui.label(said.as_str());
                            ui.label(
                                egui::RichText::new(
                                    "Its Back history and anything typed in it were not kept.",
                                )
                                .small()
                                .weak(),
                            );
                            if ui.button("Tab sleep settings…").clicked() {
                                commands.push(Command::OpenSettings);
                            }
                        });
                    }
                    if Bookmarks::bookmarkable(&active.url) {
                        let bookmarked = bookmarks.contains(&active.url);
                        let label = if bookmarked {
                            "Edit bookmark"
                        } else {
                            "Bookmark this page"
                        };
                        let star = star_button(ui, &palette, window, bookmarked)
                            .on_hover_text(hint(keymap, CommandKind::BookmarkPage, label));
                        state.star_rect = Some(star.rect);
                        if star.clicked() {
                            state.bookmark_anchor = None;
                            commands.push(Command::ToggleBookmark(active.id));
                        }
                    }
                    let address_id = Id::new(("address", window.id));
                    theme::pill_fields(ui);
                    // A filled pill at rest; the page's colour with the
                    // accent ring (the selection stroke) while it has the
                    // keyboard, like Chromium's omnibox.
                    let focused = ui.memory(|m| m.has_focus(address_id));
                    let field = ui.add_sized(
                        ui.available_size(),
                        egui::TextEdit::singleline(&mut state.address_text)
                            .id(address_id)
                            .margin(ADDRESS_MARGIN)
                            .background_color(palette.field_at(focused))
                            .hint_text("Enter address"),
                    );
                    if field.changed() {
                        state.address_dirty = true;
                    }
                    // Select the text on focus, and again on Cmd+L while
                    // already focused, so the shortcut always means
                    // "replace the address".
                    let focus_requested = state.focus_address;
                    if state.focus_address {
                        state.focus_address = false;
                        field.request_focus();
                    }
                    if field.gained_focus() || focus_requested {
                        select_all(ui, address_id, state.address_text.chars().count());
                    }
                    commands.extend(address_suggestions(
                        ui, window, history, bookmarks, state, &field, active.id,
                    ));
                    // The icon of what Enter opens (the completed page,
                    // above all), drawn once the completion is known.
                    let lead = address_lead(
                        &state.address_text,
                        state.suggest.completion.as_ref(),
                        field.has_focus() && state.address_dirty,
                        &active.url,
                    );
                    let lead_at = Pos2::new(
                        field.rect.left() + ADDRESS_LEAD_INSET + FAVICON_SIZE / 2.0,
                        field.rect.center().y,
                    );
                    paint_address_lead(ui, context, state, &lead, lead_at);
                    if field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        // The page the field completed the typing to, while
                        // the field still reads so; else a URL loads and
                        // anything else is a search.
                        let completed = state
                            .suggest
                            .completion
                            .take()
                            .filter(|c| state.address_dirty && state.address_text == c.text)
                            .map(|c| c.suggestion.url);
                        let text = state.address_text.trim();
                        if let Some(url) = completed.or_else(|| location_input_to_url(text)) {
                            state.address_dirty = false;
                            commands.push(Command::Navigate {
                                tab: active.id,
                                url,
                            });
                        } else if !text.is_empty() {
                            state.address_dirty = false;
                            commands.push(Command::Search {
                                tab: active.id,
                                query: text.to_string(),
                            });
                        }
                    }
                });
            });
        });

    // A page that stopped answering: its tab's bar offers to wait for it or
    // to stop it. The bar holds no pointer; the page under it is hung.
    if active.unresponsive {
        let frame = Frame::new()
            .fill(palette.toolbar)
            .inner_margin(Margin::symmetric(10, 6));
        Panel::top("unresponsive-bar")
            .frame(frame)
            .show_inside(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label("This page isn't responding.");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let stop = ui.button("Stop").on_hover_text("End the page's process");
                        let wait = ui.button("Wait");
                        if stop.clicked() {
                            commands.push(Command::EndUnresponsive {
                                tab: active.id,
                                stop: true,
                            });
                        }
                        if wait.clicked() {
                            commands.push(Command::EndUnresponsive {
                                tab: active.id,
                                stop: false,
                            });
                        }
                        state.unresponsive_bar = Some(UnresponsiveBar {
                            wait: wait.rect,
                            stop: stop.rect,
                        });
                    });
                });
            });
    }

    if context.restore_offer {
        let frame = Frame::new()
            .fill(palette.toolbar)
            .inner_margin(Margin::symmetric(10, 6));
        Panel::top("restore-bar")
            .frame(frame)
            .show_inside(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        "Your last session closed unexpectedly. Restore its windows and tabs?",
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Dismiss").clicked() {
                            commands.push(Command::DismissRestore);
                        }
                        if ui.button("Restore").clicked() {
                            commands.push(Command::RestoreSession(window.id));
                        }
                    });
                });
            });
    }

    if context.default_browser_offer {
        let frame = Frame::new()
            .fill(palette.toolbar)
            .inner_margin(Margin::symmetric(10, 6));
        Panel::top("default-browser-bar")
            .frame(frame)
            .show_inside(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(format!(
                        "{} isn't your default browser.",
                        context.brand.name
                    ));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Not now").clicked() {
                            commands.push(Command::DismissDefaultBrowser);
                        }
                        if ui.button("Don't ask again").clicked() {
                            commands.push(Command::NeverAskDefaultBrowser);
                        }
                        if ui.button("Make default").clicked() {
                            commands.push(Command::MakeDefaultBrowser);
                        }
                    });
                });
            });
    }

    commands.extend(find_bar(ui, window, state, keymap));
    commands.extend(draw_downloads(ui, window, context, state));

    if show_bookmarks_bar {
        let bar_frame = Frame::new().fill(palette.toolbar).inner_margin(Margin {
            left: 8,
            right: 8,
            top: 0,
            bottom: 6,
        });
        Panel::top("bookmarks-bar")
            .frame(bar_frame)
            .show_inside(ui, |ui| {
                commands.extend(bookmarks_bar(ui, window, context, &palette, state, keymap));
            });
    }

    commands.extend(draw_overlays(ui, window, context, state, panel_keys));

    // The status text floats over the bottom-left corner of the page as an
    // overlay, so showing or hiding it never resizes the page. An error
    // (the engine's, or an update that failed) stays until dismissed;
    // the hover status comes and goes.
    let (status, dismiss) = status_line(
        engine_error,
        context.notice,
        update,
        &active.status,
        context.brand.name,
    );
    if let Some(text) = status {
        // The area is never wider than the window: its text takes what the
        // dismiss button and the frame leave, and wraps.
        let screen = ui.ctx().content_rect();
        let frame = egui::Frame::popup(ui.style());
        let frame_side = f32::from(frame.inner_margin.left)
            + f32::from(frame.inner_margin.right)
            + 2.0 * frame.stroke.width;
        egui::Area::new(Id::new(("status", window.id)))
            .anchor(egui::Align2::LEFT_BOTTOM, Vec2::ZERO)
            .order(egui::Order::Foreground)
            .interactable(dismiss.is_some())
            .show(ui.ctx(), |ui| {
                frame.show(ui, |ui| {
                    let beside = if dismiss.is_some() {
                        POPUP_SMALL_ACTION + ui.spacing().item_spacing.x
                    } else {
                        0.0
                    };
                    let width = (screen.width() - frame_side - beside).max(1.0);
                    let galley = status_galley(ui, &text, width);
                    // One line sits centred beside the dismiss button, as
                    // a label did; a wrapped text keeps the button at the
                    // top of its first row.
                    let wrapped = galley.rows.len() > 1;
                    let row = |ui: &mut Ui| {
                        status_text(ui, galley, width, screen.height());
                        if let Some(dismiss) = dismiss
                            && dismiss_button(ui, window.id)
                                .on_hover_text("Dismiss")
                                .clicked()
                        {
                            commands.push(dismiss);
                        }
                    };
                    if wrapped {
                        ui.horizontal_top(row);
                    } else {
                        ui.horizontal(row);
                    }
                });
            });
    }

    commands
}

/// The colour the framebuffer is cleared to before egui paints: the panel
/// fill, in the gamma-space components egui_glow's painter expects.
/// The colour the window is cleared to before the chrome paints: the
/// toolbar fill for `color`, so nothing flashes a different shade.
pub fn background(ctx: &egui::Context, color: ChromeColor) -> [f32; 4] {
    Palette::new(color, ctx.global_style().visuals.dark_mode)
        .toolbar
        .to_normalized_gamma_f32()
}

/// What every tab of one strip is drawn with: the palette, and the
/// room the row has before it must scroll, which the tabs share
/// ([`tab_share`]).
struct StripTabs<'a> {
    palette: &'a Palette,
    room: f32,
    /// Where the row begins when it is not scrolled, from the window's
    /// left edge: where the first tab of a window stands.
    left: f32,
}

/// A tab or a chip of the row before the tabs' widths are known.
enum Entry<'a> {
    Tab(&'a Tab),
    /// A chip and how many tabs it stands for (see `RowBuilder`).
    Chip(Chip, usize),
}

/// One place in the strip's row: a tab, or a folder's chip.
enum SlotKind<'a> {
    Tab(&'a Tab),
    Chip(Chip),
}

/// A tab or chip of the row with where it sits when nothing is dragged.
struct Slot<'a> {
    kind: SlotKind<'a>,
    width: f32,
    /// The tab is one of those being dragged: it rides with the pointer
    /// and leaves no room here.
    dragged: bool,
    /// How many tabs that are not being dragged come before this slot in
    /// the window's tab order: the `Command::MoveTabs` index of a drop
    /// just before it.
    tab_index: usize,
    /// Offset from the row's left edge, with the dragged tabs taken out.
    compact: f32,
}

impl Slot<'_> {
    /// The dragged tabs' place is judged against tabs and against chips
    /// standing in for their tabs; an expanded chip is glued to the tabs
    /// that follow it and judged with them.
    fn stands_for_tabs(&self) -> bool {
        match &self.kind {
            SlotKind::Tab(_) => true,
            SlotKind::Chip(chip) => !chip.expanded,
        }
    }

    /// Where a dragged folder may land: beside a tab that is in no
    /// folder, or beside another folder's chip (before the folder, or
    /// after the collapsed one), never between a folder's tabs.
    fn stands_between_folders(&self) -> bool {
        match &self.kind {
            SlotKind::Tab(tab) => tab.folder.is_none(),
            SlotKind::Chip(_) => true,
        }
    }

    /// The key its slide is animated under.
    fn slide_id(&self) -> Id {
        match &self.kind {
            SlotKind::Tab(tab) => tab_slide_id(tab.id),
            SlotKind::Chip(chip) => chip_slide_id(chip.folder),
        }
    }
}

/// The key a tab's place in the row is animated under. A tab and a
/// folder are numbered apart, each from 1, and an id hashes as its
/// number: the kind is part of the key, or the first folder's chip and
/// the first tab would animate one value between their two places and
/// be drawn on top of each other for as long as both are in the row.
fn tab_slide_id(tab: TabId) -> Id {
    Id::new(("strip-slide", "tab", tab))
}

/// The key a folder chip's place in the row is animated under
/// (`tab_slide_id` has why it names the kind).
fn chip_slide_id(folder: FolderId) -> Id {
    Id::new(("strip-slide", "chip", folder))
}

/// The row being measured: its slots so far and where the next goes.
struct RowBuilder<'a> {
    slots: Vec<Slot<'a>>,
    spacing: f32,
    /// Offset of the next slot with the dragged tabs taken out.
    compact: f32,
    /// Tabs not being dragged, so far.
    tab_index: usize,
    /// Width of everything so far, dragged tabs included, each with its
    /// spacing.
    total: f32,
}

impl<'a> RowBuilder<'a> {
    /// A tab, dragged or not. A dragged one takes room in the total (it
    /// is drawn somewhere) but none in the compact layout.
    fn add(&mut self, kind: SlotKind<'a>, width: f32, dragged: bool) {
        self.push(kind, width, dragged, usize::from(!dragged));
    }

    /// A chip, standing for `hidden` tabs of its folder that are not
    /// drawn (none when it is expanded). `dragged` when its folder is
    /// being dragged by it.
    fn add_chip(&mut self, chip: Chip, hidden: usize, dragged: bool) {
        let width = chip.width;
        self.push(SlotKind::Chip(chip), width, dragged, hidden);
    }

    fn push(&mut self, kind: SlotKind<'a>, width: f32, dragged: bool, tabs: usize) {
        self.slots.push(Slot {
            kind,
            width,
            dragged,
            tab_index: self.tab_index,
            compact: self.compact,
        });
        self.total += width + self.spacing;
        if !dragged {
            self.compact += width + self.spacing;
        }
        self.tab_index += tabs;
    }
}

/// The row of tabs and chips, laid out by hand so each can slide: to
/// its new place after a reorder, and out of the way of tabs being
/// dragged along the row. While a drag is on, the dragged tabs ride
/// with the pointer over the rest, a gap their width opens where they
/// would land, and the drop is `Command::MoveTabs` with that place
/// (or, outside the window, a [`TabDrop`] for the application).
fn strip_row(
    ui: &mut Ui,
    window: &Window,
    items: &[StripItem],
    look: &StripTabs<'_>,
    state: &mut ChromeState,
    commands: &mut Vec<Command>,
) {
    let spacing = ui.spacing().item_spacing.x;
    let ppp = ui.painter().pixels_per_point();
    // Escape calls a drag off: the tabs slide back to where they were,
    // and the release that follows finds no drag to end. Read before
    // the tabs are drawn, since egui lets go of its own drag on the same
    // key and the tab would take that for a drop.
    if state.tab_drag.is_some() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        state.cancel_drag(ui.ctx());
    }
    if let Some(drag) = state.tab_drag.as_mut()
        && let Some(pointer) = ui.ctx().pointer_latest_pos()
    {
        drag.pointer = pointer;
    }
    let dragging: Vec<TabId> = state
        .tab_drag
        .as_ref()
        .map(|drag| drag.tabs.clone())
        .unwrap_or_default();
    let is_dragged = |id: TabId| dragging.contains(&id);
    let dragged_folder = state.tab_drag.as_ref().and_then(|drag| drag.folder);

    // What the row holds: the tabs that show, and the chips with the
    // widths their names give them.
    let mut entries: Vec<Entry<'_>> = Vec::new();
    for item in items {
        match item {
            StripItem::Tab(id) => {
                if let Some(tab) = window.tab(*id) {
                    entries.push(Entry::Tab(tab));
                }
            }
            StripItem::Folder { folder, tabs } => {
                let Some(f) = window.folder(*folder) else {
                    continue;
                };
                // A collapsed folder hides its tabs, not what they are
                // doing: the chip carries the mark for them.
                let recording = !f.expanded
                    && tabs
                        .iter()
                        .any(|id| window.tab(*id).is_some_and(|t| t.capture.any()));
                let mut chip = Chip::measure(ui, f, tabs.clone(), look.palette, window.active);
                if recording {
                    chip.recording = true;
                    chip.width += REC_DOT + REC_GAP;
                }
                let hidden = if f.expanded {
                    0
                } else {
                    tabs.iter().filter(|id| !is_dragged(**id)).count()
                };
                entries.push(Entry::Chip(chip, hidden));
                if f.expanded {
                    for id in tabs {
                        if let Some(tab) = window.tab(*id) {
                            entries.push(Entry::Tab(tab));
                        }
                    }
                }
            }
        }
    }
    // The tabs share what the chips leave, each never under its own
    // least width: the active tab keeps room for its close control, a
    // tab that is recording for its mark.
    let least = |tab: &Tab| tab_min_width(tab.id == window.active, tab.capture.any());
    let mut room = look.room;
    let mut mins: Vec<f32> = Vec::new();
    for entry in &entries {
        match entry {
            Entry::Tab(tab) => mins.push(least(tab)),
            Entry::Chip(chip, _) => room -= chip.width + spacing,
        }
    }
    let share = tab_share(room, &mins, spacing);

    // Measure: every slot's width, and its place with the dragged tabs
    // taken out.
    let mut row = RowBuilder {
        slots: Vec::new(),
        spacing,
        compact: 0.0,
        tab_index: 0,
        total: 0.0,
    };
    for entry in entries {
        match entry {
            Entry::Tab(tab) => {
                row.add(
                    SlotKind::Tab(tab),
                    share.max(least(tab)),
                    is_dragged(tab.id),
                );
            }
            Entry::Chip(chip, hidden) => {
                let dragged = dragged_folder == Some(chip.folder);
                row.add_chip(chip, hidden, dragged);
            }
        }
    }
    let RowBuilder {
        slots,
        tab_index: tab_count,
        total,
        ..
    } = row;
    let (row, _) = ui.allocate_exact_size(
        Vec2::new((total - spacing).max(0.0), TAB_HEIGHT),
        Sense::hover(),
    );

    // For a drop that comes from another window: where each tab stands,
    // the strip being everything from the top of the content down to
    // the row's foot.
    state.strip_places = StripPlaces {
        band: Some((0.0, row.bottom())),
        places: slots
            .iter()
            .filter(|slot| !slot.dragged && slot.stands_for_tabs())
            .map(|slot| (row.left() + slot.compact + slot.width / 2.0, slot.tab_index))
            .collect(),
        count: tab_count,
    };

    // Where the dragged tabs are, and where they would land: before the
    // first slot whose centre is right of their first tab's.
    // Tabs are not all one width (the active one may be wider): the
    // dragged ones take the room of their own widths.
    let dragged_width = |id: TabId| {
        slots
            .iter()
            .find(|slot| matches!(&slot.kind, SlotKind::Tab(tab) if tab.id == id))
            .map_or(share, |slot| slot.width)
    };
    // What rides with the pointer: the dragged tabs, behind their
    // folder's chip when a folder is dragged (the chip alone when the
    // folder is collapsed, as it stands in the row).
    let mut riders: Vec<(Ride<'_>, f32)> = Vec::new();
    if state.tab_drag.is_some() {
        let chip = dragged_folder.and_then(|folder| {
            slots.iter().find_map(|slot| match &slot.kind {
                SlotKind::Chip(chip) if chip.folder == folder => Some(chip),
                _ => None,
            })
        });
        if let Some(chip) = chip {
            riders.push((Ride::Chip(chip), chip.width));
        }
        if chip.is_none_or(|chip| chip.expanded) {
            for id in &dragging {
                if let Some(tab) = window.tab(*id) {
                    riders.push((Ride::Tab(tab), dragged_width(*id)));
                }
            }
        }
    }
    let block: f32 = riders.iter().map(|(_, width)| width + spacing).sum();
    let lead_width = riders.first().map_or(share, |(_, width)| *width);
    // The pointer as last seen: a frame that finds it gone (it crossed
    // the window's edge) does not end the drag, the button does.
    let pointer = state.tab_drag.as_ref().map(|drag| drag.pointer);
    let drag_at = state.tab_drag.as_ref().map(|drag| {
        // The point held on the pressed tab (or chip) stays under the
        // pointer, whatever its width has become since, with what rides
        // before it to its left.
        let before: f32 = riders
            .iter()
            .take_while(|(ride, _)| !ride.is(drag.held))
            .map(|(_, width)| width + spacing)
            .sum();
        let held_width = riders
            .iter()
            .find(|(ride, _)| ride.is(drag.held))
            .map_or(lead_width, |(_, width)| *width);
        let grab = before + drag.grab * held_width;
        (drag.pointer.x - grab, drag.pointer.y - drag.grab_y)
    });
    // The rule other browsers have: more than a tab's height above or below the
    // strip (or out of the window) the drag is detached. The row closes
    // up behind it, and it comes back by coming back.
    if let (Some(drag), Some((left, top))) = (state.tab_drag.as_mut(), drag_at) {
        let near_row =
            (row.top() - TAB_HEIGHT..=row.bottom() + TAB_HEIGHT).contains(&drag.pointer.y);
        drag.detached = !near_row || !ui.ctx().content_rect().contains(drag.pointer);
        drag.origin = Pos2::new(left - look.left, top - row.top());
    }
    let detached = state.tab_drag.as_ref().is_some_and(|drag| drag.detached);
    // Held near an end of a row with tabs out of sight there, the drag
    // scrolls the row that way, so no place is out of its reach. The
    // pointer may be still, so the frames are asked for.
    if let Some(drag) = state.tab_drag.as_ref().filter(|drag| !drag.detached) {
        let view = ui.clip_rect();
        let towards = drag_scroll(
            drag.pointer.x,
            (view.left(), view.right()),
            (row.left(), row.right()),
        );
        if towards != 0.0 {
            let dt = ui.input(|i| i.stable_dt).min(0.05);
            // egui's delta moves the content: to see what is further
            // right, the content goes left.
            ui.scroll_with_delta_animation(
                Vec2::new(-towards * DRAG_SCROLL_SPEED * dt, 0.0),
                egui::style::ScrollAnimation::none(),
            );
            ui.ctx().request_repaint();
        }
    }
    // In the row the dragged tabs keep to it; detached they go where
    // the pointer goes.
    let drag_left = drag_at.map(|(left, _)| {
        let rightmost = (row.right() - block + spacing).max(row.left());
        left.clamp(row.left(), rightmost)
    });
    let index = drag_left.filter(|_| !detached).map(|left| {
        let centre = left + lead_width / 2.0;
        slots
            .iter()
            .filter(|slot| {
                !slot.dragged
                    && if dragged_folder.is_some() {
                        slot.stands_between_folders()
                    } else {
                        slot.stands_for_tabs()
                    }
            })
            .find(|slot| row.left() + slot.compact + slot.width / 2.0 >= centre)
            .map_or(tab_count, |slot| slot.tab_index)
    });
    if let (Some(drag), Some(index)) = (state.tab_drag.as_mut(), index) {
        drag.index = index;
    }

    // The active tab (or the chip standing for it) is painted after
    // the rest: its body flares out over its neighbours' feet.
    let mut late: Vec<egui::Shape> = Vec::new();
    // An expanded folder's body goes under its chip and tabs, and is
    // known only once they are placed: its room among the shapes is
    // kept here. It reaches a margin over the row and past its end.
    let margin = hug_margin(ppp);
    let hug_painter = ui
        .painter()
        .with_clip_rect(ui.clip_rect().expand2(Vec2::splat(margin)));
    let hug_room = hug_painter.add(egui::Shape::Noop);
    let mut hugs = Hugs::default();
    // The slots that stay, each sliding to where it belongs now.
    for slot in &slots {
        if slot.dragged {
            continue;
        }
        let shifted = index.is_some_and(|index| slot.tab_index >= index);
        let target = slot.compact + if shifted { block } else { 0.0 };
        let offset = ui
            .ctx()
            .animate_value_with_time(slot.slide_id(), target, STRIP_SLIDE_SECS);
        // A tab grows to its new width (the one just selected, making
        // room for its close control) and shrinks back at the pace the
        // others slide, so its edge and its neighbour's move as one.
        let width = match &slot.kind {
            SlotKind::Tab(tab) => ui.ctx().animate_value_with_time(
                Id::new(("strip-width", tab.id)),
                slot.width,
                STRIP_SLIDE_SECS,
            ),
            SlotKind::Chip(_) => slot.width,
        };
        // On the pixel grid, so edges, outlines and icons are crisp.
        let rect = Rect::from_min_size(
            Pos2::new(row.left() + offset, row.top()),
            Vec2::new(width, TAB_HEIGHT),
        )
        .round_to_pixels(ppp);
        match &slot.kind {
            SlotKind::Tab(tab) => {
                hugs.tab(tab.folder, rect);
                strip_tab(ui, rect, window, tab, look, state, commands, &mut late);
            }
            SlotKind::Chip(chip) => {
                if chip.expanded {
                    hugs.chip(chip.folder, rect);
                }
                strip_folder(ui, rect, chip, window, state, commands, &mut late)
            }
        }
    }
    hug_painter.set(hug_room, hugs.shapes(look.palette, ppp));
    // The dragged tabs ride with the pointer, over the rest. Their slide
    // keys follow them with no delay, so on the drop they slide from
    // where they were let go to where they landed.
    if let (Some(in_row), Some((free, top))) = (drag_left, drag_at) {
        // Detached, they are drawn over everything in the window (the
        // row's own painter is cut to the strip).
        let mut over = ui.new_child(
            egui::UiBuilder::new()
                .layer_id(egui::LayerId::new(
                    egui::Order::Tooltip,
                    Id::new("tab-drag-layer"),
                ))
                .max_rect(ui.ctx().content_rect()),
        );
        over.set_clip_rect(ui.ctx().content_rect());
        let mut over_late: Vec<egui::Shape> = Vec::new();
        let (mut x, y) = if detached {
            (free, top)
        } else {
            (in_row, row.top())
        };
        let ctx = ui.ctx().clone();
        let (target, target_late) = if detached {
            (&mut over, &mut over_late)
        } else {
            (&mut *ui, &mut late)
        };
        // A folder riding by its chip keeps its body under it.
        let ride_painter = target
            .painter()
            .with_clip_rect(target.clip_rect().expand2(Vec2::splat(margin)));
        let ride_room = ride_painter.add(egui::Shape::Noop);
        let mut ride_hugs = Hugs::default();
        for (ride, width) in &riders {
            let rect = Rect::from_min_size(Pos2::new(x, y), Vec2::new(*width, TAB_HEIGHT))
                .round_to_pixels(ppp);
            match ride {
                Ride::Tab(tab) => {
                    ride_hugs.tab(tab.folder, rect);
                    ctx.animate_value_with_time(tab_slide_id(tab.id), x - row.left(), 0.0);
                    ctx.animate_value_with_time(Id::new(("strip-width", tab.id)), *width, 0.0);
                    strip_tab(
                        target,
                        rect,
                        window,
                        tab,
                        look,
                        state,
                        commands,
                        target_late,
                    );
                }
                Ride::Chip(chip) => {
                    ctx.animate_value_with_time(chip_slide_id(chip.folder), x - row.left(), 0.0);
                    if chip.expanded {
                        ride_hugs.chip(chip.folder, rect);
                    }
                    strip_folder(target, rect, chip, window, state, commands, target_late);
                }
            }
            x += width + spacing;
        }
        ride_painter.set(ride_room, ride_hugs.shapes(look.palette, ppp));
        over.painter().extend(over_late);
    }
    if !late.is_empty() {
        // The flares reach past the first and last tab's rect, and the
        // fill a pixel under the strip, where the scroll area would clip
        // them.
        let clip = ui
            .clip_rect()
            .expand2(Vec2::new(f32::from(TAB_CORNER), 1.0));
        ui.painter().with_clip_rect(clip).extend(late);
    }
    // The drag is on for as long as egui holds what was pressed: until
    // the button is released (a drop, handled by the tab or chip) or the hold
    // is lost with no release (focus went elsewhere).
    if let Some(drag) = &state.tab_drag
        && !ui.ctx().is_being_dragged(drag.source())
    {
        state.tab_drag = None;
    }

    if let (Some(drag), Some(pointer)) = (&state.tab_drag, pointer) {
        let count = drag.tabs.len();
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        // Out of the window the tabs cannot be drawn; a note at the
        // window's edge says what the pointer carries.
        if !ui.ctx().content_rect().contains(pointer) {
            egui::Area::new(Id::new("tab-drag-overlay"))
                .order(egui::Order::Tooltip)
                .fixed_pos(pointer + Vec2::new(12.0, 12.0))
                .interactable(false)
                .show(ui.ctx(), |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.label(if count == 1 {
                            "Move 1 tab".to_string()
                        } else {
                            format!("Move {count} tabs")
                        });
                    });
                });
        }
    }
}

/// Which way a drag whose pointer is at `pointer` (its x) scrolls the
/// row: 1 towards the tabs out of sight past the right end of `view`,
/// -1 towards those past its left end, 0 when the pointer is near
/// neither end or the `row` has nothing more that way. All are spans
/// from left to right, in the same coordinates.
fn drag_scroll(pointer: f32, view: (f32, f32), row: (f32, f32)) -> f32 {
    let more_left = row.0 < view.0 - 0.5;
    let more_right = row.1 > view.1 + 0.5;
    if more_right && pointer >= view.1 - DRAG_SCROLL_EDGE {
        1.0
    } else if more_left && pointer <= view.0 + DRAG_SCROLL_EDGE {
        -1.0
    } else {
        0.0
    }
}

/// One tab of the strip at `rect`, with everything a tab answers to:
/// click, Ctrl/Shift click, middle click, the close control, the context
/// menu, and dragging.
#[allow(clippy::too_many_arguments)]
fn strip_tab(
    ui: &mut Ui,
    rect: Rect,
    window: &Window,
    tab: &Tab,
    look: &StripTabs<'_>,
    state: &mut ChromeState,
    commands: &mut Vec<Command>,
    late: &mut Vec<egui::Shape>,
) {
    let is_active = tab.id == window.active;
    let is_selected = window.is_selected(tab.id);
    let px = favicon::icon_px(FAVICON_SIZE, ui.painter().pixels_per_point());
    let favicon = favicon_texture(ui, state, tab.id, tab.favicon.as_ref(), px).map(|t| t.id());
    let (response, close_clicked) = tab_widget(
        ui,
        rect,
        Id::new(("tab", tab.id)),
        look.palette,
        TabState {
            is_active,
            is_selected,
            favicon,
            loading: tab.load == LoadState::Loading && !tab.deferred,
            deferred: tab.deferred,
            recording: tab.capture.describe(),
        },
        tab.display_title(),
        late,
    );
    if close_clicked {
        commands.push(Command::CloseTab(tab.id));
    }
    // A plain click activates; Ctrl (Cmd on macOS) adds or removes; Shift
    // extends from the active tab.
    let modifiers = ui.input(|i| i.modifiers);
    if response.clicked() {
        if modifiers.shift {
            commands.push(Command::SelectTabRange(tab.id));
        } else if modifiers.command {
            commands.push(Command::ToggleTabSelection(tab.id));
        } else if !is_active || window.selected.len() > 1 {
            commands.push(Command::ActivateTab(tab.id));
        }
    }
    if response.middle_clicked() {
        commands.push(Command::CloseTab(tab.id));
    }
    // The context menu and a drag act on the whole selection when this
    // tab is part of it; otherwise on this tab alone, which becomes the
    // active one.
    let targets = if is_selected {
        window.selection()
    } else {
        vec![tab.id]
    };
    if response.secondary_clicked() {
        if !is_selected {
            commands.push(Command::ActivateTab(tab.id));
        }
        state.menu_request = Some(MenuRequest::Tab {
            targets: targets.clone(),
            position: response
                .interact_pointer_pos()
                .unwrap_or_else(|| response.rect.left_bottom()),
        });
    }
    if response.drag_started() {
        if !is_selected {
            commands.push(Command::ActivateTab(tab.id));
        }
        let pointer = response
            .interact_pointer_pos()
            .unwrap_or_else(|| rect.center());
        // The point held is where the button went down, not where the
        // pointer has got to by the time the press counts as a drag.
        let held = ui.input(|i| i.pointer.press_origin()).unwrap_or(pointer);
        let grab = if rect.width() > 0.0 {
            ((held.x - rect.left()) / rect.width()).clamp(0.0, 1.0)
        } else {
            0.5
        };
        // Where the tabs are now, among the others: the drop that would
        // change nothing, until the row works out a better one.
        let index = window
            .tabs
            .iter()
            .take_while(|t| t.id != tab.id)
            .filter(|t| !targets.contains(&t.id))
            .count();
        state.tab_drag = Some(TabDrag {
            tabs: targets,
            folder: None,
            held: Held::Tab(tab.id),
            grab,
            grab_y: (held.y - rect.top()).clamp(0.0, rect.height()),
            index,
            detached: false,
            origin: Pos2::ZERO,
            pointer,
        });
    }
    if response.drag_stopped()
        && let Some(drag) = state.tab_drag.take()
    {
        let pointer = response.interact_pointer_pos().unwrap_or(drag.pointer);
        drop_drag(state, drag, pointer, commands);
    }
}

/// A drag ended with the button let go at `pointer`: in the row the
/// tabs (or the folder) move to the gap they were over; detached, the
/// shell places them ([`TabDrop`]).
fn drop_drag(state: &mut ChromeState, drag: TabDrag, pointer: Pos2, commands: &mut Vec<Command>) {
    if drag.detached {
        state.tab_drop = Some(TabDrop {
            tabs: drag.tabs,
            folder: drag.folder,
            pointer,
            origin: drag.origin,
        });
    } else if let Some(folder) = drag.folder {
        commands.push(Command::MoveFolder {
            folder,
            index: drag.index,
        });
    } else {
        commands.push(Command::MoveTabs {
            tabs: drag.tabs,
            index: drag.index,
        });
    }
}

/// A folder's chip, measured before the row is laid out: what it says
/// and how wide it is.
struct Chip {
    folder: FolderId,
    tabs: Vec<TabId>,
    name: String,
    expanded: bool,
    icon: FolderIcon,
    /// The active tab's page shows through a collapsed chip: it takes
    /// the active tab's look.
    as_active: bool,
    text_color: Color32,
    galley: Arc<egui::Galley>,
    width: f32,
    palette: Palette,
    /// A tab hidden in the collapsed folder is using the microphone or
    /// the camera: the recording mark leads the chip.
    recording: bool,
}

impl Chip {
    fn measure(ui: &Ui, f: &Folder, tabs: Vec<TabId>, palette: &Palette, active: TabId) -> Chip {
        let as_active = tabs.contains(&active) && !f.expanded;
        let label = if f.expanded {
            truncate(&f.name, FOLDER_NAME_MAX_CHARS)
        } else {
            format!(
                "{} ({})",
                truncate(&f.name, FOLDER_NAME_MAX_CHARS),
                tabs.len()
            )
        };
        let font = egui::FontId::new(TAB_FONT_SIZE, FontFamily::Proportional);
        let text_color = palette.ink_on(if as_active {
            palette.toolbar
        } else {
            palette.tab_selected
        });
        let galley = ui.painter().layout_no_wrap(label, font, text_color);
        // Room for the folder's icon before the name.
        let width = TAB_PADDING_X + CHIP_GLYPH_WIDTH + galley.size().x + TAB_PADDING_X;
        Chip {
            folder: f.id,
            tabs,
            name: f.name.clone(),
            expanded: f.expanded,
            icon: f.icon,
            as_active,
            text_color,
            galley,
            width,
            palette: *palette,
            recording: false,
        }
    }
}

/// Room for a chip's icon before its name: the glyph and a gap.
const CHIP_GLYPH_WIDTH: f32 = icons::SIZE + 5.0;

/// How far the body of an expanded folder reaches over and past its
/// tabs, in points (a pixel at least, see `hug_margin`).
const FOLDER_HUG: f32 = 1.0;

/// `FOLDER_HUG` in whole pixels, and never less than one.
fn hug_margin(ppp: f32) -> f32 {
    (FOLDER_HUG * ppp).round().max(1.0) / ppp
}

/// Where the expanded folders of a row are as it is drawn: each chip's
/// rect grown over the rects of the tabs that follow it, so the folder
/// can be given one body behind them all.
#[derive(Default)]
struct Hugs(Vec<(FolderId, Rect)>);

impl Hugs {
    /// An expanded folder's chip was drawn at `rect`.
    fn chip(&mut self, folder: FolderId, rect: Rect) {
        self.0.push((folder, rect));
    }

    /// A tab of `folder` was drawn at `rect`. A tab whose chip is not
    /// here (it rides apart from its folder) is nobody's.
    fn tab(&mut self, folder: Option<FolderId>, rect: Rect) {
        if let Some((_, hug)) = self.0.iter_mut().find(|(f, _)| Some(*f) == folder) {
            *hug = hug.union(rect);
        }
    }

    /// The bodies: for each folder a tab's shape, in the chip's fill
    /// and outline, from the chip's left edge to a margin past its last
    /// tab and a margin over them all. Painted under the chip and the
    /// tabs, so they stand on it.
    fn shapes(&self, palette: &Palette, ppp: f32) -> egui::Shape {
        let px = 1.0 / ppp;
        let margin = hug_margin(ppp);
        egui::Shape::Vec(
            self.0
                .iter()
                .flat_map(|(_, rect)| {
                    inactive_tab_body(
                        hug_rect(*rect, margin),
                        palette.tab_selected,
                        Some(palette.tab_outline),
                        px,
                    )
                })
                .collect(),
        )
    }
}

/// The body of an expanded folder whose chip and tabs cover `covered`.
fn hug_rect(covered: Rect, margin: f32) -> Rect {
    Rect::from_min_max(
        Pos2::new(covered.left(), covered.top() - margin),
        Pos2::new(covered.right() + margin, covered.bottom()),
    )
}

/// Where the top of a galley goes for its text to sit centred on `y`.
///
/// Not `y - height / 2`: a galley's box keeps room over the capitals
/// for the accents a title may not have and stops at the descenders,
/// so centring the box hangs the words below the middle — two pixels
/// of it at the strip's size, which is plain to see beside a favicon.
/// What is centred here instead is the band from the top of a capital
/// to the baseline: the body of the words, where the eye puts a line
/// of text. Descenders hang under it, as they do on a page; counting
/// them in the band lifted every title a pixel or two above the
/// favicon's middle, since most letters never reach below the line.
///
/// The band is measured from a reference letter ([`TEXT_BAND`]), never
/// from the label itself: a title in lower case has a shorter band,
/// and measuring that would leave every tab's words at a slightly
/// different height. egui keeps laid-out text, so the reference costs
/// a cache lookup after the first one.
fn text_top_centered(painter: &egui::Painter, font: &egui::FontId, y: f32) -> f32 {
    let reference = painter.layout_no_wrap(TEXT_BAND.to_string(), font.clone(), Color32::WHITE);
    let band = reference.rows.first().and_then(|row| {
        let (mut top, mut bottom) = (f32::MAX, f32::MIN);
        for glyph in &row.glyphs {
            if glyph.uv_rect.is_nothing() {
                continue;
            }
            // The ink of a glyph, as an offset from its own baseline.
            let ink = glyph.pos.y + glyph.uv_rect.offset.y;
            top = top.min(ink);
            bottom = bottom.max(ink + glyph.uv_rect.size.y);
        }
        (top <= bottom).then_some(f32::midpoint(top, bottom))
    });
    // A font with nothing to measure leaves the box as the best guess.
    y - band.unwrap_or(reference.size().y / 2.0)
}

/// A folder's chip in the strip: its name with a disclosure glyph and,
/// collapsed, its tab count. A click drops the list of its tabs down
/// under it (another click, a click elsewhere, or Escape takes it away);
/// a right click opens the folder's menu; a drag moves the folder, the
/// chip riding with its tabs. Expanded, its tabs follow it in the strip,
/// drawn by the caller.
fn strip_folder(
    ui: &mut Ui,
    rect: Rect,
    chip: &Chip,
    window: &Window,
    state: &mut ChromeState,
    commands: &mut Vec<Command>,
    late: &mut Vec<egui::Shape>,
) {
    let Chip {
        folder,
        tabs,
        name,
        expanded,
        as_active,
        text_color,
        galley,
        ..
    } = chip;
    let (folder, expanded, as_active, text_color) = (*folder, *expanded, *as_active, *text_color);
    let palette = &chip.palette;
    let response = ui
        .interact(rect, Id::new(("chip", folder)), Sense::click_and_drag())
        .on_hover_text(if expanded {
            format!("{name}: {} tabs", tabs.len())
        } else {
            format!("{name}: click to list its tabs")
        });
    if ui.is_rect_visible(rect) {
        let ppp = ui.painter().pixels_per_point();
        let px = 1.0 / ppp;
        let mut shapes: Vec<egui::Shape> = Vec::new();
        let lit = response.hovered() || state.open_folder == Some(folder);
        if as_active {
            shapes.extend(active_tab_body(rect, palette, px));
        } else if expanded {
            // The folder's body is behind the chip already, under its
            // tabs too (`Hugs`): the chip only lights up on it.
            if lit {
                shapes.extend(inactive_tab_body(rect, palette.tab_hover, None, px));
            }
        } else {
            let fill = if lit {
                palette.tab_hover
            } else {
                palette.tab_selected
            };
            shapes.extend(inactive_tab_body(rect, fill, Some(palette.tab_outline), px));
        }
        let lead = if chip.recording {
            shapes.push(recording_dot(
                ui,
                rect.left() + TAB_PADDING_X,
                rect.center().y,
            ));
            REC_DOT + REC_GAP
        } else {
            0.0
        };
        // The folder's icon leads its name.
        shapes.push(icons::shape(
            ui.painter(),
            icons::folder_icon(chip.icon),
            Pos2::new(
                rect.left() + TAB_PADDING_X + lead + icons::SIZE / 2.0,
                rect.center().y,
            ),
            icons::SIZE,
            text_color,
        ));
        let font = egui::FontId::new(TAB_FONT_SIZE, FontFamily::Proportional);
        shapes.push(egui::Shape::galley(
            Pos2::new(
                rect.left() + TAB_PADDING_X + lead + CHIP_GLYPH_WIDTH,
                text_top_centered(ui.painter(), &font, rect.center().y),
            )
            .round_to_pixels(ppp),
            galley.clone(),
            text_color,
        ));
        if as_active {
            late.extend(shapes);
        } else {
            ui.painter().extend(shapes);
        }
    }
    if response.clicked() {
        state.open_folder = if state.open_folder == Some(folder) {
            None
        } else {
            Some(folder)
        };
    }
    if response.secondary_clicked() {
        state.open_folder = None;
        state.menu_request = Some(MenuRequest::Folder {
            folder,
            position: response
                .interact_pointer_pos()
                .unwrap_or_else(|| rect.left_bottom()),
        });
    }
    if response.drag_started() {
        state.open_folder = None;
        let pointer = response
            .interact_pointer_pos()
            .unwrap_or_else(|| rect.center());
        let held = ui.input(|i| i.pointer.press_origin()).unwrap_or(pointer);
        let grab = if rect.width() > 0.0 {
            ((held.x - rect.left()) / rect.width()).clamp(0.0, 1.0)
        } else {
            0.5
        };
        // Where the folder is now, among the tabs that are not its own.
        let index = window
            .tabs
            .iter()
            .take_while(|t| t.folder != Some(folder))
            .count();
        state.tab_drag = Some(TabDrag {
            tabs: tabs.clone(),
            folder: Some(folder),
            held: Held::Chip(folder),
            grab,
            grab_y: (held.y - rect.top()).clamp(0.0, rect.height()),
            index,
            detached: false,
            origin: Pos2::ZERO,
            pointer,
        });
    }
    if response.drag_stopped()
        && let Some(drag) = state.tab_drag.take()
    {
        let pointer = response.interact_pointer_pos().unwrap_or(drag.pointer);
        drop_drag(state, drag, pointer, commands);
    }
    if state.open_folder != Some(folder) {
        return;
    }
    // The list of the folder's tabs, under the chip.
    let area = egui::Area::new(Id::new(("folder-list", folder)))
        .order(egui::Order::Foreground)
        .fixed_pos(rect.left_bottom())
        .show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_min_width(180.0);
                for id in tabs {
                    let Some(tab) = window.tab(*id) else {
                        continue;
                    };
                    let px = favicon::icon_px(FAVICON_SIZE, ui.painter().pixels_per_point());
                    let favicon = favicon_texture(ui, state, tab.id, tab.favicon.as_ref(), px)
                        .map(|t| t.id());
                    let title = truncate(tab.display_title(), FOLDER_LIST_TITLE_MAX_CHARS);
                    let row = ui.horizontal(|ui| {
                        if let Some(texture) = favicon {
                            ui.add(
                                egui::Image::new((texture, Vec2::splat(FAVICON_SIZE)))
                                    .fit_to_exact_size(Vec2::splat(FAVICON_SIZE)),
                            );
                        }
                        ui.selectable_label(tab.id == window.active, title)
                    });
                    if row.inner.clicked() {
                        commands.push(Command::ActivateTab(tab.id));
                        state.open_folder = None;
                    }
                }
            });
        });
    let clicked_elsewhere = ui.input(|i| {
        i.pointer.any_pressed()
            && i.pointer
                .interact_pos()
                .is_some_and(|pos| !area.response.rect.contains(pos) && !rect.contains(pos))
    });
    if clicked_elsewhere || ui.input(|i| i.key_pressed(Key::Escape)) {
        state.open_folder = None;
    }
}

/// The history's matches for what is typed in the address bar, dropped
/// down under it while the field has focus and the text is the user's
/// (not the page's address). Up and Down put a match's address in the
/// field, so Enter loads it; a click on a match loads it at once.
#[allow(clippy::too_many_arguments)]
fn address_suggestions(
    ui: &mut Ui,
    window: &Window,
    history: &History,
    bookmarks: &Bookmarks,
    state: &mut ChromeState,
    field: &egui::Response,
    tab: TabId,
) -> Vec<Command> {
    let mut commands = Vec::new();
    if field.changed() {
        state.suggest.typed = state.address_text.clone();
        state.suggest.picked = None;
        // The field completes ahead of the typist, as the Launch
        // Panel's does: a page of the most visited site that starts with
        // the typing, the rest of it selected so the next character
        // replaces it. A deletion never completes, and a typing that is
        // an address already is finished within its host at most.
        let deleting = ui.input(|i| {
            i.key_pressed(Key::Backspace)
                || i.key_pressed(Key::Delete)
                || i.events.iter().any(|e| matches!(e, egui::Event::Cut))
        });
        state.suggest.completion = if deleting {
            None
        } else {
            completion(
                history,
                bookmarks,
                &state.suggest.typed,
                location_input_to_url(&state.suggest.typed).is_some(),
            )
        };
        if let Some(c) = &state.suggest.completion {
            state.address_text = c.text.clone();
            select_completion(ui, field.id, &state.suggest);
        }
    }
    let typing = field.has_focus() && state.address_dirty && !state.address_text.trim().is_empty();
    if !typing && !state.suggest.open {
        return commands;
    }
    // The completed page heads the list; the matches follow it.
    let head = state
        .suggest
        .completion
        .as_ref()
        .map(|c| c.suggestion.clone());
    let mut matches = state
        .suggest
        .matches
        .suggestions(history, bookmarks, &state.suggest.typed)
        .to_vec();
    if let Some(head) = &head {
        matches.retain(|m| m.url != head.url);
    }
    if matches.is_empty() && head.is_none() {
        state.suggest.open = false;
        return commands;
    }
    if typing && !matches.is_empty() {
        let (down, up) = ui.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::NONE, Key::ArrowDown),
                i.consume_key(egui::Modifiers::NONE, Key::ArrowUp),
            )
        });
        if down || up {
            state.suggest.picked = step_pick(state.suggest.picked, matches.len(), down);
            match (state.suggest.picked, &state.suggest.completion) {
                (Some(i), _) => {
                    state.address_text = matches[i].url.to_string();
                    caret_to_end(ui, field.id, state.address_text.chars().count());
                }
                (None, Some(c)) => {
                    state.address_text = c.text.clone();
                    select_completion(ui, field.id, &state.suggest);
                }
                (None, None) => {
                    state.address_text = state.suggest.typed.clone();
                    caret_to_end(ui, field.id, state.address_text.chars().count());
                }
            }
        }
    }
    let mut clicked = false;
    let picked = state.suggest.picked;
    egui::Area::new(Id::new(("address-suggestions", window.id)))
        .order(egui::Order::Foreground)
        .fixed_pos(field.rect.left_bottom() + Vec2::new(0.0, 2.0))
        .show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_width(field.rect.width() - 16.0);
                if let Some(head) = &head
                    && suggestion_row(ui, head, picked.is_none()).clicked()
                {
                    commands.push(Command::Navigate {
                        tab,
                        url: head.url.clone(),
                    });
                    clicked = true;
                }
                for (i, entry) in matches.iter().enumerate() {
                    if suggestion_row(ui, entry, picked == Some(i)).clicked() {
                        commands.push(Command::Navigate {
                            tab,
                            url: entry.url.clone(),
                        });
                        clicked = true;
                    }
                }
            });
        });
    if clicked {
        state.address_dirty = false;
        state.suggest.completion = None;
    }
    state.suggest.open = typing && !clicked;
    commands
}

/// Select the completed rest of the address in the address bar, after
/// the typing, so the next character replaces it.
fn select_completion(ui: &Ui, id: Id, suggest: &Suggest) {
    if let Some(c) = &suggest.completion {
        select_range(
            ui,
            id,
            suggest.typed.chars().count(),
            c.text.chars().count(),
        );
    }
}

/// The pick after an arrow key over `count` matches: Down from nothing
/// picks the first and stops at the last; Up from the first picks
/// nothing again (what the user typed).
pub(crate) fn step_pick(picked: Option<usize>, count: usize, down: bool) -> Option<usize> {
    match (picked, down) {
        (None, true) => Some(0),
        (Some(i), true) => Some((i + 1).min(count.saturating_sub(1))),
        (None, false) => None,
        (Some(0), false) => None,
        (Some(i), false) => Some(i - 1),
    }
}

/// One suggestion as a row the width of its list: a star for a bookmark
/// (a dot for a page from the history), its title (or address,
/// untitled) with the address after it, small; filled when picked or
/// hovered. Returns the row's response (click).
pub(crate) fn suggestion_row(ui: &mut Ui, entry: &Suggestion, picked: bool) -> egui::Response {
    let title = entry.display_title();
    let (body, small) = (
        TextStyle::Body.resolve(ui.style()),
        TextStyle::Small.resolve(ui.style()),
    );
    let (text_color, weak) = (ui.visuals().text_color(), ui.visuals().weak_text_color());
    let width = ui.available_width();
    let row_height = ui.fonts_mut(|f| f.row_height(&body)) + 2.0 * SUGGESTION_PADDING;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, row_height), Sense::click());
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let mut job = egui::text::LayoutJob::default();
    job.append(
        &truncate(title, SUGGESTION_TITLE_MAX_CHARS),
        0.0,
        egui::TextFormat {
            font_id: body,
            color: text_color,
            ..Default::default()
        },
    );
    job.append(
        &format!(
            "  {}",
            truncate(entry.url.as_str(), SUGGESTION_URL_MAX_CHARS)
        ),
        0.0,
        egui::TextFormat {
            font_id: small,
            color: weak,
            ..Default::default()
        },
    );
    let text_left = rect.left() + SUGGESTION_PADDING + SUGGESTION_ICON + SUGGESTION_PADDING;
    job.wrap =
        egui::text::TextWrapping::truncate_at_width(rect.right() - SUGGESTION_PADDING - text_left);
    let galley = ui.painter().layout_job(job);
    let painter = ui.painter();
    if picked {
        painter.rect_filled(rect, 4.0, ui.visuals().selection.bg_fill);
    } else if response.hovered() {
        painter.rect_filled(rect, 4.0, ui.visuals().widgets.hovered.bg_fill);
    }
    let icon_center = Pos2::new(
        rect.left() + SUGGESTION_PADDING + SUGGESTION_ICON / 2.0,
        rect.center().y,
    );
    match entry.source {
        SuggestionSource::Bookmark => icons::paint(
            painter,
            Icon::StarFilled,
            icon_center,
            icons::SIZE,
            text_color,
        ),
        SuggestionSource::History => {
            painter.circle_stroke(
                icon_center,
                SUGGESTION_ICON / 4.0,
                Stroke::new(1.2_f32, weak),
            );
        }
    }
    painter.galley(
        Pos2::new(text_left, rect.center().y - galley.size().y / 2.0),
        galley,
        text_color,
    );
    response
}

/// What the chrome draws over the whole window, with or without a strip
/// and a toolbar: a question, the Launch Panel, the Diagnostics panel.
/// `panel_keys` are the open Diagnostics panel's, taken out of the frame's
/// input at the top of `draw`.
fn draw_overlays(
    ui: &mut Ui,
    window: &Window,
    context: &ChromeContext<'_>,
    state: &mut ChromeState,
    panel_keys: Vec<crate::diagnostics::PanelKey>,
) -> Vec<Command> {
    let mut commands = draw_prompt(ui, window, context, state);
    commands.extend(crate::launch::draw_launch_panel(ui, window, context, state));
    commands.extend(crate::diagnostics::draw_panel(
        ui, window, context, state, panel_keys,
    ));
    commands
}

/// The question the chrome is asking, as a small window over the page:
/// a text field (and, when there is something to choose from, a choice
/// of the existing folders or groups), OK and Cancel. Enter answers,
/// Escape cancels. The profile dialogs are drawn by
/// [`draw_profile_prompt`] and [`draw_delete_profile_prompt`]. Returns
/// the command the answer is.
fn draw_prompt(
    ui: &mut Ui,
    window: &Window,
    context: &ChromeContext<'_>,
    state: &mut ChromeState,
) -> Vec<Command> {
    match state.prompt.as_ref().map(|p| &p.prompt) {
        None => return Vec::new(),
        Some(Prompt::Profile { .. }) => return draw_profile_prompt(ui, window, context, state),
        Some(Prompt::DeleteProfile { .. }) => return draw_delete_profile_prompt(ui, state),
        Some(Prompt::ManageProfiles { .. }) => {
            return draw_manage_profiles_prompt(ui, window, context, state);
        }
        Some(Prompt::Bookmark { .. }) => return draw_bookmark_prompt(ui, state),
        Some(Prompt::DeleteBookmarkGroup { .. }) => return draw_delete_group_prompt(ui, state),
        Some(Prompt::QuitWithDownloads { .. }) => return draw_quit_prompt(ui, state),
        Some(Prompt::BlockSites { .. }) => return draw_block_sites_prompt(ui, state),
        Some(_) => {}
    }
    let Some(prompt) = state.prompt.as_mut() else {
        return Vec::new();
    };
    let (title, field_label, existing_label, existing): (&str, &str, &str, Vec<String>) =
        match &prompt.prompt {
            Prompt::MoveToFolder { folders, .. } => (
                "Move to folder",
                "New folder",
                "Or an existing folder",
                folders.iter().map(|(_, name)| name.clone()).collect(),
            ),
            Prompt::BookmarkTabs { groups, .. } => (
                "Bookmark all selected",
                "New bookmark group",
                "Or an existing group",
                groups.clone(),
            ),
            Prompt::RenameFolder { .. } => ("Rename folder", "Name", "", Vec::new()),
            Prompt::RenameBookmarkGroup { .. } => ("Rename group", "Name", "", Vec::new()),
            Prompt::Profile { .. }
            | Prompt::DeleteProfile { .. }
            | Prompt::ManageProfiles { .. }
            | Prompt::Bookmark { .. }
            | Prompt::DeleteBookmarkGroup { .. }
            | Prompt::QuitWithDownloads { .. }
            | Prompt::BlockSites { .. } => return Vec::new(),
        };
    let folder_icons = matches!(
        prompt.prompt,
        Prompt::MoveToFolder { .. } | Prompt::RenameFolder { .. }
    );
    let mut answered = false;
    let mut cancelled = false;
    egui::Window::new(title)
        .id(Id::new("chrome-prompt"))
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_TOP, Vec2::new(0.0, 80.0))
        .show(ui.ctx(), |ui| {
            ui.set_min_width(320.0);
            ui.label(field_label);
            let field = ui.add(
                egui::TextEdit::singleline(&mut prompt.text)
                    .margin(theme::INPUT_MARGIN)
                    .desired_width(f32::INFINITY),
            );
            if prompt.focus {
                prompt.focus = false;
                field.request_focus();
                select_all(ui, field.id, prompt.text.chars().count());
            }
            if field.changed() {
                prompt.existing = None;
            }
            if field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                answered = true;
            }
            if folder_icons {
                ui.add_space(6.0);
                ui.label("Icon");
                // An existing folder keeps the icon it has.
                if folder_icon_palette(ui, &mut prompt.icon, prompt.existing.is_none()) {
                    // The keyboard goes back to the name, so Enter
                    // still answers after a pick.
                    let name = field.id;
                    ui.memory_mut(|m| m.request_focus(name));
                }
            }
            if !existing.is_empty() {
                ui.add_space(6.0);
                ui.label(existing_label);
                let current = prompt
                    .existing
                    .and_then(|i| existing.get(i))
                    .cloned()
                    .unwrap_or_else(|| "(new)".to_string());
                egui::ComboBox::from_id_salt("prompt-existing")
                    .selected_text(current)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(prompt.existing.is_none(), "(new)")
                            .clicked()
                        {
                            prompt.existing = None;
                        }
                        for (i, name) in existing.iter().enumerate() {
                            if ui
                                .selectable_label(prompt.existing == Some(i), name)
                                .clicked()
                            {
                                prompt.existing = Some(i);
                            }
                        }
                    });
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let can_answer = prompt.existing.is_some() || !prompt.text.trim().is_empty();
                if ui.add_enabled(can_answer, Button::new("OK")).clicked() {
                    answered = true;
                }
                if ui.button("Cancel").clicked() {
                    cancelled = true;
                }
            });
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                cancelled = true;
            }
        });
    if cancelled {
        state.prompt = None;
        return Vec::new();
    }
    if !answered {
        return Vec::new();
    }
    let Some(PromptState {
        prompt,
        text,
        existing: chosen,
        icon: picked,
        ..
    }) = state.prompt.take()
    else {
        return Vec::new();
    };
    let name = text.trim().to_string();
    match prompt {
        Prompt::MoveToFolder { tabs, folders, .. } => {
            let folder = match chosen.and_then(|i| folders.get(i)) {
                Some((id, _)) => FolderTarget::Existing(*id),
                None if name.is_empty() => return Vec::new(),
                None => FolderTarget::New { name, icon: picked },
            };
            vec![Command::MoveTabsToFolder { tabs, folder }]
        }
        Prompt::BookmarkTabs { tabs, groups } => {
            let group = match chosen.and_then(|i| groups.get(i)) {
                Some(group) => group.clone(),
                None if name.is_empty() => return Vec::new(),
                None => name,
            };
            vec![Command::BookmarkTabs { tabs, group }]
        }
        Prompt::RenameFolder { folder, icon, .. } => {
            if name.is_empty() {
                return Vec::new();
            }
            let mut commands = vec![Command::RenameFolder { folder, name }];
            if picked != icon {
                commands.push(Command::SetFolderIcon {
                    folder,
                    icon: picked,
                });
            }
            commands
        }
        Prompt::RenameBookmarkGroup { group } => {
            if name.is_empty() {
                return Vec::new();
            }
            vec![Command::RenameBookmarkGroup { group, name }]
        }
        Prompt::Profile { .. }
        | Prompt::DeleteProfile { .. }
        | Prompt::ManageProfiles { .. }
        | Prompt::Bookmark { .. }
        | Prompt::DeleteBookmarkGroup { .. }
        | Prompt::QuitWithDownloads { .. }
        | Prompt::BlockSites { .. } => Vec::new(),
    }
}

/// The side of a cell of the folder dialog's icon palette.
const FOLDER_ICON_CELL: f32 = 30.0;

/// The widget id of `icon`'s cell in the folder dialog's palette.
fn folder_icon_id(icon: FolderIcon) -> Id {
    Id::new(("folder-icon", icon))
}

/// The palette of a folder's dialog: every `FolderIcon`, in rows of
/// `FolderIcon::COLUMNS`, the picked one ringed in the accent. A click
/// picks. Faded and inert when `enabled` is false (the tabs are going
/// to a folder that has its icon). Says whether one was picked.
fn folder_icon_palette(ui: &mut Ui, picked: &mut FolderIcon, enabled: bool) -> bool {
    let mut clicked = false;
    let text = ui.visuals().text_color();
    let ring = ui.visuals().selection.stroke.color;
    let wash = ui.visuals().selection.bg_fill;
    let hover = ui.visuals().widgets.hovered.bg_fill;
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    for row in FolderIcon::ALL.chunks(FolderIcon::COLUMNS) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for &icon in row {
                let (rect, _) =
                    ui.allocate_exact_size(Vec2::splat(FOLDER_ICON_CELL), Sense::hover());
                let response = ui
                    .interact(rect, folder_icon_id(icon), sense)
                    .on_hover_text(icon.label());
                if response.clicked() {
                    *picked = icon;
                    clicked = true;
                }
                if !ui.is_rect_visible(rect) {
                    continue;
                }
                let chosen = *picked == icon;
                let cell = rect.shrink(1.0);
                if chosen && enabled {
                    ui.painter().rect_filled(cell, theme::CORNER, wash);
                    ui.painter().rect_stroke(
                        cell,
                        theme::CORNER,
                        Stroke::new(1.5_f32, ring),
                        egui::StrokeKind::Inside,
                    );
                } else if enabled && response.hovered() {
                    ui.painter().rect_filled(cell, theme::CORNER, hover);
                }
                let ink = if enabled { text } else { faded(text, 72) };
                icons::paint(
                    ui.painter(),
                    icons::folder_icon(icon),
                    rect.center(),
                    icons::SIZE,
                    ink,
                );
            }
        });
    }
    clicked
}

/// The find bar, a pill at the top right of the page while
/// `Window::find` is open: the text, the count ("3 of 41", "No
/// matches"), previous and next, a match-case switch, and ×. Enter
/// steps forward (Shift+Enter back), Escape closes; the field has the
/// keyboard, so F3 is handled here too.
fn find_bar(
    ui: &mut Ui,
    window: &Window,
    state: &mut ChromeState,
    keymap: &Keymap,
) -> Vec<Command> {
    let Some(find) = &window.find else {
        state.find_shown = false;
        return Vec::new();
    };
    let mut commands = Vec::new();
    if !state.find_shown || state.focus_find {
        state.find_text = find.text.clone();
    }
    state.find_shown = true;
    let ctx = ui.ctx().clone();
    // The page area left after the panels above it.
    let page = ui.available_rect_before_wrap();
    let id = Id::new(("find-bar", window.id));
    let field_id = Id::new(("find-field", window.id));
    egui::Area::new(id)
        .order(egui::Order::Foreground)
        .fixed_pos(Pos2::new(page.right(), page.top() + FIND_BAR_INSET / 2.0))
        .pivot(Align2::RIGHT_TOP)
        .show(&ctx, |ui| {
            // Pivoted on its right edge, inset from the page's.
            ui.add_space(0.0);
            Frame::popup(ui.style())
                .corner_radius(theme::PILL)
                .inner_margin(Margin::symmetric(8, 5))
                .outer_margin(Margin {
                    left: 0,
                    right: FIND_BAR_INSET as i8,
                    top: 0,
                    bottom: 0,
                })
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        theme::pill_fields(ui);
                        let field = ui.add(
                            egui::TextEdit::singleline(&mut state.find_text)
                                .id(field_id)
                                .margin(theme::INPUT_MARGIN)
                                .hint_text("Find in page")
                                .desired_width(FIND_FIELD_WIDTH),
                        );
                        if state.focus_find {
                            state.focus_find = false;
                            field.request_focus();
                            select_all(ui, field_id, state.find_text.chars().count());
                        }
                        if field.changed() {
                            commands.push(Command::FindText {
                                window: window.id,
                                text: state.find_text.clone(),
                                match_case: find.match_case,
                            });
                        }
                        let count = if find.text.is_empty() {
                            String::new()
                        } else if find.total == 0 {
                            "No matches".to_string()
                        } else {
                            format!("{} of {}", find.current.max(1), find.total)
                        };
                        let weak = ui.visuals().weak_text_color();
                        let count_width = ui
                            .painter()
                            .layout_no_wrap(
                                "No matches".to_string(),
                                TextStyle::Small.resolve(ui.style()),
                                weak,
                            )
                            .size()
                            .x;
                        ui.add_sized(
                            Vec2::new(count_width, ACTION_SIZE),
                            egui::Label::new(RichText::new(count).small().color(weak)),
                        );
                        let stepping = !find.text.is_empty() && find.total > 0;
                        if popup_glyph_button(ui, Icon::ChevronUp, POPUP_ACTION, stepping)
                            .on_hover_text(hint(keymap, CommandKind::FindPrevious, "Previous"))
                            .clicked()
                        {
                            commands.push(Command::FindPrevious(window.id));
                        }
                        if popup_glyph_button(ui, Icon::ChevronDown, POPUP_ACTION, stepping)
                            .on_hover_text(hint(keymap, CommandKind::FindNext, "Next"))
                            .clicked()
                        {
                            commands.push(Command::FindNext(window.id));
                        }
                        if ui
                            .selectable_label(find.match_case, "Aa")
                            .on_hover_text("Match case")
                            .clicked()
                        {
                            commands.push(Command::FindText {
                                window: window.id,
                                text: state.find_text.clone(),
                                match_case: !find.match_case,
                            });
                        }
                        if popup_glyph_button(ui, Icon::Close, POPUP_ACTION, true)
                            .on_hover_text("Close (Esc)")
                            .clicked()
                        {
                            commands.push(Command::CloseFind(window.id));
                        }
                        // Keys while the field has them.
                        if field.has_focus() || field.lost_focus() {
                            let (enter, shift, escape, f3) = ui.input(|i| {
                                (
                                    i.key_pressed(Key::Enter),
                                    i.modifiers.shift,
                                    i.key_pressed(Key::Escape),
                                    i.key_pressed(Key::F3),
                                )
                            });
                            if escape {
                                commands.push(Command::CloseFind(window.id));
                            } else if (enter || f3) && stepping {
                                commands.push(if shift {
                                    Command::FindPrevious(window.id)
                                } else {
                                    Command::FindNext(window.id)
                                });
                                // Enter blurs an egui field; the bar keeps
                                // the keyboard.
                                field.request_focus();
                            }
                        }
                    });
                });
        });
    commands
}

/// The bookmark popover, under the toolbar's star (or the chip whose
/// menu asked for it): "Bookmark added" or "Edit bookmark", the name,
/// the group (one of the existing ones, or a new one by name), Remove
/// and Done. Enter, Escape, Done, and a click outside all keep the
/// bookmark with what the fields say; Remove forgets it.
fn draw_bookmark_prompt(ui: &mut Ui, state: &mut ChromeState) -> Vec<Command> {
    let anchor = state.bookmark_anchor.or(state.star_rect);
    let Some(prompt) = state.prompt.as_mut() else {
        return Vec::new();
    };
    let Prompt::Bookmark {
        url, groups, added, ..
    } = &prompt.prompt
    else {
        return Vec::new();
    };
    let ctx = ui.ctx().clone();
    // Whether the group list is dropped down as this frame's input
    // arrives: it reaches past the popover's edge, and a press on one
    // of its rows is the list's. Asked here and never inside a closure
    // handed to `Context::input`: that closure runs with the context
    // locked, `Popup::is_any_open` waits for the same lock, and the frame
    // would never end.
    let list_open = egui::Popup::is_any_open(&ctx);
    let content = ctx.content_rect();
    let position = match anchor {
        Some(rect) => Pos2::new(
            (rect.right() - BOOKMARK_POPOVER_WIDTH).max(content.left() + 8.0),
            rect.bottom() + 6.0,
        ),
        None => Pos2::new(
            content.center().x - BOOKMARK_POPOVER_WIDTH / 2.0,
            content.top() + 80.0,
        ),
    };
    let heading = if *added {
        "Bookmark added"
    } else {
        "Edit bookmark"
    };
    let mut done = false;
    let mut removed = false;
    let shown = egui::Window::new(heading)
        .id(Id::new("chrome-prompt"))
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .fixed_pos(position)
        .default_width(BOOKMARK_POPOVER_WIDTH)
        .show(&ctx, |ui| {
            ui.set_min_width(BOOKMARK_POPOVER_WIDTH - 24.0);
            ui.set_max_width(BOOKMARK_POPOVER_WIDTH - 24.0);
            ui.label(RichText::new(heading).family(FontFamily::Name(theme::MEDIUM.into())));
            ui.add_space(8.0);
            egui::Grid::new("bookmark-popover")
                .num_columns(2)
                .spacing([10.0, 8.0])
                .show(ui, |ui| {
                    ui.label("Name");
                    let field = ui.add(
                        egui::TextEdit::singleline(&mut prompt.text)
                            .margin(theme::INPUT_MARGIN)
                            .desired_width(f32::INFINITY),
                    );
                    if prompt.focus {
                        prompt.focus = false;
                        field.request_focus();
                        select_all(ui, field.id, prompt.text.chars().count());
                    }
                    if field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        done = true;
                    }
                    ui.end_row();

                    ui.label("Group");
                    let current = if prompt.new_group {
                        "New group…".to_string()
                    } else {
                        prompt
                            .existing
                            .and_then(|i| groups.get(i))
                            .cloned()
                            .unwrap_or_else(|| Bookmarks::BAR.to_string())
                    };
                    egui::ComboBox::from_id_salt("bookmark-group")
                        .selected_text(current)
                        .width(ui.available_width())
                        .show_ui(ui, |ui| {
                            for (i, name) in groups.iter().enumerate() {
                                let picked = !prompt.new_group && prompt.existing == Some(i);
                                if ui.selectable_label(picked, name).clicked() {
                                    prompt.existing = Some(i);
                                    prompt.new_group = false;
                                }
                            }
                            if !groups.iter().any(|g| g == Bookmarks::BAR)
                                && ui
                                    .selectable_label(
                                        !prompt.new_group && prompt.existing.is_none(),
                                        Bookmarks::BAR,
                                    )
                                    .clicked()
                            {
                                prompt.existing = None;
                                prompt.new_group = false;
                            }
                            ui.separator();
                            if ui
                                .selectable_label(prompt.new_group, "New group…")
                                .clicked()
                            {
                                prompt.new_group = true;
                            }
                        });
                    ui.end_row();

                    if prompt.new_group {
                        ui.label("");
                        let field = ui.add(
                            egui::TextEdit::singleline(&mut prompt.extra)
                                .margin(theme::INPUT_MARGIN)
                                .hint_text("Group name")
                                .desired_width(f32::INFINITY),
                        );
                        if prompt.extra.is_empty() && !field.has_focus() && field.changed() {
                            field.request_focus();
                        }
                        if field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                            done = true;
                        }
                        ui.end_row();
                    }
                });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let danger = ui.visuals().error_fg_color;
                if ui
                    .add(Button::new(RichText::new("Remove").color(danger)))
                    .clicked()
                {
                    removed = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Done").clicked() {
                        done = true;
                    }
                });
            });
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                done = true;
            }
        });
    let pressed_outside = !list_open
        && ctx.input(|i| {
            i.pointer.any_pressed()
                && i.pointer
                    .interact_pos()
                    .is_some_and(|p| !shown.as_ref().is_some_and(|s| s.response.rect.contains(p)))
        });
    if pressed_outside {
        done = true;
    }
    if !done && !removed {
        return Vec::new();
    }
    let url = url.clone();
    let Some(PromptState {
        prompt: Prompt::Bookmark { groups, group, .. },
        text,
        existing,
        extra,
        new_group,
        ..
    }) = state.prompt.take()
    else {
        return Vec::new();
    };
    state.bookmark_anchor = None;
    if removed {
        return vec![Command::RemoveBookmark(url)];
    }
    let group = if new_group {
        match extra.trim() {
            "" => group,
            name => name.to_string(),
        }
    } else {
        existing
            .and_then(|i| groups.get(i))
            .cloned()
            .unwrap_or_else(|| Bookmarks::BAR.to_string())
    };
    vec![Command::EditBookmark {
        url,
        title: text.trim().to_string(),
        group,
    }]
}

/// "Delete the group and its bookmarks?", answered with
/// `Command::DeleteBookmarkGroup`.
fn draw_delete_group_prompt(ui: &mut Ui, state: &mut ChromeState) -> Vec<Command> {
    let Some(prompt) = state.prompt.as_ref() else {
        return Vec::new();
    };
    let Prompt::DeleteBookmarkGroup { group, count } = &prompt.prompt else {
        return Vec::new();
    };
    let mut confirmed = false;
    let mut cancelled = false;
    egui::Window::new("Delete group")
        .id(Id::new("chrome-prompt"))
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_TOP, Vec2::new(0.0, 80.0))
        .show(ui.ctx(), |ui| {
            ui.set_min_width(320.0);
            ui.set_max_width(420.0);
            let what = match count {
                0 => "It holds no bookmarks.".to_string(),
                1 => "Its one bookmark goes with it.".to_string(),
                n => format!("Its {n} bookmarks go with it."),
            };
            ui.label(format!("Delete the group \u{201c}{group}\u{201d}? {what}"));
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let danger = ui.visuals().error_fg_color;
                if ui
                    .add(Button::new(RichText::new("Delete").color(danger)))
                    .clicked()
                {
                    confirmed = true;
                }
                if ui.button("Cancel").clicked() {
                    cancelled = true;
                }
            });
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                cancelled = true;
            }
        });
    if cancelled || confirmed {
        let group = group.clone();
        state.prompt = None;
        if confirmed {
            return vec![Command::DeleteBookmarkGroup(group)];
        }
    }
    Vec::new()
}

/// "Downloads are still going. Quit anyway?", answered with
/// `Command::ForceQuit`.
fn draw_quit_prompt(ui: &mut Ui, state: &mut ChromeState) -> Vec<Command> {
    let Some(prompt) = state.prompt.as_ref() else {
        return Vec::new();
    };
    let Prompt::QuitWithDownloads { count } = &prompt.prompt else {
        return Vec::new();
    };
    let mut confirmed = false;
    let mut cancelled = false;
    egui::Window::new("Quit")
        .id(Id::new("chrome-prompt"))
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_TOP, Vec2::new(0.0, 80.0))
        .show(ui.ctx(), |ui| {
            ui.set_min_width(320.0);
            ui.set_max_width(420.0);
            let what = if *count == 1 {
                "A download is still going".to_string()
            } else {
                format!("{count} downloads are still going")
            };
            ui.label(format!("{what}. Quitting cancels it. Quit anyway?"));
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let danger = ui.visuals().error_fg_color;
                if ui
                    .add(Button::new(RichText::new("Quit").color(danger)))
                    .clicked()
                {
                    confirmed = true;
                }
                if ui.button("Cancel").clicked() {
                    cancelled = true;
                }
            });
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                cancelled = true;
            }
        });
    if cancelled || confirmed {
        state.prompt = None;
        if confirmed {
            return vec![Command::ForceQuit];
        }
    }
    Vec::new()
}

/// The toolbar's downloads button: an arrow into a tray, with a ring
/// around it that fills as the downloads in progress do.
fn downloads_button(
    ui: &mut Ui,
    palette: &Palette,
    window: &Window,
    downloads: &Downloads,
) -> egui::Response {
    let id = Id::new(("downloads", window.id));
    let (rect, response) = icon_button_rect(ui, palette, id);
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let ink = ui.visuals().text_color();
        let weak = ui.visuals().weak_text_color();
        let c = rect.center();
        icons::paint(painter, Icon::Download, c, icons::SIZE, ink);
        // The ring, while anything is going.
        if downloads.active() > 0 {
            let radius = ACTION_SIZE / 2.0 - 1.0;
            painter.circle_stroke(c, radius, Stroke::new(1.5_f32, weak));
            if let Some(progress) = downloads.active_progress() {
                let steps = 48;
                let end = (progress * steps as f32).round() as usize;
                if end > 0 {
                    let points: Vec<Pos2> = (0..=end.min(steps))
                        .map(|i| {
                            let angle = -std::f32::consts::FRAC_PI_2
                                + i as f32 / steps as f32 * std::f32::consts::TAU;
                            Pos2::new(c.x + radius * angle.cos(), c.y + radius * angle.sin())
                        })
                        .collect();
                    painter.add(egui::Shape::line(points, Stroke::new(2.0_f32, ink)));
                }
            }
        }
    }
    response
}

/// The downloads popover under the toolbar's button: a row per
/// download, newest first, with what fits its state (pause, resume and
/// cancel while it goes; open and show in folder when done; retry
/// otherwise; forget), and "Clear all" and "Open folder" below. Escape,
/// ×, and a click outside close it.
fn draw_downloads(
    ui: &mut Ui,
    window: &Window,
    context: &ChromeContext<'_>,
    state: &mut ChromeState,
) -> Vec<Command> {
    if !state.downloads_open {
        return Vec::new();
    }
    let downloads = context.downloads;
    if downloads.is_empty() || !context.engine.downloads {
        state.downloads_open = false;
        return Vec::new();
    }
    let ctx = ui.ctx().clone();
    let content = ctx.content_rect();
    let position = match state.downloads_rect {
        Some(rect) => Pos2::new(
            (rect.right() - DOWNLOADS_POPOVER_WIDTH).max(content.left() + 8.0),
            rect.bottom() + 6.0,
        ),
        None => Pos2::new(
            content.center().x - DOWNLOADS_POPOVER_WIDTH / 2.0,
            content.top() + 80.0,
        ),
    };
    let mut commands = Vec::new();
    let mut close = false;
    let shown = egui::Window::new("Downloads")
        .id(Id::new("downloads-popover"))
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .fixed_pos(position)
        .default_width(DOWNLOADS_POPOVER_WIDTH)
        .show(&ctx, |ui| {
            ui.set_min_width(DOWNLOADS_POPOVER_WIDTH - 24.0);
            ui.set_max_width(DOWNLOADS_POPOVER_WIDTH - 24.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Downloads").family(FontFamily::Name(theme::MEDIUM.into())));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if popup_glyph_button(ui, Icon::Close, POPUP_ACTION, true)
                        .on_hover_text("Close (Esc)")
                        .clicked()
                    {
                        close = true;
                    }
                });
            });
            ui.add_space(6.0);
            egui::ScrollArea::vertical()
                .max_height(DOWNLOADS_LIST_HEIGHT)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for download in downloads.recent() {
                        download_row(ui, window, download, &mut commands);
                    }
                });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let finished = downloads.items().iter().any(|d| !d.state.is_active());
                if ui
                    .add_enabled(finished, Button::new("Clear all"))
                    .on_hover_text("Forget the finished downloads")
                    .clicked()
                {
                    commands.push(Command::ClearDownloads);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Open folder").clicked() {
                        commands.push(Command::OpenDownloadsFolder);
                    }
                });
            });
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                close = true;
            }
        });
    let button = state.downloads_rect;
    let pressed_outside = ctx.input(|i| {
        i.pointer.any_pressed()
            && i.pointer.interact_pos().is_some_and(|p| {
                !shown.as_ref().is_some_and(|s| s.response.rect.contains(p))
                    && !button.is_some_and(|b| b.contains(p))
            })
    });
    if pressed_outside {
        close = true;
    }
    if close {
        state.downloads_open = false;
    }
    commands
}

/// One download in the popover: its name over its state, a progress bar
/// while it goes, and the buttons for its state at the right.
fn download_row(
    ui: &mut Ui,
    window: &Window,
    download: &osmena_core::Download,
    commands: &mut Vec<Command>,
) {
    let id = download.id;
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_width(DOWNLOADS_POPOVER_WIDTH - 24.0 - 150.0);
            let name = truncate(&download.name, DOWNLOAD_NAME_MAX_CHARS);
            let name_label = ui.add(egui::Label::new(RichText::new(name).strong()).truncate());
            if download.state == DownloadState::Complete && name_label.clicked() {
                commands.push(Command::OpenDownload(id));
            }
            ui.label(RichText::new(describe_download(download)).small().weak());
            if download.state.is_active()
                && let Some(progress) = download.progress()
            {
                ui.add(egui::ProgressBar::new(progress).desired_height(4.0));
            }
        });
        ui.with_layout(
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| match &download.state {
                DownloadState::InProgress => {
                    if ui.small_button("Cancel").clicked() {
                        commands.push(Command::CancelDownload(id));
                    }
                    if ui.small_button("Pause").clicked() {
                        commands.push(Command::PauseDownload(id));
                    }
                }
                DownloadState::Paused => {
                    if ui.small_button("Cancel").clicked() {
                        commands.push(Command::CancelDownload(id));
                    }
                    if ui.small_button("Resume").clicked() {
                        commands.push(Command::ResumeDownload(id));
                    }
                }
                DownloadState::Complete => {
                    if popup_glyph_button(ui, Icon::Close, POPUP_SMALL_ACTION, true)
                        .on_hover_text("Forget")
                        .clicked()
                    {
                        commands.push(Command::RemoveDownload(id));
                    }
                    if ui.small_button("Show in folder").clicked() {
                        commands.push(Command::RevealDownload(id));
                    }
                    if ui.small_button("Open").clicked() {
                        commands.push(Command::OpenDownload(id));
                    }
                }
                DownloadState::Cancelled | DownloadState::Interrupted(_) => {
                    if popup_glyph_button(ui, Icon::Close, POPUP_SMALL_ACTION, true)
                        .on_hover_text("Forget")
                        .clicked()
                    {
                        commands.push(Command::RemoveDownload(id));
                    }
                    if ui.small_button("Retry").clicked() {
                        commands.push(Command::RetryDownload {
                            window: window.id,
                            id,
                        });
                    }
                }
            },
        );
    });
    ui.separator();
}

/// The bookmarks bar under the toolbar: the bar group's bookmarks as
/// chips (favicon and title; a click loads the page in the active tab,
/// a middle click in a background tab, a right click opens the chip's
/// menu, a drag reorders), a "»" chip for those that did not fit, and
/// the other groups as drop-down chips at the right end.
fn bookmarks_bar(
    ui: &mut Ui,
    window: &Window,
    context: &ChromeContext<'_>,
    palette: &Palette,
    state: &mut ChromeState,
    keymap: &Keymap,
) -> Vec<Command> {
    let bookmarks = context.bookmarks;
    let mut commands = Vec::new();
    let active = window.active_tab().id;
    let bar: &[Bookmark] = bookmarks
        .bar()
        .map(|g| g.bookmarks.as_slice())
        .unwrap_or(&[]);
    let others: Vec<&osmena_core::BookmarkGroup> = bookmarks
        .groups
        .iter()
        .filter(|g| g.name != Bookmarks::BAR)
        .collect();
    state
        .site_icons
        .retain(|(host, _), _| context.site_icons.contains_key(host));
    ui.horizontal(|ui| {
        ui.set_min_height(BAR_CHIP_HEIGHT);
        ui.spacing_mut().item_spacing.x = BAR_CHIP_GAP;
        if bar.is_empty() && others.is_empty() {
            ui.add_space(4.0);
            let how = match keymap.chord_for(CommandKind::BookmarkPage) {
                Some(chord) => format!("the star or {}", describe_chord(chord)),
                None => "the star".to_string(),
            };
            ui.label(
                RichText::new(format!("Bookmark a page with {how} and it shows here."))
                    .small()
                    .weak(),
            );
            return;
        }
        let font = TextStyle::Body.resolve(ui.style());
        let chip_width = |ui: &Ui, title: &str, icon: bool| -> f32 {
            let text = ui
                .painter()
                .layout_no_wrap(
                    truncate(title, BAR_TITLE_MAX_CHARS),
                    font.clone(),
                    Color32::WHITE,
                )
                .size()
                .x;
            let icon_width = if icon {
                FAVICON_SIZE + BAR_CHIP_PADDING
            } else {
                0.0
            };
            text + icon_width + 2.0 * BAR_CHIP_PADDING
        };
        let groups_width: f32 = others
            .iter()
            .map(|g| chip_width(ui, &format!("{} ▾", g.name), false) + BAR_CHIP_GAP)
            .sum();
        let available = ui.available_width();
        let mut used = 0.0;
        let mut shown = 0;
        let mut rects = Vec::new();
        for (i, bookmark) in bar.iter().enumerate() {
            let width = chip_width(ui, bookmark_label(bookmark), true);
            let overflow = if i + 1 < bar.len() {
                BAR_OVERFLOW_WIDTH + BAR_CHIP_GAP
            } else {
                0.0
            };
            if used + width + overflow + groups_width > available {
                break;
            }
            let response = bookmark_chip(ui, state, context, palette, window, bookmark, width);
            rects.push(response.rect);
            if response.clicked() {
                commands.push(Command::Navigate {
                    tab: active,
                    url: bookmark.url.clone(),
                });
            } else if response.middle_clicked() {
                commands.push(Command::NewBackgroundTab {
                    opener: active,
                    url: bookmark.url.clone(),
                });
            } else if response.secondary_clicked() {
                state.bookmark_anchor = Some(response.rect);
                state.menu_request = Some(MenuRequest::Bookmark {
                    url: bookmark.url.clone(),
                    position: response.rect.left_bottom(),
                });
            }
            if response.drag_started() {
                state.bar_drag = Some(i);
            }
            used += width + BAR_CHIP_GAP;
            shown += 1;
        }
        if shown < bar.len() {
            let id = Id::new(("bookmarks-overflow", window.id));
            let (rect, _) = ui.allocate_exact_size(
                Vec2::new(BAR_OVERFLOW_WIDTH, BAR_CHIP_HEIGHT),
                Sense::hover(),
            );
            let response = ui.interact(rect, id, Sense::click());
            if ui.is_rect_visible(rect) {
                chip_background(ui, palette, rect, &response);
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    "»",
                    font.clone(),
                    ui.visuals().text_color(),
                );
            }
            if response
                .on_hover_text(format!("{} more", bar.len() - shown))
                .clicked()
            {
                state.menu_request = Some(MenuRequest::BookmarkOverflow {
                    from: shown,
                    position: rect.left_bottom(),
                });
            }
        }
        if others.is_empty() {
            // An empty right-to-left run would still take a zero-sized
            // slot, which egui reports as a widget changing id.
        } else {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                for group in others.iter().rev() {
                    let label = format!("{} ▾", group.name);
                    let width = chip_width(ui, &label, false);
                    let (rect, _) =
                        ui.allocate_exact_size(Vec2::new(width, BAR_CHIP_HEIGHT), Sense::click());
                    let response = ui.interact(
                        rect,
                        Id::new(("bookmark-group-chip", window.id, &group.name)),
                        Sense::click(),
                    );
                    if ui.is_rect_visible(rect) {
                        chip_background(ui, palette, rect, &response);
                        ui.painter().text(
                            Pos2::new(rect.left() + BAR_CHIP_PADDING, rect.center().y),
                            Align2::LEFT_CENTER,
                            truncate(&label, BAR_TITLE_MAX_CHARS + 2),
                            font.clone(),
                            ui.visuals().text_color(),
                        );
                    }
                    if response.clicked() {
                        state.menu_request = Some(MenuRequest::BookmarkGroup {
                            group: group.name.clone(),
                            position: rect.left_bottom(),
                        });
                    }
                }
            });
        }

        // A chip being dragged: a line where it would land, and the
        // move when the button goes up. Like a drag of tabs, it is on
        // for as long as egui holds what was pressed. A hold that ends
        // with no button going up (Escape, the window losing the
        // keyboard, the bar hidden under the drag) is no drop, and the
        // drag must not wait for the next button to go up anywhere: that
        // click would move the bookmark.
        if let Some(from) = state.bar_drag {
            let chip = bar.get(from).map(|b| bar_chip_id(window, b));
            let held = chip.is_some_and(|id| ui.ctx().is_being_dragged(id));
            let let_go = chip.is_some_and(|id| ui.ctx().drag_stopped_id() == Some(id));
            let (pointer, released) =
                ui.input(|i| (i.pointer.interact_pos(), i.pointer.any_released()));
            let dropped = let_go && released;
            if !held {
                state.bar_drag = None;
            }
            if (held || dropped)
                && let Some(p) = pointer
                && !rects.is_empty()
            {
                let to = rects
                    .iter()
                    .position(|r| p.x < r.center().x)
                    .unwrap_or(rects.len());
                let x = if to < rects.len() {
                    rects[to].left() - BAR_CHIP_GAP / 2.0
                } else {
                    rects[rects.len() - 1].right() + BAR_CHIP_GAP / 2.0
                };
                let y = rects[0].y_range();
                if held && to != from && to != from + 1 {
                    ui.painter()
                        .vline(x, y, Stroke::new(2.0_f32, ui.visuals().text_color()));
                }
                if dropped {
                    commands.push(Command::MoveBookmark {
                        group: Bookmarks::BAR.to_string(),
                        from,
                        to,
                    });
                }
            }
        }
    });
    commands
}

/// The widget a bookmark's chip on the bar is, every frame: what egui
/// holds while the chip is dragged.
fn bar_chip_id(window: &Window, bookmark: &Bookmark) -> Id {
    Id::new(("bookmark-chip", window.id, bookmark.url.as_str()))
}

/// One chip of the bookmarks bar, `width` wide: the site's favicon (a
/// dot without one) and the title.
fn bookmark_chip(
    ui: &mut Ui,
    state: &mut ChromeState,
    context: &ChromeContext<'_>,
    palette: &Palette,
    window: &Window,
    bookmark: &Bookmark,
    width: f32,
) -> egui::Response {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, BAR_CHIP_HEIGHT), Sense::hover());
    let response = ui.interact(rect, bar_chip_id(window, bookmark), Sense::click_and_drag());
    if !ui.is_rect_visible(rect) {
        return response;
    }
    chip_background(ui, palette, rect, &response);
    let ppp = ui.painter().pixels_per_point();
    let px = favicon::icon_px(FAVICON_SIZE, ppp);
    let icon_rect = Rect::from_center_size(
        Pos2::new(
            rect.left() + BAR_CHIP_PADDING + FAVICON_SIZE / 2.0,
            rect.center().y,
        ),
        Vec2::splat(FAVICON_SIZE),
    );
    let icon = Bookmarks::site_key(&bookmark.url)
        .and_then(|host| site_icon(ui, context, state, &host, px));
    match icon {
        Some(texture) => {
            ui.painter().image(
                texture,
                favicon::snap(icon_rect, px, ppp),
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        None => {
            ui.painter().circle_stroke(
                icon_rect.center(),
                FAVICON_SIZE / 4.0,
                Stroke::new(1.2_f32, ui.visuals().weak_text_color()),
            );
        }
    }
    ui.painter().text(
        Pos2::new(icon_rect.right() + BAR_CHIP_PADDING, rect.center().y),
        Align2::LEFT_CENTER,
        truncate(bookmark_label(bookmark), BAR_TITLE_MAX_CHARS),
        TextStyle::Body.resolve(ui.style()),
        ui.visuals().text_color(),
    );
    response.on_hover_text(format!("{}\n{}", bookmark_label(bookmark), bookmark.url))
}

/// A chip's fill: the toolbar's, a little darker under the pointer.
fn chip_background(ui: &Ui, palette: &Palette, rect: Rect, response: &egui::Response) {
    if response.hovered() || response.is_pointer_button_down_on() {
        ui.painter().rect_filled(
            rect,
            4.0,
            blend(palette.toolbar, ui.visuals().text_color(), 0.12),
        );
    }
}

/// The texture of a site's favicon fitted to `px` pixels, uploaded on
/// first use and again when the shell has a different image for the
/// host. Kept per size: the bookmarks bar, the Launch Panel's shelf and
/// its field draw the same site's icon at three sizes in one frame, and
/// one texture between them would be uploaded anew for each.
pub(crate) fn site_icon_texture<'a>(
    ui: &Ui,
    state: &'a mut ChromeState,
    host: &str,
    favicon: &Favicon,
    px: u32,
) -> &'a TextureHandle {
    icon_texture(
        ui,
        &mut state.site_icons,
        (host.to_string(), px),
        &format!("site-{host}-{px}"),
        favicon,
        px,
    )
}

/// The texture of `host`'s icon at `px` pixels, when the shell has the
/// icon; a host it has none for is noted for it to look up
/// (`ChromeState::take_site_icon_misses`), so the icon is there a frame
/// or two later if the profile ever kept one.
pub(crate) fn site_icon(
    ui: &Ui,
    context: &ChromeContext<'_>,
    state: &mut ChromeState,
    host: &str,
    px: u32,
) -> Option<egui::TextureId> {
    match context.site_icons.get(host) {
        Some(favicon) => Some(site_icon_texture(ui, state, host, favicon, px).id()),
        None => {
            if !state.site_icon_misses.iter().any(|h| h == host) {
                state.site_icon_misses.push(host.to_string());
            }
            None
        }
    }
}

/// What the address bar's left end shows: the site Enter would open (or
/// the page on show, at rest), or a search.
#[derive(Clone, Debug, PartialEq, Eq)]
enum AddressLead {
    Site(Url),
    Search,
}

/// The lead of an address bar that reads `text`. While it is not being
/// edited it stands for `page`, the tab's own. Edited, it stands for
/// what Enter opens: the page the field completed the typing to while
/// it still reads so, else the address the text is (a picked match's
/// address stands in the field), else a search.
fn address_lead(
    text: &str,
    completion: Option<&Completion>,
    editing: bool,
    page: &Url,
) -> AddressLead {
    if !editing {
        return AddressLead::Site(page.clone());
    }
    if let Some(c) = completion.filter(|c| c.text == text) {
        return AddressLead::Site(c.suggestion.url.clone());
    }
    match location_input_to_url(text.trim()) {
        Some(url) => AddressLead::Site(url),
        None => AddressLead::Search,
    }
}

/// Paint the address bar's lead centred on `c`: the site's icon as the
/// shell has it (a globe for a site with none), or the magnifier.
fn paint_address_lead(
    ui: &Ui,
    context: &ChromeContext<'_>,
    state: &mut ChromeState,
    lead: &AddressLead,
    c: Pos2,
) {
    let weak = ui.visuals().weak_text_color();
    match lead {
        AddressLead::Site(url) => {
            let ppp = ui.painter().pixels_per_point();
            let px = favicon::icon_px(FAVICON_SIZE, ppp);
            let slot = Rect::from_center_size(c, Vec2::splat(FAVICON_SIZE));
            let texture =
                Bookmarks::site_key(url).and_then(|host| site_icon(ui, context, state, &host, px));
            match texture {
                Some(texture) => {
                    ui.painter().image(
                        texture,
                        favicon::snap(slot, px, ppp),
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
                None => icons::paint(ui.painter(), Icon::Globe, c, icons::SIZE, weak),
            }
        }
        AddressLead::Search => icons::paint(ui.painter(), Icon::Search, c, icons::SIZE, weak),
    }
}

/// A small chip beside the address bar: a label on a faint fill that
/// darkens under the pointer. Clicking it is the caller's to act on.
/// The fill of a chip that carries news, at rest and under the pointer:
/// the toolbar washed with the profile's accent, which is also its edge
/// and its label.
fn news_chip_fill(palette: &Palette, lit: bool) -> Color32 {
    blend(
        palette.toolbar,
        palette.accent,
        if lit { 0.18 } else { 0.12 },
    )
}

fn toolbar_chip(
    ui: &mut Ui,
    palette: &Palette,
    id: Id,
    label: String,
    news: bool,
) -> egui::Response {
    // News is written in the accent too, which reads on its own wash in
    // both themes (deep in light, pastel in dark).
    let ink = if news {
        palette.accent
    } else {
        ui.visuals().text_color()
    };
    let text = ui
        .painter()
        .layout_no_wrap(label, TextStyle::Small.resolve(ui.style()), ink);
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(text.size().x + 2.0 * BAR_CHIP_PADDING, ACTION_SIZE),
        Sense::hover(),
    );
    let response = ui.interact(rect, id, Sense::click());
    if ui.is_rect_visible(rect) {
        let lit = response.hovered() || response.is_pointer_button_down_on();
        if news {
            // A chip that tells the user something happened is meant to be
            // seen: the profile's accent as a wash and as its edge.
            let fill = news_chip_fill(palette, lit);
            ui.painter().rect_filled(rect, 4.0, fill);
            ui.painter().rect_stroke(
                rect.shrink(0.5),
                4.0,
                Stroke::new(1.0_f32, palette.accent),
                egui::StrokeKind::Inside,
            );
        } else {
            let fill = blend(
                palette.toolbar,
                ui.visuals().text_color(),
                if lit { 0.18 } else { 0.12 },
            );
            ui.painter().rect_filled(rect, 4.0, fill);
        }
        ui.painter().galley(
            Pos2::new(
                rect.center().x - text.size().x / 2.0,
                rect.center().y - text.size().y / 2.0,
            ),
            text,
            ink,
        );
    }
    response
}

/// The zoom chip beside the address bar, shown while the page is not at
/// the default level: the level in percent.
fn zoom_chip(ui: &mut Ui, palette: &Palette, window: &Window, percent: u16) -> egui::Response {
    toolbar_chip(
        ui,
        palette,
        Id::new(("zoom-chip", window.id)),
        format!("{percent}%"),
        false,
    )
}

/// The chip of a tab that slept and was woken by being shown.
fn memory_chip(ui: &mut Ui, palette: &Palette, window: &Window) -> egui::Response {
    toolbar_chip(
        ui,
        palette,
        Id::new(("memory-chip", window.id)),
        "Memory saved".to_string(),
        true,
    )
}

/// What the chip's popup says. It names the time set in Settings, as it is
/// now: the time this tab actually waited is not kept, and the setting may
/// have changed since, so the popup does not claim it.
fn memory_saved_text(setting: osmena_core::TabSleep) -> String {
    match setting {
        osmena_core::TabSleep::Off => {
            "This tab was put to sleep in the background, and has been reloaded.".to_string()
        }
        time => format!(
            "This tab was put to sleep in the background, and has been reloaded. \
             The time set in Settings is {}.",
            time.label()
        ),
    }
}

/// The toolbar's star: solid when the page is bookmarked, an outline
/// otherwise.
fn star_button(ui: &mut Ui, palette: &Palette, window: &Window, filled: bool) -> egui::Response {
    let id = Id::new(("bookmark-star", window.id));
    let (rect, response) = icon_button_rect(ui, palette, id);
    if ui.is_rect_visible(rect) {
        let icon = if filled { Icon::StarFilled } else { Icon::Star };
        let ink = ui.visuals().text_color();
        icons::paint(ui.painter(), icon, rect.center(), icons::SIZE, ink);
    }
    response
}

/// The profile dialog ("Customize your profile", or "Add a profile"): a
/// preview of the avatar, the name, the theme colour, the avatar, and,
/// for a profile other than the default one, what it takes from the
/// default profile. Save (or Add) answers with the form; a profile that
/// may be deleted gets a "Delete profile…" button that asks first.
fn draw_profile_prompt(
    ui: &mut Ui,
    window: &Window,
    context: &ChromeContext<'_>,
    state: &mut ChromeState,
) -> Vec<Command> {
    let Some(prompt) = state.prompt.as_mut() else {
        return Vec::new();
    };
    let Prompt::Profile { new, deletable, .. } = prompt.prompt else {
        return Vec::new();
    };
    // The default profile is the one shared from, so it has nothing to
    // take; a new profile is never the default one.
    let takes_from_default = new || context.profile_dir != DEFAULT_PROFILE_NAME;
    let offers_extensions = takes_from_default && context.engine.extensions.is_some();
    let title = if new {
        "Add a profile"
    } else {
        "Customize your profile"
    };
    let form = &mut prompt.form;
    let mut answered = false;
    let mut cancelled = false;
    let mut delete = false;
    egui::Window::new(title)
        .id(Id::new("chrome-prompt"))
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_TOP, Vec2::new(0.0, 48.0))
        .show(ui.ctx(), |ui| {
            ui.set_min_width(360.0);
            ui.vertical_centered(|ui| {
                let (rect, _) = ui.allocate_exact_size(
                    Vec2::splat(AVATAR_PREVIEW_RADIUS * 2.0 + 8.0),
                    Sense::hover(),
                );
                paint_avatar(
                    ui,
                    rect.center(),
                    AVATAR_PREVIEW_RADIUS,
                    form.color,
                    form.avatar,
                    &prompt.text,
                );
            });
            ui.add_space(4.0);
            ui.label("Name");
            let field = ui.add(
                egui::TextEdit::singleline(&mut prompt.text)
                    .margin(theme::INPUT_MARGIN)
                    .hint_text(format!("Name your {} profile", context.brand.name))
                    .desired_width(f32::INFINITY),
            );
            if prompt.focus {
                prompt.focus = false;
                field.request_focus();
                select_all(ui, field.id, prompt.text.chars().count());
            }
            if field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                answered = true;
            }
            ui.add_space(8.0);
            ui.label("Theme colour");
            swatch_grid(ui, &mut form.color);
            ui.add_space(8.0);
            ui.label("Avatar");
            ui.horizontal(|ui| {
                if avatar_choice(
                    ui,
                    Avatar::Initial,
                    form.avatar == Avatar::Initial,
                    form.color,
                    &prompt.text,
                )
                .clicked()
                {
                    form.avatar = Avatar::Initial;
                }
                ui.label(RichText::new("The name's initial").weak());
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                for (i, palette) in Avatar::PALETTES.iter().enumerate() {
                    if ui
                        .selectable_label(prompt.avatar_tab == i, palette.name)
                        .clicked()
                    {
                        prompt.avatar_tab = i;
                    }
                }
            });
            ui.add_space(4.0);
            // Every tab takes the room of the longest, so the buttons
            // below stay put when the tab changes.
            let choice = AVATAR_CHOICE_RADIUS * 2.0 + 6.0;
            let rows = Avatar::PALETTES
                .iter()
                .map(|p| p.avatars.len().div_ceil(AVATAR_COLUMNS))
                .max()
                .unwrap_or(1) as f32;
            let palette = Avatar::PALETTES[prompt.avatar_tab.min(Avatar::PALETTES.len() - 1)];
            ui.allocate_ui(
                Vec2::new(ui.available_width(), rows * (choice + AVATAR_SPACING)),
                |ui| {
                    ui.set_min_height(rows * (choice + AVATAR_SPACING) - AVATAR_SPACING);
                    egui::Grid::new(("profile-avatars", palette.name))
                        .spacing([AVATAR_SPACING, AVATAR_SPACING])
                        .show(ui, |ui| {
                            for (i, avatar) in palette.avatars.iter().enumerate() {
                                if avatar_choice(
                                    ui,
                                    *avatar,
                                    form.avatar == *avatar,
                                    form.color,
                                    &prompt.text,
                                )
                                .clicked()
                                {
                                    form.avatar = *avatar;
                                }
                                if (i + 1) % AVATAR_COLUMNS == 0 {
                                    ui.end_row();
                                }
                            }
                        });
                },
            );
            if takes_from_default {
                ui.add_space(8.0);
                ui.checkbox(
                    &mut form.share_bookmarks,
                    "Share bookmarks with the Default profile",
                );
                if offers_extensions {
                    ui.checkbox(
                        &mut form.copy_extensions,
                        "Copy extensions from the Default profile",
                    );
                }
                let note = if offers_extensions {
                    "Shared bookmarks are one list both profiles keep. Copied extensions \
                     are installed here and then independent. History is never shared."
                } else {
                    "Shared bookmarks are one list both profiles keep. History is never \
                     shared."
                };
                ui.label(RichText::new(note).small().weak());
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let can_answer = !prompt.text.trim().is_empty();
                let verb = if new { "Add" } else { "Save" };
                if ui.add_enabled(can_answer, Button::new(verb)).clicked() {
                    answered = true;
                }
                if ui.button("Cancel").clicked() {
                    cancelled = true;
                }
                if deletable {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Delete profile…").clicked() {
                            delete = true;
                        }
                    });
                }
            });
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                cancelled = true;
            }
        });
    if cancelled {
        state.prompt = None;
        return Vec::new();
    }
    if delete {
        state.prompt = None;
        return vec![Command::PromptDeleteProfile {
            window: window.id,
            profile: context.profile_dir.to_string(),
        }];
    }
    if !answered || prompt.text.trim().is_empty() {
        return Vec::new();
    }
    let Some(PromptState { text, mut form, .. }) = state.prompt.take() else {
        return Vec::new();
    };
    form.name = text.trim().to_string();
    if new {
        vec![Command::CreateProfile(form)]
    } else {
        vec![Command::SaveProfile(form)]
    }
}

/// The Manage Profiles dialog: a row per profile (this browser's first,
/// then the others as the menu lists them) with its avatar, name and
/// what may be done with it (Open for another, Edit for this one,
/// Delete for any but the default and a guest), and under them the ways
/// to add one: "Add <brand> Profile…" and "Open Guest Profile". Every
/// button answers with the command the Profiles menu would issue; the
/// ones that open another dialog replace this one.
fn draw_manage_profiles_prompt(
    ui: &mut Ui,
    window: &Window,
    context: &ChromeContext<'_>,
    state: &mut ChromeState,
) -> Vec<Command> {
    let Some(prompt) = state.prompt.as_ref() else {
        return Vec::new();
    };
    let Prompt::ManageProfiles {
        current,
        guest,
        others,
    } = &prompt.prompt
    else {
        return Vec::new();
    };
    let mut picked: Option<Command> = None;
    let mut closed = false;
    egui::Window::new("Manage profiles")
        .id(Id::new("chrome-prompt"))
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_TOP, Vec2::new(0.0, 48.0))
        .show(ui.ctx(), |ui| {
            ui.set_min_width(400.0);
            ui.set_max_width(480.0);
            let rows = std::iter::once((current, true)).chain(others.iter().map(|p| (p, false)));
            for (entry, is_current) in rows {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(
                        Vec2::splat(AVATAR_CHOICE_RADIUS * 2.0 + 4.0),
                        Sense::hover(),
                    );
                    paint_avatar(
                        ui,
                        rect.center(),
                        AVATAR_CHOICE_RADIUS,
                        entry.color,
                        entry.avatar,
                        &entry.name,
                    );
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(RichText::new(&entry.name).strong());
                        let note = if is_current && *guest {
                            "This browser, a guest: it is removed when the browser closes"
                        } else if is_current {
                            "This browser"
                        } else if entry.dir == DEFAULT_PROFILE_NAME {
                            "The default profile"
                        } else {
                            ""
                        };
                        if !note.is_empty() {
                            ui.label(RichText::new(note).small().weak());
                        }
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let deletable =
                            entry.dir != DEFAULT_PROFILE_NAME && !(is_current && *guest);
                        if ui.add_enabled(deletable, Button::new("Delete…")).clicked() {
                            picked = Some(Command::PromptDeleteProfile {
                                window: window.id,
                                profile: entry.dir.clone(),
                            });
                        }
                        if is_current {
                            if ui.add_enabled(!*guest, Button::new("Edit…")).clicked() {
                                picked = Some(Command::PromptEditProfile(window.id));
                            }
                        } else if ui.button("Open").clicked() {
                            picked = Some(Command::OpenProfile(entry.dir.clone()));
                        }
                    });
                });
                ui.add_space(2.0);
            }
            ui.separator();
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui
                    .button(format!("Add {} Profile…", context.brand.name))
                    .clicked()
                {
                    picked = Some(Command::PromptAddProfile(window.id));
                }
                if ui.button("Open Guest Profile").clicked() {
                    picked = Some(Command::OpenGuestProfile);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Close").clicked() {
                        closed = true;
                    }
                });
            });
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                closed = true;
            }
        });
    if closed || picked.is_some() {
        state.prompt = None;
    }
    picked.into_iter().collect()
}

/// What the block-sites prompt's buttons do: Block answers
/// `BlockSites`, Cancel or Escape answer nothing, and either closes the
/// prompt (`Some`); with neither pressed it stays open (`None`).
pub(crate) fn block_sites_answer(
    confirmed: bool,
    cancelled: bool,
    sites: &[String],
) -> Option<Vec<Command>> {
    if confirmed {
        Some(vec![Command::BlockSites(sites.to_vec())])
    } else if cancelled {
        Some(Vec::new())
    } else {
        None
    }
}

/// The title and the question of the block-sites prompt: one site is
/// named in the question, several are listed under it.
pub(crate) fn block_sites_prompt_text(sites: &[String]) -> (String, String) {
    const WARNING: &str =
        "Are you sure? Blocked sites can only be unblocked from profile settings.";
    match sites {
        [site] => (
            "Block site".to_string(),
            format!("Block {site} on this profile? {WARNING}"),
        ),
        _ => (
            "Block sites".to_string(),
            format!(
                "Block these sites on this profile?\n{}\n{WARNING}",
                sites
                    .iter()
                    .map(|s| format!("    {s}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            ),
        ),
    }
}

/// "Block <site> on this profile?": the warning that only the settings
/// window unblocks, and Block or Cancel.
fn draw_block_sites_prompt(ui: &mut Ui, state: &mut ChromeState) -> Vec<Command> {
    let Some(prompt) = state.prompt.as_ref() else {
        return Vec::new();
    };
    let Prompt::BlockSites { sites } = &prompt.prompt else {
        return Vec::new();
    };
    let (title, question) = block_sites_prompt_text(sites);
    let mut confirmed = false;
    let mut cancelled = false;
    egui::Window::new(title)
        .id(Id::new("chrome-prompt"))
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_TOP, Vec2::new(0.0, 80.0))
        .show(ui.ctx(), |ui| {
            ui.set_min_width(360.0);
            ui.set_max_width(420.0);
            ui.label(question);
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let danger = ui.visuals().error_fg_color;
                if ui
                    .add(Button::new(RichText::new("Block").color(danger)))
                    .clicked()
                {
                    confirmed = true;
                }
                if ui.button("Cancel").clicked() {
                    cancelled = true;
                }
            });
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                cancelled = true;
            }
        });
    match block_sites_answer(confirmed, cancelled, sites) {
        Some(commands) => {
            state.prompt = None;
            commands
        }
        None => Vec::new(),
    }
}

/// "Delete this profile?": what goes with it, and Delete or Cancel.
fn draw_delete_profile_prompt(ui: &mut Ui, state: &mut ChromeState) -> Vec<Command> {
    let Some(prompt) = state.prompt.as_ref() else {
        return Vec::new();
    };
    let Prompt::DeleteProfile {
        profile,
        name,
        current,
    } = &prompt.prompt
    else {
        return Vec::new();
    };
    let mut confirmed = false;
    let mut cancelled = false;
    egui::Window::new("Delete profile")
        .id(Id::new("chrome-prompt"))
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_TOP, Vec2::new(0.0, 80.0))
        .show(ui.ctx(), |ui| {
            ui.set_min_width(360.0);
            ui.set_max_width(420.0);
            ui.label(format!(
                "Delete \u{201c}{name}\u{201d} and everything it holds? Its bookmarks, \
                 history, cookies, site data and extensions go with it. This cannot be \
                 undone."
            ));
            if *current {
                ui.add_space(4.0);
                ui.label("Its windows will close and the Default profile will open.");
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let danger = ui.visuals().error_fg_color;
                if ui
                    .add(Button::new(RichText::new("Delete").color(danger)))
                    .clicked()
                {
                    confirmed = true;
                }
                if ui.button("Cancel").clicked() {
                    cancelled = true;
                }
            });
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                cancelled = true;
            }
        });
    if cancelled || confirmed {
        let profile = profile.clone();
        state.prompt = None;
        if confirmed {
            return vec![Command::DeleteProfile(profile)];
        }
    }
    Vec::new()
}

/// The theme colour picker: a column per hue of `ChromeColor::FAMILIES`,
/// pastel on top, the deep shade at the bottom. Returns whether the
/// user picked another swatch.
pub fn swatch_grid(ui: &mut Ui, selected: &mut ChromeColor) -> bool {
    let mut changed = false;
    egui::Grid::new(ui.next_auto_id())
        .spacing([SWATCH_SPACING, SWATCH_SPACING])
        .show(ui, |ui| {
            for shade in 0..3 {
                for family in ChromeColor::FAMILIES {
                    let color = family[shade];
                    let [r, g, b] = color.rgb();
                    let is_selected = *selected == color;
                    let stroke = if is_selected {
                        Stroke::new(2.0_f32, ui.visuals().strong_text_color())
                    } else {
                        Stroke::new(1.0_f32, Color32::from_black_alpha(40))
                    };
                    let swatch = ui
                        .add(
                            Button::new("")
                                .fill(Color32::from_rgb(r, g, b))
                                .stroke(stroke)
                                .corner_radius(theme::CORNER)
                                .min_size(Vec2::splat(SWATCH_SIZE)),
                        )
                        .on_hover_text(color.label());
                    if swatch.clicked() && !is_selected {
                        *selected = color;
                        changed = true;
                    }
                }
                ui.end_row();
            }
        });
    changed
}

/// The profile dialog's first tab for `avatar`: the first palette that
/// offers it, or the first palette for the initial.
fn avatar_tab_for(avatar: Avatar) -> usize {
    Avatar::PALETTES
        .iter()
        .position(|p| p.avatars.contains(&avatar))
        .unwrap_or(0)
}

/// A profile's avatar: a disc of `color` with the avatar's glyph, or the
/// first letter of `name`, in a colour that reads on it. The disc is
/// centred on the pixel grid and the glyph's box set on it, so the
/// drawing's own grid meets the screen's (see [`AVATAR_GLYPH`]).
pub fn paint_avatar(
    ui: &Ui,
    center: Pos2,
    radius: f32,
    color: ChromeColor,
    avatar: Avatar,
    name: &str,
) {
    let [r, g, b] = color.rgb();
    let fill = Color32::from_rgb(r, g, b);
    let ink = if luminance(fill) > 0.55 {
        Color32::from_gray(24)
    } else {
        Color32::WHITE
    };
    let painter = ui.painter();
    let ppp = painter.pixels_per_point();
    let center = center.round_to_pixels(ppp);
    painter.circle_filled(center, radius, fill);
    painter.circle_stroke(
        center,
        radius,
        Stroke::new(1.0_f32, Color32::from_black_alpha(40)),
    );
    match avatar.glyph() {
        Some(glyph) => {
            let size = radius * AVATAR_GLYPH;
            let font = FontId::new(size, FontFamily::Name(theme::AVATARS.into()));
            let galley = painter.layout_no_wrap(glyph.to_string(), font, ink);
            let corner = (center - Vec2::splat(size / 2.0)).round_to_pixels(ppp);
            painter.galley(corner, galley, ink);
        }
        None => {
            let font = FontId::new(radius * 1.15, FontFamily::Name(theme::MEDIUM.into()));
            painter.text(center, Align2::CENTER_CENTER, avatar.text(name), font, ink);
        }
    }
}

/// One avatar of the profile dialog's choice: the disc, outlined when
/// `selected`, with its label as the tooltip.
fn avatar_choice(
    ui: &mut Ui,
    avatar: Avatar,
    selected: bool,
    color: ChromeColor,
    name: &str,
) -> egui::Response {
    let size = AVATAR_CHOICE_RADIUS * 2.0 + 6.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    if ui.is_rect_visible(rect) {
        if response.hovered() {
            ui.painter().circle_filled(
                rect.center(),
                size / 2.0,
                blend(ui.visuals().panel_fill, ui.visuals().text_color(), 0.1),
            );
        }
        paint_avatar(ui, rect.center(), AVATAR_CHOICE_RADIUS, color, avatar, name);
        if selected {
            ui.painter().circle_stroke(
                rect.center(),
                AVATAR_CHOICE_RADIUS + 2.0,
                Stroke::new(2.0_f32, ui.visuals().strong_text_color()),
            );
        }
    }
    response.on_hover_text(avatar.label())
}

/// The toolbar's profile button: the current profile's avatar; its menu
/// is the Profiles menu.
fn avatar_button(
    ui: &mut Ui,
    palette: &Palette,
    window: &Window,
    color: ChromeColor,
    avatar: Avatar,
    name: &str,
) -> egui::Response {
    let id = Id::new(("profile-menu", window.id));
    let (rect, response) = icon_button_rect(ui, palette, id);
    if ui.is_rect_visible(rect) {
        paint_avatar(ui, rect.center(), AVATAR_RADIUS, color, avatar, name);
    }
    response
}

/// The button at the toolbar's right end that opens the window menu:
/// three lines.
fn menu_button(ui: &mut Ui, palette: &Palette, window: &Window) -> egui::Response {
    let id = Id::new(("window-menu", window.id));
    let (rect, response) = icon_button_rect(ui, palette, id);
    if ui.is_rect_visible(rect) {
        let ink = ui.visuals().text_color();
        icons::paint(ui.painter(), Icon::Menu, rect.center(), icons::SIZE, ink);
    }
    response
}

/// The width the tabs may scroll within, of the `room` between the
/// strip's left end and the window controls: what is left once the
/// "+" (with its gap and the spacing on both sides of it) and, on a
/// frameless window, the least of the drag area are taken out.
fn tabs_room(room: f32, spacing: f32, frameless: bool) -> f32 {
    let plus = spacing + PLUS_GAP + MENU_WIDTH + spacing;
    let grab = if frameless { GRAB_MIN_WIDTH } else { 0.0 };
    (room - plus - grab).max(0.0)
}

/// Where the grip is painted in the drag area `area`: at its left end,
/// a little off the "+", centred on its height.
fn grip_rect(area: Rect) -> Rect {
    let size = Vec2::new(
        (GRIP_COLUMNS - 1) as f32 * GRIP_PITCH + GRIP_DOT,
        (GRIP_ROWS - 1) as f32 * GRIP_PITCH + GRIP_DOT,
    );
    Rect::from_min_size(
        Pos2::new(area.left() + GRIP_INSET, area.center().y - size.y / 2.0),
        size,
    )
}

/// The grip's dots, each a square of `GRIP_DOT` points on the pixel
/// grid: a texture that reads as something to take hold of, as the
/// ridges on a drawer's handle do.
fn grip_dots(grip: Rect, pixels_per_point: f32) -> Vec<Rect> {
    let mut dots = Vec::with_capacity(GRIP_ROWS * GRIP_COLUMNS);
    for row in 0..GRIP_ROWS {
        for column in 0..GRIP_COLUMNS {
            let min = Pos2::new(
                grip.left() + column as f32 * GRIP_PITCH,
                grip.top() + row as f32 * GRIP_PITCH,
            );
            dots.push(
                Rect::from_min_size(min, Vec2::splat(GRIP_DOT)).round_to_pixels(pixels_per_point),
            );
        }
    }
    dots
}

/// Paint the grip in `ink`: faint at rest, plainer under the pointer.
fn paint_grip(painter: &egui::Painter, grip: Rect, ink: Color32, lit: bool) {
    let ink = faded(ink, if lit { 150 } else { 70 });
    for dot in grip_dots(grip, painter.pixels_per_point()) {
        painter.rect_filled(dot, GRIP_DOT / 2.0, ink);
    }
}

/// The least width of a tab: room for its icon between the paddings;
/// for the active tab `TAB_ACTIVE_MIN_WIDTH`, so its close control
/// always shows beside the icon; and room for the recording mark on
/// top of either, so the mark never costs the tab its icon.
fn tab_min_width(is_active: bool, recording: bool) -> f32 {
    let base = if is_active {
        TAB_ACTIVE_MIN_WIDTH
    } else {
        TAB_MIN_WIDTH
    };
    base + if recording { REC_DOT + REC_GAP } else { 0.0 }
}

/// The width the tabs of a strip share: `room` points for tabs whose
/// least widths are `mins`, with `spacing` between them. Each tab is
/// as wide as the share or as its own least width, whichever is more;
/// the share is `TAB_WIDTH` while everything fits, else what is left
/// for the others once the tabs held at their least widths have
/// theirs, and never under `TAB_MIN_WIDTH`, where the strip scrolls
/// instead.
fn tab_share(room: f32, mins: &[f32], spacing: f32) -> f32 {
    if mins.is_empty() {
        return TAB_WIDTH;
    }
    let mut left = room - spacing * (mins.len() as f32 - 1.0);
    let mut sharing = mins.len();
    // The widest minimum first: each tab held at its minimum leaves
    // less for the rest, which may hold the next one too.
    let mut held: Vec<f32> = mins.to_vec();
    held.sort_by(|a, b| b.total_cmp(a));
    for min in held {
        if sharing == 0 || min <= left / sharing as f32 {
            break;
        }
        left -= min;
        sharing -= 1;
    }
    if sharing == 0 {
        return TAB_MIN_WIDTH;
    }
    (left / sharing as f32).clamp(TAB_MIN_WIDTH, TAB_WIDTH)
}

/// How far the active tab's close control has come in, 0 to 1, at
/// `width`: nothing at the least width of an inactive tab, all of it
/// at the active tab's own, so the control fades in as a tab just
/// selected grows to make room for it.
fn close_reveal(width: f32) -> f32 {
    ((width - TAB_MIN_WIDTH) / (TAB_ACTIVE_MIN_WIDTH - TAB_MIN_WIDTH)).clamp(0.0, 1.0)
}

/// What a tab is drawn as.
#[derive(Clone, Copy)]
struct TabState {
    is_active: bool,
    is_selected: bool,
    favicon: Option<egui::TextureId>,
    /// The page is loading: a throbber takes the icon's place.
    loading: bool,
    /// A restored tab not loaded yet: drawn faint.
    deferred: bool,
    /// The page is using the microphone or the camera: the recording
    /// mark is drawn, and says this under the pointer.
    recording: Option<&'static str>,
}

/// Where a tab's parts go at `width`, by Chromium's rules. The close
/// control comes first on the active tab and, on an inactive one, only
/// when the tab is wide (`TAB_CLOSE_MIN_WIDTH`) or hovered. The icon
/// slot stays while it fits beside the control (an inactive tab too
/// narrow for both keeps the icon instead), and is centred when neither
/// the control nor the title is drawn. The title takes the room between,
/// or nothing when that is under `TAB_TITLE_MIN`. Everything is measured
/// from the tab's left edge. The recording mark, when the page is using
/// a device, comes before the icon and is never left out: it takes its
/// room first, and the icon and it are centred together when they are
/// all the tab shows.
#[derive(Clone, Copy, Debug, PartialEq)]
struct TabLayout {
    /// The left edge of the recording mark; `None` when the page uses
    /// no device.
    dot_left: Option<f32>,
    /// The left edge of the icon slot; `None` when it is not drawn.
    icon_left: Option<f32>,
    /// The title's left edge and the room it has; `None` when it is not
    /// drawn.
    title: Option<(f32, f32)>,
    /// Whether the close control is drawn.
    close: bool,
}

fn tab_layout(width: f32, is_active: bool, hovered: bool, recording: bool) -> TabLayout {
    let close_left = width - TAB_PADDING_X + CLOSE_INSET - CLOSE_SIZE;
    let mut close = is_active || width >= TAB_CLOSE_MIN_WIDTH || hovered;
    // What the recording mark takes ahead of the icon.
    let lead = if recording { REC_DOT + REC_GAP } else { 0.0 };
    // The right end of what the icon and the title may use.
    let mut right = if close {
        close_left - TAB_ICON_GAP
    } else {
        width - TAB_PADDING_X
    };
    let mut icon = right - TAB_PADDING_X - lead >= FAVICON_SIZE;
    if !icon && !is_active {
        close = false;
        right = width - TAB_PADDING_X;
        icon = right - TAB_PADDING_X - lead >= FAVICON_SIZE;
    }
    let text_left = TAB_PADDING_X
        + lead
        + if icon {
            FAVICON_SIZE + TAB_ICON_GAP
        } else {
            0.0
        };
    let room = right - text_left;
    let title = (room >= TAB_TITLE_MIN).then_some((text_left, room));
    // The mark and the icon as one group: at the left padding, or in
    // the middle when the tab shows nothing else.
    let group = lead + if icon { FAVICON_SIZE } else { 0.0 };
    let group_left = if title.is_none() && !close {
        (width - group) / 2.0
    } else {
        TAB_PADDING_X
    };
    TabLayout {
        dot_left: recording.then_some(group_left),
        icon_left: icon.then_some(group_left + lead),
        title,
        close,
    }
}

/// How solid the recording mark is at `time` seconds: a slow fade from
/// solid down to a quarter and back, once every `REC_PERIOD_SECS`, as
/// a cosine so it lingers at both ends and never snaps.
fn recording_alpha(time: f64) -> f32 {
    let phase = (time / REC_PERIOD_SECS).fract() * std::f64::consts::TAU;
    (0.625 + 0.375 * phase.cos()) as f32
}

/// The recording mark in the slot starting at `left` on the centre
/// line `y`: a red dot fading out and in. Asks for the next frame, so
/// the fade runs while the mark is on screen.
fn recording_dot(ui: &Ui, left: f32, y: f32) -> egui::Shape {
    ui.ctx().request_repaint_after(Duration::from_millis(40));
    let alpha = recording_alpha(ui.input(|i| i.time));
    egui::Shape::circle_filled(
        Pos2::new(left + REC_DOT / 2.0, y),
        REC_DOT / 2.0,
        REC_RED.gamma_multiply(alpha),
    )
}

/// `ink` at `alpha`.
fn faded(ink: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(ink.r(), ink.g(), ink.b(), alpha)
}

/// One tab at `rect` (on the pixel grid): a rounded-top block filled
/// per its state with, laid out by [`tab_layout`], the favicon (a
/// throbber while the page loads, a globe for a page without one), the
/// title, faded out at its end when it does not fit, and the close
/// control. `id` is the tab's own, the same every frame, so a drag keeps
/// hold of it while the tab moves. Returns the tab's response (click,
/// drag, context menu) and whether the close control was clicked.
/// The active tab's shapes go to `late` instead of the painter, for
/// the row to paint over the other tabs.
#[allow(clippy::too_many_arguments)]
fn tab_widget(
    ui: &mut Ui,
    rect: Rect,
    id: Id,
    palette: &Palette,
    tab: TabState,
    title: &str,
    late: &mut Vec<egui::Shape>,
) -> (egui::Response, bool) {
    let TabState {
        is_active,
        is_selected,
        favicon,
        loading,
        deferred,
        recording,
    } = tab;
    let ppp = ui.painter().pixels_per_point();
    let px = 1.0 / ppp;
    let font = egui::FontId::new(TAB_FONT_SIZE, FontFamily::Proportional);
    let response = ui.interact(rect, id, Sense::click_and_drag());
    let fill = if is_active {
        palette.toolbar
    } else if is_selected {
        palette.tab_selected
    } else if response.hovered() || response.dragged() {
        palette.tab_hover
    } else {
        palette.tab_idle
    };
    let ink = palette.ink_on(fill);
    let alpha: u8 = if deferred { 140 } else { 255 };
    let text_color = faded(ink, alpha);
    let layout = tab_layout(
        rect.width(),
        is_active,
        response.hovered(),
        recording.is_some(),
    );
    let close_rect = Rect::from_center_size(
        Pos2::new(
            rect.right() - TAB_PADDING_X + CLOSE_INSET - CLOSE_SIZE / 2.0,
            rect.center().y,
        ),
        Vec2::splat(CLOSE_SIZE),
    );
    // Added after the tab, so it is on top and takes the pointer over it.
    let close = layout
        .close
        .then(|| ui.interact(close_rect, response.id.with("close"), Sense::click()));
    // The title, cut at the first glyph that does not fit; no ellipsis,
    // a fade over its end says the same without spending the room.
    let galley = layout.title.map(|(_, room)| {
        let mut job =
            egui::text::LayoutJob::simple_singleline(title.to_string(), font.clone(), text_color);
        job.wrap = egui::text::TextWrapping {
            max_width: room,
            max_rows: 1,
            break_anywhere: true,
            overflow_character: None,
        };
        ui.painter().layout_job(job)
    });
    let cut = galley.as_ref().is_some_and(|galley| galley.elided);

    if ui.is_rect_visible(rect) {
        let mut shapes: Vec<egui::Shape> = Vec::new();
        if is_active {
            shapes.extend(active_tab_body(rect, palette, px));
        } else {
            let outline = is_selected.then_some(palette.tab_outline);
            shapes.extend(inactive_tab_body(rect, fill, outline, px));
        }

        if let Some(left) = layout.dot_left {
            shapes.push(recording_dot(ui, rect.left() + left, rect.center().y));
        }
        if let Some(left) = layout.icon_left {
            let slot = Rect::from_min_size(
                Pos2::new(rect.left() + left, rect.center().y - FAVICON_SIZE / 2.0),
                Vec2::splat(FAVICON_SIZE),
            );
            if loading {
                shapes.push(throbber(ui, slot, text_color, is_active));
            } else if let Some(texture) = favicon {
                let icon = favicon::snap(slot, favicon::icon_px(FAVICON_SIZE, ppp), ppp);
                shapes.push(egui::Shape::image(
                    texture,
                    icon,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                ));
            } else {
                shapes.push(icons::shape(
                    ui.painter(),
                    Icon::Globe,
                    slot.center(),
                    FAVICON_SIZE,
                    faded(ink, alpha / 2),
                ));
            }
        }
        if let (Some((left, room)), Some(galley)) = (layout.title, galley) {
            let pos = Pos2::new(
                rect.left() + left,
                text_top_centered(ui.painter(), &font, rect.center().y),
            )
            .round_to_pixels(ppp);
            shapes.push(egui::Shape::galley(pos, galley, text_color));
            if cut {
                let fade = TAB_TITLE_FADE.min(room / 2.0);
                let right = rect.left() + left + room;
                shapes.push(title_fade(
                    Rect::from_min_max(
                        Pos2::new(right - fade, rect.top() + px),
                        Pos2::new(right, rect.bottom() - px),
                    ),
                    fill,
                ));
            }
        }

        if let Some(close) = &close {
            let centre = close_rect.center();
            if close.hovered() {
                let ring = if is_active {
                    Color32::from_black_alpha(28)
                } else {
                    palette.tab_hover
                };
                shapes.push(egui::Shape::circle_filled(centre, CLOSE_SIZE / 2.0, ring));
            }
            // On a tab just selected, still growing from an inactive
            // tab's width, the control comes in with the room for it.
            let reveal = if is_active {
                close_reveal(rect.width())
            } else {
                1.0
            };
            shapes.push(icons::shape(
                ui.painter(),
                Icon::Close,
                centre,
                icons::SIZE,
                text_color.gamma_multiply(reveal),
            ));
        }
        if is_active {
            late.extend(shapes);
        } else {
            ui.painter().extend(shapes);
        }
    }
    let close_clicked = close.is_some_and(|close| close.on_hover_text("Close tab").clicked());
    // The whole title, where the tab shows less of it; and what the
    // recording mark stands for.
    match recording {
        Some(using) => {
            response.clone().on_hover_text(format!("{title}\n{using}"));
        }
        None if cut || layout.title.is_none() => {
            response.clone().on_hover_text(title);
        }
        None => {}
    }
    (response, close_clicked)
}

/// The arc that turns in a loading tab's icon slot: three quarters of a
/// circle in `ink`, once around a second. Only the tab on show (`turning`)
/// asks for the next frame; a background tab's arc is drawn still, at the
/// start of its turn, and stands there until something else redraws the strip.
fn throbber(ui: &Ui, slot: Rect, ink: Color32, turning: bool) -> egui::Shape {
    use std::f32::consts::TAU;
    const STEPS: usize = 18;
    let turn = if turning {
        ui.ctx().request_repaint_after(Duration::from_millis(16));
        (ui.input(|i| i.time) % 1.0) as f32
    } else {
        0.0
    };
    let c = slot.center();
    let r = slot.width() / 2.0 - 2.5;
    let points: Vec<Pos2> = (0..=STEPS)
        .map(|i| {
            let a = TAU * (turn + 0.75 * i as f32 / STEPS as f32);
            Pos2::new(c.x + r * a.cos(), c.y + r * a.sin())
        })
        .collect();
    egui::Shape::line(points, Stroke::new(1.5_f32, ink))
}

/// A veil over the end of a title that does not fit: `fill` (the tab's
/// own) from clear at the left of `rect` to solid at its right, so the
/// text under it fades out.
fn title_fade(rect: Rect, fill: Color32) -> egui::Shape {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), Color32::TRANSPARENT);
    mesh.colored_vertex(rect.right_top(), fill);
    mesh.colored_vertex(rect.right_bottom(), fill);
    mesh.colored_vertex(rect.left_bottom(), Color32::TRANSPARENT);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    egui::Shape::mesh(mesh)
}

/// The glyph of a window control, drawn as lines so it never depends on
/// a font having the symbol.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ControlGlyph {
    Minimize,
    Maximize,
    Restore,
    Close,
}

/// One window control at the strip's right end: a flat button that fills
/// on hover (red for close, as the system's does) with its glyph drawn as
/// one-pixel strokes.
fn control_button(ui: &mut Ui, palette: &Palette, glyph: ControlGlyph) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(CONTROL_WIDTH, TAB_HEIGHT), Sense::click());
    if ui.is_rect_visible(rect) {
        let active = response.hovered() || response.is_pointer_button_down_on();
        let (fill, ink) = match (active, glyph) {
            (true, ControlGlyph::Close) => (Color32::from_rgb(196, 43, 28), Color32::WHITE),
            (true, _) => (palette.tab_hover, palette.text_on_strip),
            (false, _) => (Color32::TRANSPARENT, palette.text_on_strip),
        };
        let painter = ui.painter();
        painter.rect_filled(rect, 0.0, fill);
        let stroke = Stroke::new(1.0_f32, ink);
        let c = rect.center();
        let half = 5.0;
        match glyph {
            ControlGlyph::Minimize => {
                painter.line_segment(
                    [Pos2::new(c.x - half, c.y), Pos2::new(c.x + half, c.y)],
                    stroke,
                );
            }
            ControlGlyph::Maximize => {
                painter.rect_stroke(
                    Rect::from_center_size(c, Vec2::splat(2.0 * half)),
                    0.0,
                    stroke,
                    StrokeKind::Inside,
                );
            }
            ControlGlyph::Restore => {
                let front = Rect::from_min_size(
                    Pos2::new(c.x - half, c.y - half + 3.0),
                    Vec2::splat(2.0 * half - 3.0),
                );
                // The back window peeks out above and to the right.
                painter.line_segment(
                    [
                        Pos2::new(front.min.x + 3.0, front.min.y),
                        Pos2::new(front.min.x + 3.0, front.min.y - 3.0),
                    ],
                    stroke,
                );
                painter.line_segment(
                    [
                        Pos2::new(front.min.x + 3.0, front.min.y - 3.0),
                        Pos2::new(front.max.x + 3.0, front.min.y - 3.0),
                    ],
                    stroke,
                );
                painter.line_segment(
                    [
                        Pos2::new(front.max.x + 3.0, front.min.y - 3.0),
                        Pos2::new(front.max.x + 3.0, front.max.y - 3.0),
                    ],
                    stroke,
                );
                painter.line_segment(
                    [
                        Pos2::new(front.max.x + 3.0, front.max.y - 3.0),
                        Pos2::new(front.max.x, front.max.y - 3.0),
                    ],
                    stroke,
                );
                painter.rect_stroke(front, 0.0, stroke, StrokeKind::Inside);
            }
            ControlGlyph::Close => {
                painter.line_segment(
                    [
                        Pos2::new(c.x - half, c.y - half),
                        Pos2::new(c.x + half, c.y + half),
                    ],
                    stroke,
                );
                painter.line_segment(
                    [
                        Pos2::new(c.x - half, c.y + half),
                        Pos2::new(c.x + half, c.y - half),
                    ],
                    stroke,
                );
            }
        }
    }
    response
}

/// The disc behind a toolbar icon button, filled only under the
/// pointer, as Chromium's toolbar buttons are. The id is explicit: the
/// toolbar's widget count changes with the Stop button, which would
/// otherwise move the auto ids between frames.
fn icon_button_rect(ui: &mut Ui, palette: &Palette, id: Id) -> (Rect, egui::Response) {
    let (_, rect) = ui.allocate_space(Vec2::splat(ACTION_SIZE));
    let response = ui.interact(rect, id, Sense::click());
    let hovered = response.hovered() || response.is_pointer_button_down_on();
    if hovered && ui.is_rect_visible(rect) {
        ui.painter()
            .circle_filled(rect.center(), ACTION_SIZE / 2.0, palette.hover);
    }
    (rect, response)
}

/// A glyph as a button on a popup's surface (the find bar, a popover,
/// the status line), where the toolbar's palette does not reach: a disc
/// `side` points across in the style's own hover fill under the
/// pointer; faded and inert when `enabled` is false.
fn popup_glyph_button(ui: &mut Ui, icon: Icon, side: f32, enabled: bool) -> egui::Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(side), sense);
    paint_glyph_button(ui, rect, response, icon, side, enabled)
}

/// The status area's dismiss button: a close glyph in a disc, its response
/// under `("status-dismiss", window)`, so a scene can find where it was drawn.
fn dismiss_button(ui: &mut Ui, window: WindowId) -> egui::Response {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(POPUP_SMALL_ACTION), Sense::hover());
    let response = ui.interact(rect, Id::new(("status-dismiss", window)), Sense::click());
    paint_glyph_button(ui, rect, response, Icon::Close, POPUP_SMALL_ACTION, true)
}

/// Paints the glyph button of `side` points at `rect` for `response`, and
/// hands the response back: the disc under the pointer when enabled.
fn paint_glyph_button(
    ui: &mut Ui,
    rect: Rect,
    response: egui::Response,
    icon: Icon,
    side: f32,
    enabled: bool,
) -> egui::Response {
    if ui.is_rect_visible(rect) {
        let text = ui.visuals().text_color();
        if enabled && (response.hovered() || response.is_pointer_button_down_on()) {
            let fill = ui.visuals().widgets.hovered.bg_fill;
            ui.painter().circle_filled(rect.center(), side / 2.0, fill);
        }
        let ink = if enabled { text } else { faded(text, 72) };
        icons::paint(ui.painter(), icon, rect.center(), icons::SIZE, ink);
    }
    response
}

/// The status text laid out to `width` points: it wraps at word boundaries,
/// and a word too long for a line (a path) is broken where it must be, so
/// that no part of it is cut.
fn status_galley(ui: &Ui, text: &str, width: f32) -> std::sync::Arc<egui::Galley> {
    let font = egui::TextStyle::Small.resolve(ui.style());
    let color = ui.visuals().text_color();
    let job = egui::text::LayoutJob::simple(text.to_string(), font, color, width);
    ui.painter().layout_job(job)
}

/// Shows `galley` (see [`status_galley`]). At most half the window's height
/// is shown; past that it scrolls, and its scroll bar is hidden so that the
/// text keeps the width it was given.
fn status_text(ui: &mut Ui, galley: std::sync::Arc<egui::Galley>, width: f32, window_height: f32) {
    let color = ui.visuals().text_color();
    egui::ScrollArea::vertical()
        .max_width(width)
        .max_height(window_height / 2.0)
        // A scroll area is at least 64 points high by default, which made
        // one line of text a taller row than the label it replaced.
        .min_scrolled_height(0.0)
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .show(ui, |ui| {
            let (rect, _) = ui.allocate_exact_size(galley.size(), Sense::hover());
            ui.painter().galley(rect.min, galley, color);
        });
}

/// Back, Forward, Reload and Stop: a glyph in a disc that fills under
/// the pointer; faded and inert when `enabled` is false.
fn nav_button(
    ui: &mut Ui,
    palette: &Palette,
    window: &Window,
    glyph: Icon,
    enabled: bool,
) -> egui::Response {
    let id = Id::new(("nav", glyph, window.id));
    let (rect, response) = if enabled {
        icon_button_rect(ui, palette, id)
    } else {
        let (_, rect) = ui.allocate_space(Vec2::splat(ACTION_SIZE));
        (rect, ui.interact(rect, id, Sense::hover()))
    };
    if ui.is_rect_visible(rect) {
        let ink = if enabled {
            ui.visuals().text_color()
        } else {
            faded(ui.visuals().text_color(), 72)
        };
        icons::paint(ui.painter(), glyph, rect.center(), icons::SIZE, ink);
    }
    response
}

/// The strip's "+": the plus in a disc that fills under the pointer,
/// in the strip's text colour.
fn plus_button(ui: &mut Ui, palette: &Palette, window: &Window) -> egui::Response {
    let id = Id::new(("new-tab", window.id));
    let (_, rect) = ui.allocate_space(Vec2::new(MENU_WIDTH, TAB_HEIGHT));
    let response = ui.interact(rect, id, Sense::click());
    if ui.is_rect_visible(rect) {
        let c = rect.center();
        if response.hovered() || response.is_pointer_button_down_on() {
            ui.painter()
                .circle_filled(c, ACTION_SIZE / 2.0, palette.tab_hover);
        }
        icons::paint(
            ui.painter(),
            Icon::Plus,
            c,
            icons::SIZE,
            palette.text_on_strip,
        );
    }
    response
}

/// The "Restart to update" pill at the toolbar's right end, shown while
/// a downloaded build waits for the restart. Its own fill, not the
/// swatch's, so it stands out on every profile's chrome.
fn update_pill(ui: &mut Ui, window: &Window) -> egui::Response {
    let id = Id::new(("update-pill", window.id));
    let text = ui.painter().layout_no_wrap(
        "Restart to update".to_string(),
        TextStyle::Button.resolve(ui.style()),
        Color32::WHITE,
    );
    let size = Vec2::new(text.size().x + 2.0 * TAB_PADDING_X, ACTION_SIZE);
    let (_, rect) = ui.allocate_space(size);
    let response = ui.interact(rect, id, Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if response.hovered() || response.is_pointer_button_down_on() {
            UPDATE_PILL_HOVER
        } else {
            UPDATE_PILL
        };
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(ACTION_SIZE as u8 / 2), fill);
        let pos = rect.center() - text.size() / 2.0;
        painter.galley(pos, text, Color32::WHITE);
    }
    response
}

/// The extensions menu button: a puzzle piece in outline, as the star
/// is while a page is not bookmarked.
fn puzzle_button(ui: &mut Ui, palette: &Palette, window: &Window) -> egui::Response {
    let id = Id::new(("extensions-menu", window.id));
    let (rect, response) = icon_button_rect(ui, palette, id);
    if ui.is_rect_visible(rect) {
        let ink = ui.visuals().text_color();
        icons::paint(ui.painter(), Icon::Puzzle, rect.center(), icons::SIZE, ink);
    }
    response
}

/// The tooltip of an extension's toolbar button: its action's title,
/// or the extension's name when the action has none.
pub(crate) fn action_tooltip(extension: &Extension) -> String {
    extension
        .action_title
        .clone()
        .unwrap_or_else(|| extension.name.clone())
}

/// An extension's icon in `slot`, fitted to the pixels it covers, or,
/// for an extension without one (or one the list lacks, `None`), the
/// initial of `name` in a disc of the profile's colour.
fn paint_extension_icon(
    ui: &Ui,
    state: &mut ChromeState,
    palette: &Palette,
    extension: Option<&Extension>,
    name: &str,
    slot: Rect,
) {
    let ppp = ui.painter().pixels_per_point();
    let px = favicon::icon_px(slot.width(), ppp);
    let texture = match extension {
        Some(extension) => extension_icon_texture(ui, state, extension, px),
        None => None,
    };
    match texture {
        Some(texture) => {
            let id = texture.id();
            ui.painter().image(
                id,
                favicon::snap(slot, px, ppp),
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        None => {
            let initial: String = name.chars().take(1).collect();
            let painter = ui.painter();
            painter.circle_filled(slot.center(), slot.width() / 2.0, palette.strip);
            painter.text(
                slot.center(),
                Align2::CENTER_CENTER,
                initial.to_uppercase(),
                TextStyle::Small.resolve(ui.style()),
                palette.text_on_strip,
            );
        }
    }
}

/// One pinned extension's action button: its icon, or its initial when it
/// has none, with the action's title as the tooltip. An action without a
/// popup gets the same button; the click goes to the extension. The
/// button's rect is recorded so the window can anchor the popup to it.
fn action_button(
    ui: &mut Ui,
    state: &mut ChromeState,
    palette: &Palette,
    window: &Window,
    extension: &Extension,
) -> egui::Response {
    let id = Id::new(("extension-action", window.id, &extension.id));
    let (rect, response) = icon_button_rect(ui, palette, id);
    state.action_anchors.insert(extension.id.clone(), rect);
    if ui.is_rect_visible(rect) {
        let slot = Rect::from_center_size(rect.center(), Vec2::splat(ACTION_ICON));
        paint_extension_icon(ui, state, palette, Some(extension), &extension.name, slot);
    }
    response.on_hover_text(action_tooltip(extension))
}

/// Where the parts of the side panel's header sit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PanelHeaderLayout {
    /// The extension's icon: a toolbar action's size.
    pub icon: Rect,
    /// The room for the extension's name, the header's whole height.
    pub title: Rect,
    /// The close control's disc, and what a click must land in.
    pub close: Rect,
}

/// The header's parts in `header` (`PanelRects::header`): the icon at
/// the left, the close control at the right, the name between them, all
/// centred on the row. A header too narrow for a name gives it no
/// width.
pub(crate) fn side_panel_header_layout(header: Rect) -> PanelHeaderLayout {
    let y = header.center().y;
    let icon = Rect::from_center_size(
        Pos2::new(
            header.left() + theme::SIDE_PANEL_PADDING + ACTION_ICON / 2.0,
            y,
        ),
        Vec2::splat(ACTION_ICON),
    );
    let close = Rect::from_center_size(
        Pos2::new(
            header.right() - theme::SIDE_PANEL_PADDING / 2.0 - theme::SIDE_PANEL_CLOSE / 2.0,
            y,
        ),
        Vec2::splat(theme::SIDE_PANEL_CLOSE),
    );
    let left = icon.right() + theme::SIDE_PANEL_GAP;
    let right = (close.left() - theme::SIDE_PANEL_GAP).max(left);
    let title = Rect::from_min_max(
        Pos2::new(left, header.top()),
        Pos2::new(right, header.bottom()),
    );
    PanelHeaderLayout { icon, title, close }
}

/// What the header calls `panel`: its extension's name, or the
/// extension's id when `extensions` lacks it (removed while its panel
/// is open) or its name is blank.
pub(crate) fn side_panel_title(panel: &SidePanel, extensions: &[Extension]) -> String {
    extensions
        .iter()
        .find(|extension| extension.id == panel.extension)
        .map(|extension| extension.name.trim())
        .filter(|name| !name.is_empty())
        .unwrap_or(panel.extension.as_str())
        .to_string()
}

/// The header's name as one row no wider than `room`, cut with an
/// ellipsis when it is longer.
pub(crate) fn side_panel_title_job(
    title: &str,
    font: FontId,
    ink: Color32,
    room: f32,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::simple_singleline(title.to_string(), font, ink);
    job.wrap = egui::text::TextWrapping::truncate_at_width(room);
    job
}

/// The shades the side panel's header is painted in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PanelHeaderColours {
    /// The header's fill: the toolbar's, which it continues down the
    /// panel's side.
    pub fill: Color32,
    /// The name and the close glyph: the ink that reads on that fill.
    pub ink: Color32,
    /// The hairline under the header and between page and panel: the
    /// strip's edge, the line the chrome draws against the toolbar's
    /// fill.
    pub line: Color32,
    /// The disc behind the close control under the pointer: a toolbar
    /// button's.
    pub hover: Color32,
}

pub(crate) fn side_panel_header_colours(palette: &Palette) -> PanelHeaderColours {
    PanelHeaderColours {
        fill: palette.toolbar,
        ink: palette.ink_on(palette.toolbar),
        line: palette.strip_edge,
        hover: palette.hover,
    }
}

/// What the header answers: a click on the close control closes the
/// panel `window` shows, anything else is nothing.
pub(crate) fn side_panel_header_answer(close_clicked: bool, window: WindowId) -> Vec<Command> {
    if close_clicked {
        vec![Command::CloseSidePanel { window }]
    } else {
        Vec::new()
    }
}

/// The side panel's header, over `rects.header`: the icon and name of
/// the extension whose panel shows, looked up in `extensions` by the
/// panel's id (an extension the list lacks is named by its id), and a
/// close control. One hairline runs under the header and one down the
/// panel's left edge, between page and panel, over the first pixel
/// column of header and view; so this is called after the panel's view
/// is painted. The shell calls it only for the rectangles
/// `routing::split_content` returned: never in full screen, nor on an
/// engine without side panels (`routing::panel_shown`). Returns
/// `CloseSidePanel` when the close control was clicked.
pub fn draw_side_panel_header(
    ui: &mut Ui,
    state: &mut ChromeState,
    rects: &PanelRects,
    color: ChromeColor,
    window: WindowId,
    panel: &SidePanel,
    extensions: &[Extension],
) -> Vec<Command> {
    let palette = Palette::new(color, ui.visuals().dark_mode);
    let colours = side_panel_header_colours(&palette);
    let header = rects.header;
    let layout = side_panel_header_layout(header);
    let extension = extensions.iter().find(|e| e.id == panel.extension);
    let title = side_panel_title(panel, extensions);
    let ppp = ui.painter().pixels_per_point();
    let px = 1.0 / ppp;
    // The id is explicit, like a toolbar button's: nothing else in the
    // window's root `Ui` is allocated in order.
    let close = ui.interact(
        layout.close,
        Id::new(("side-panel-close", window)),
        Sense::click(),
    );
    if ui.is_rect_visible(header) {
        ui.painter().rect_filled(header, 0.0, colours.fill);
        paint_extension_icon(ui, state, &palette, extension, &title, layout.icon);
        if layout.title.width() >= TAB_TITLE_MIN {
            let font = TextStyle::Body.resolve(ui.style());
            let galley = ui.painter().layout_job(side_panel_title_job(
                &title,
                font.clone(),
                colours.ink,
                layout.title.width(),
            ));
            let cut = galley.elided;
            let pos = Pos2::new(
                layout.title.left(),
                text_top_centered(ui.painter(), &font, header.center().y),
            )
            .round_to_pixels(ppp);
            ui.painter().galley(pos, galley, colours.ink);
            // The whole name, where the header shows less of it.
            if cut {
                ui.interact(
                    layout.title,
                    Id::new(("side-panel-title", window)),
                    Sense::hover(),
                )
                .on_hover_text(&title);
            }
        }
        let centre = layout.close.center();
        if close.hovered() || close.is_pointer_button_down_on() {
            ui.painter()
                .circle_filled(centre, theme::SIDE_PANEL_CLOSE / 2.0, colours.hover);
        }
        icons::paint(ui.painter(), Icon::Close, centre, icons::SIZE, colours.ink);
        // One pixel each: the header's last row, and the panel's first
        // column from the header's top to the view's foot.
        let line = Stroke::new(px, colours.line);
        let under = strip_edge_y(header.bottom(), ppp);
        ui.painter().line_segment(
            [
                Pos2::new(header.left(), under),
                Pos2::new(header.right(), under),
            ],
            line,
        );
        let edge = header.left().round_to_pixels(ppp) + 0.5 * px;
        ui.painter().line_segment(
            [
                Pos2::new(edge, header.top()),
                Pos2::new(edge, rects.view.bottom()),
            ],
            line,
        );
    }
    let clicked = close.on_hover_text("Close side panel").clicked();
    side_panel_header_answer(clicked, window)
}

/// Replace the page area with an error panel. Returns true if the user
/// asked to reload.
pub fn draw_crash_panel(ui: &mut Ui, rect: Rect, reason: &str) -> bool {
    let mut reload = false;
    // The page is not blitted while crashed, so the panel fills its own
    // area; nothing else paints there.
    ui.painter().rect_filled(rect, 0.0, ui.visuals().panel_fill);
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
        ui.vertical_centered(|ui| {
            ui.add_space(40.0);
            ui.heading("This tab crashed");
            ui.label(reason);
            ui.add_space(12.0);
            if ui.button("Reload").clicked() {
                reload = true;
            }
        });
    });
    reload
}

/// The widest the error page's text runs.
const FAILURE_WIDTH: f32 = 480.0;

/// How far the error page's address and small print keep their ink.
const FAILURE_MUTED: f32 = 0.7;

/// The error page's first button.
const TRY_AGAIN: &str = "Try Again";

/// The most characters of a site's name the error page's search button
/// shows.
const FAILURE_SEARCH_MAX_CHARS: usize = 40;

/// Replace the page area with the error page of a load that failed: what
/// happened in plain words, the address, what to do, and the engine's
/// name for the error in small print. Returns what the user picked: the
/// load again, or a search for a name no site has, which is sent nowhere
/// until the button is clicked.
pub fn draw_load_failure(
    ui: &mut Ui,
    rect: Rect,
    tab: TabId,
    failure: &LoadFailure,
) -> Option<Command> {
    let mut picked = None;
    ui.painter().rect_filled(rect, 0.0, ui.visuals().panel_fill);
    let width = (rect.width() - 48.0).clamp(80.0, FAILURE_WIDTH);
    let column = Rect::from_min_max(
        Pos2::new(rect.center().x - width / 2.0, rect.top()),
        Pos2::new(rect.center().x + width / 2.0, rect.bottom()),
    );
    let builder = egui::UiBuilder::new()
        .id_salt("load-failure")
        .max_rect(column);
    ui.scope_builder(builder, |ui| {
        ui.set_clip_rect(rect.intersect(ui.clip_rect()));
        // Every shade is the ink's over the page's own fill, so the
        // buttons and the small print stand out on any profile's colour.
        let fill = ui.visuals().panel_fill;
        let ink = ui.visuals().strong_text_color();
        let muted = blend(fill, ink, FAILURE_MUTED);
        let widgets = &mut ui.visuals_mut().widgets;
        widgets.inactive.weak_bg_fill = blend(fill, ink, 0.12);
        widgets.hovered.weak_bg_fill = blend(fill, ink, 0.20);
        widgets.active.weak_bg_fill = blend(fill, ink, 0.28);
        ui.vertical_centered(|ui| {
            ui.add_space((rect.height() * 0.25).max(16.0));
            ui.label(
                egui::RichText::new(failure.heading())
                    .heading()
                    .size(24.0)
                    .color(ink),
            );
            ui.add_space(8.0);
            if let Some(hint) = failure.hint() {
                ui.label(egui::RichText::new(hint).color(ink));
                ui.add_space(4.0);
            }
            ui.add(
                egui::Label::new(egui::RichText::new(failure.url.as_str()).color(muted)).truncate(),
            );
            ui.add_space(16.0);
            let search = failure.search().map(|query| {
                let name = truncate(query, FAILURE_SEARCH_MAX_CHARS);
                (query, format!("Search for \u{201c}{name}\u{201d}"))
            });
            // The buttons side by side in the middle, or one under the
            // other where the page is too narrow for both.
            let button_width = |text: &str| {
                let font = egui::TextStyle::Button.resolve(ui.style());
                let galley = ui
                    .painter()
                    .layout_no_wrap(text.to_string(), font, Color32::BLACK);
                galley.size().x + 2.0 * ui.spacing().button_padding.x
            };
            let gap = ui.spacing().item_spacing.x;
            let both = button_width(TRY_AGAIN)
                + search
                    .as_ref()
                    .map_or(0.0, |(_, label)| gap + button_width(label));
            let mut buttons = |ui: &mut Ui| {
                if ui.button(TRY_AGAIN).clicked() {
                    picked = Some(Command::Reload(tab));
                }
                if let Some((query, label)) = &search
                    && ui.button(label).clicked()
                {
                    picked = Some(Command::Search {
                        tab,
                        query: query.to_string(),
                    });
                }
            };
            if both <= width {
                ui.horizontal(|ui| {
                    ui.add_space((width - both) / 2.0);
                    buttons(ui);
                });
            } else {
                buttons(ui);
            }
            if !failure.detail.is_empty() {
                ui.add_space(16.0);
                ui.label(egui::RichText::new(&failure.detail).small().color(muted));
            }
        });
    });
    picked
}

/// The size a line drawn at `trial` points must shrink to so that its
/// width, `width_at_trial`, fits `max_width`; never below 18 points,
/// never larger than the trial.
pub(crate) fn fit_size(trial: f32, width_at_trial: f32, max_width: f32) -> f32 {
    if width_at_trial <= 0.0 || width_at_trial <= max_width {
        trial
    } else {
        (trial * max_width / width_at_trial).max(18.0)
    }
}

/// How far the muted lines keep their ink: a share of it, the rest the
/// fill under them.
const BLOCK_MUTED: f32 = 0.85;

/// The bands the block page's curve is painted in: more than the strip's
/// eight, since the page is hundreds of pixels tall.
const BLOCK_BANDS: u32 = 24;

/// Where the block page's three lines (the tab's line, the site, the
/// hint) sit, as points below the page's top edge, given each line's
/// laid-out height. The tab's line sits just above the middle.
pub(crate) fn block_page_tops(page_height: f32, heights: [f32; 3]) -> [f32; 3] {
    let [line, site, _] = heights;
    let line_top = page_height / 2.0 - line / 2.0 - 20.0;
    let site_top = line_top + line + 18.0;
    let hint_top = site_top + site + 6.0;
    [line_top, site_top, hint_top]
}

/// The fraction of the page's height at which its colour has finished
/// easing into the toolbar's: the top of the tab's line. The text then
/// stands on the toolbar's fill, not on the part of the ramp whose
/// luminance runs through the middle, where no one ink reads on both
/// ends of a line.
pub(crate) fn block_page_ease_end(page_height: f32, tops: [f32; 3]) -> f32 {
    if page_height <= 0.0 {
        return 1.0;
    }
    (tops[0] / page_height).clamp(0.01, 1.0)
}

/// The page's fill `y` points below its top edge: the strip's curve, over
/// the page and easing into the toolbar's fill by `ease_end`.
pub(crate) fn block_page_fill(
    palette: &Palette,
    page_height: f32,
    ease_end: f32,
    y: f32,
) -> Color32 {
    palette.strip_at(y / page_height.max(1.0) / ease_end)
}

/// The colours of the block page's lines, in the order of `tops`. Each
/// line's ink is the one that reads on the fill under its middle; the
/// two lines beneath are that ink muted towards the fill.
pub(crate) fn block_page_colours(
    palette: &Palette,
    page_height: f32,
    ease_end: f32,
    tops: [f32; 3],
    heights: [f32; 3],
) -> [Color32; 3] {
    std::array::from_fn(|i| {
        let mid = tops[i] + heights[i] / 2.0;
        let fill = block_page_fill(palette, page_height, ease_end, mid);
        let ink = palette.ink_on(fill);
        if i == 0 {
            ink
        } else {
            blend(fill, ink, BLOCK_MUTED)
        }
    })
}

/// Replace the page area with the block page: the profile's colour
/// easing into the toolbar's as the strip does, the tab's line large
/// in the middle, and the site named beneath with where to unblock
/// it. Nothing on it is a control; the page behind is `about:blank`.
/// The ease finishes at the top of the tab's line
/// ([`block_page_ease_end`]): the painted curve reaches the toolbar's
/// fill there and stays, so the line's ink stands on that fill.
pub fn draw_blocked_page(ui: &mut Ui, rect: Rect, color: ChromeColor, page: &BlockedPage) {
    let palette = Palette::new(color, ui.visuals().dark_mode);
    let painter = ui.painter();
    let medium = FontFamily::Name(theme::MEDIUM.into());
    let line_font = |size: f32| FontId::new(size, medium.clone());
    let site_font = FontId::new(15.0, FontFamily::Proportional);
    let hint_font = FontId::new(12.0, FontFamily::Proportional);
    let text = page.text().to_string();
    let site_text = format!("{} is blocked on this profile", page.site);
    let hint_text = "Unblock it under Settings \u{203a} Blocked sites".to_string();

    // The line, as large as the width allows, and the lines beneath it,
    // measured first: where they sit decides the strip's curve and the
    // colours they are drawn in.
    const TRIAL: f32 = 64.0;
    let trial = painter.layout_no_wrap(text.clone(), line_font(TRIAL), Color32::BLACK);
    let size = fit_size(TRIAL, trial.size().x, (rect.width() - 48.0).max(80.0));
    let heights = [
        painter
            .layout_no_wrap(text.clone(), line_font(size), Color32::BLACK)
            .size()
            .y,
        painter
            .layout_no_wrap(site_text.clone(), site_font.clone(), Color32::BLACK)
            .size()
            .y,
        painter
            .layout_no_wrap(hint_text.clone(), hint_font.clone(), Color32::BLACK)
            .size()
            .y,
    ];
    let tops = block_page_tops(rect.height(), heights);
    let ease_end = block_page_ease_end(rect.height(), tops);
    let [line_ink, site_ink, hint_ink] =
        block_page_colours(&palette, rect.height(), ease_end, tops, heights);

    // The curve, in BLOCK_BANDS bands down to where it ends, then the
    // toolbar's fill to the bottom.
    painter.add(egui::Shape::mesh(gradient_mesh(
        rect,
        &palette,
        BLOCK_BANDS,
        ease_end,
    )));

    let line = painter.layout_no_wrap(text, line_font(size), line_ink);
    let line_pos = Pos2::new(rect.center().x - line.size().x / 2.0, rect.top() + tops[0]);
    painter.galley(line_pos, line, line_ink);

    let site = painter.layout_no_wrap(site_text, site_font, site_ink);
    let site_pos = Pos2::new(rect.center().x - site.size().x / 2.0, rect.top() + tops[1]);
    painter.galley(site_pos, site, site_ink);

    let hint = painter.layout_no_wrap(hint_text, hint_font, hint_ink);
    let hint_pos = Pos2::new(rect.center().x - hint.size().x / 2.0, rect.top() + tops[2]);
    painter.galley(hint_pos, hint, hint_ink);
}

/// Turn address-bar text into a URL. Bare domains get `https://`. `localhost`,
/// bare IPv4 addresses, and `host:port` get `http://`. `javascript:` URLs
/// are refused. Returns `None` for text that is not a URL (text that is not
/// a URL is a search, which the caller resolves against the search engine).
pub fn location_input_to_url(input: &str) -> Option<Url> {
    let text = input.trim();
    if text.is_empty() {
        return None;
    }
    match Url::parse(text) {
        Ok(url) if url.scheme() == "javascript" => None,
        // "localhost:8080" and "example.com:8080" parse as scheme + path.
        Ok(url)
            if url.host_str().is_none()
                && (url.scheme() == "localhost" || url.scheme().contains('.')) =>
        {
            with_default_scheme(text)
        }
        Ok(url) => Some(url),
        Err(ParseError::RelativeUrlWithoutBase) if looks_like_host(text) => {
            with_default_scheme(text)
        }
        Err(_) => None,
    }
}

/// `text` with the scheme `default_scheme` picks for it, parsed.
fn with_default_scheme(text: &str) -> Option<Url> {
    Url::parse(&format!("{}://{text}", default_scheme(text))).ok()
}

/// `http` for `localhost`, bare IPv4 addresses, and `host:port`; `https` for
/// everything else.
fn default_scheme(text: &str) -> &'static str {
    let (host, port) = split_port(authority(text));
    if host == "localhost" || host.parse::<Ipv4Addr>().is_ok() || port.is_some() {
        "http"
    } else {
        "https"
    }
}

fn looks_like_host(text: &str) -> bool {
    let (host, _) = split_port(authority(text));
    !text.contains(char::is_whitespace)
        && !text.starts_with('.')
        && (host == "localhost" || host.contains('.'))
}

/// The part of address-bar text before any path, query, or fragment, such as
/// `host` or `host:port`.
fn authority(text: &str) -> &str {
    text.split(['/', '?', '#']).next().unwrap_or(text)
}

/// Splits `host:port` when the part after the last colon is all digits.
fn split_port(authority: &str) -> (&str, Option<&str>) {
    match authority.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => {
            (host, Some(port))
        }
        _ => (authority, None),
    }
}

fn sync_address_text(state: &mut ChromeState, tab: TabId, url: &Url) {
    let tab_changed = state.shown_tab != Some(tab);
    let url_changed = state.shown_url.as_ref() != Some(url);
    if tab_changed || (url_changed && !state.address_dirty) {
        state.address_text = url.to_string();
        state.address_dirty = false;
        state.suggest.completion = None;
    }
    state.shown_tab = Some(tab);
    state.shown_url = Some(url.clone());
}

/// Put the caret at the end of the text in the field `id`, for a text
/// put there from outside (a picked suggestion).
pub(crate) fn caret_to_end(ui: &Ui, id: Id, len: usize) {
    use egui::text::{CCursor, CCursorRange};
    use egui::text_edit::TextEditState;
    if let Some(mut edit) = TextEditState::load(ui.ctx(), id) {
        edit.cursor
            .set_char_range(Some(CCursorRange::one(CCursor::new(len))));
        edit.store(ui.ctx(), id);
    }
}

fn select_all(ui: &Ui, id: Id, len: usize) {
    select_range(ui, id, 0, len);
}

/// Select the characters `from..to` in the field `id`, for text put
/// there from outside that the next keystroke should replace (the
/// completion the launcher fills in ahead of the typist).
pub(crate) fn select_range(ui: &Ui, id: Id, from: usize, to: usize) {
    use egui::text::{CCursor, CCursorRange};
    use egui::text_edit::TextEditState;
    if let Some(mut edit) = TextEditState::load(ui.ctx(), id) {
        edit.cursor.set_char_range(Some(CCursorRange::two(
            CCursor::new(from),
            CCursor::new(to),
        )));
        edit.store(ui.ctx(), id);
    }
}

/// The texture of `image` fitted to `px` pixels, kept in `cache` under
/// `key`: uploaded (as `name`) on first use and again when the image or
/// the size changes.
fn icon_texture<'a, K: std::hash::Hash + Eq>(
    ui: &Ui,
    cache: &'a mut HashMap<K, CachedFavicon>,
    key: K,
    name: &str,
    image: &RgbaImage,
    px: u32,
) -> &'a TextureHandle {
    use std::collections::hash_map::Entry;
    let fresh = cache
        .get(&key)
        .is_some_and(|cached| cached.is_for(image, px));
    let upload = || CachedFavicon {
        width: image.width,
        height: image.height,
        rgba: image.rgba.clone(),
        px,
        texture: ui
            .ctx()
            .load_texture(name, favicon::fit(image, px), TextureOptions::LINEAR),
    };
    let cached = match cache.entry(key) {
        Entry::Occupied(entry) => {
            let cached = entry.into_mut();
            if !fresh {
                *cached = upload();
            }
            cached
        }
        Entry::Vacant(entry) => entry.insert(upload()),
    };
    &cached.texture
}

/// The texture of a tab's favicon fitted to `px` pixels, uploaded on
/// first use and again when the engine reports a different icon or the
/// size changes.
fn favicon_texture<'a>(
    ui: &Ui,
    state: &'a mut ChromeState,
    tab: TabId,
    favicon: Option<&Favicon>,
    px: u32,
) -> Option<&'a TextureHandle> {
    let favicon = favicon?;
    Some(icon_texture(
        ui,
        &mut state.favicons,
        tab,
        &format!("favicon-{}", tab.0),
        favicon,
        px,
    ))
}

/// The texture of a pinned extension's icon fitted to `px` pixels,
/// uploaded on first use and again when the engine reports a different
/// icon or the size changes.
fn extension_icon_texture<'a>(
    ui: &Ui,
    state: &'a mut ChromeState,
    extension: &Extension,
    px: u32,
) -> Option<&'a TextureHandle> {
    let icon = extension.icon.as_ref()?;
    Some(icon_texture(
        ui,
        &mut state.extension_icons,
        extension.id.clone(),
        &format!("extension-{}", extension.id),
        icon,
        px,
    ))
}

impl CachedFavicon {
    /// True if this texture was uploaded from `image`'s pixels at `px`.
    /// The model replaces the `Arc` whenever the engine reports a new
    /// icon, so the pointer comparison is exact and costs nothing per
    /// frame.
    fn is_for(&self, image: &RgbaImage, px: u32) -> bool {
        self.width == image.width
            && self.height == image.height
            && self.px == px
            && Arc::ptr_eq(&self.rgba, &image.rgba)
    }
}

pub(crate) fn truncate(text: &str, max_chars: usize) -> String {
    let mut out: String = text.chars().take(max_chars).collect();
    if text.chars().count() > max_chars {
        out.push('…');
    }
    out
}

/// A label with its shortcut, like "New tab (Cmd+T)".
fn hint(keymap: &Keymap, kind: CommandKind, label: &str) -> String {
    match keymap.chord_for(kind) {
        Some(chord) => format!("{label} ({})", describe_chord(chord)),
        None => label.to_string(),
    }
}

/// A readable name for a chord: modifiers in Ctrl, Alt, Shift, Cmd order,
/// then the key, like "Ctrl+Shift+]" (the stored form is
/// `KeyChord`'s `Display`, which names the key code instead).
pub fn describe_chord(chord: KeyChord) -> String {
    use keyboard_types::Modifiers;
    let mut parts: Vec<String> = Vec::new();
    if chord.modifiers.contains(Modifiers::CONTROL) {
        parts.push("Ctrl".to_string());
    }
    if chord.modifiers.contains(Modifiers::ALT) {
        parts.push(
            if cfg!(target_os = "macos") {
                "Option"
            } else {
                "Alt"
            }
            .to_string(),
        );
    }
    if chord.modifiers.contains(Modifiers::SHIFT) {
        parts.push("Shift".to_string());
    }
    if chord.modifiers.contains(Modifiers::META) {
        parts.push(
            if cfg!(target_os = "macos") {
                "Cmd"
            } else {
                "Win"
            }
            .to_string(),
        );
    }
    parts.push(key_name(chord.code));
    parts.join("+")
}

fn key_name(code: Code) -> String {
    let name = match code {
        Code::BracketLeft => "[",
        Code::BracketRight => "]",
        Code::Comma => ",",
        Code::Period => ".",
        Code::ArrowLeft => "Left",
        Code::ArrowRight => "Right",
        Code::ArrowUp => "Up",
        Code::ArrowDown => "Down",
        Code::Escape => "Esc",
        Code::PageUp => "PgUp",
        Code::PageDown => "PgDn",
        Code::Backspace => "Backspace",
        Code::Delete => "Del",
        Code::Insert => "Ins",
        Code::Space => "Space",
        Code::Enter => "Enter",
        Code::Minus => "-",
        Code::Equal => "=",
        Code::Semicolon => ";",
        Code::Quote => "'",
        Code::Backquote => "`",
        Code::Backslash => "\\",
        Code::Slash => "/",
        other => {
            let debug = format!("{other:?}");
            return debug
                .strip_prefix("Key")
                .or_else(|| debug.strip_prefix("Digit"))
                .map(str::to_string)
                .or_else(|| {
                    debug
                        .strip_prefix("Numpad")
                        .map(|rest| format!("Num {rest}"))
                })
                .unwrap_or(debug);
        }
    };
    name.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::routing::split_content;
    use osmena_core::extension::ExtensionCommand;

    #[test]
    fn the_status_area_says_a_notice_as_written_and_an_engine_error_first() {
        let idle = UpdateStatus::Idle;
        assert_eq!(
            status_line(
                None,
                Some("This profile was restarted after a fault."),
                &idle,
                "",
                "Brand"
            ),
            (
                Some("This profile was restarted after a fault.".to_string()),
                Some(Command::DismissNotice)
            ),
            "no \"Engine error:\" in front of it"
        );
        assert_eq!(
            status_line(Some("lost backend"), Some("restarted"), &idle, "", "Brand"),
            (
                Some("Engine error: lost backend".to_string()),
                Some(Command::DismissEngineError)
            )
        );
        assert_eq!(
            status_line(None, None, &idle, "https://a.example/", "Brand"),
            (Some("https://a.example/".to_string()), None)
        );
        assert_eq!(status_line(None, None, &idle, "", "Brand"), (None, None));
    }

    #[test]
    fn the_diagnostics_panel_takes_every_key_and_holds_the_pointer() {
        let mut state = ChromeState::default();
        assert!(!state.takes_every_key());
        assert!(!state.popup_open());
        state.open_diagnostics();
        assert!(state.takes_every_key());
        assert!(state.popup_open());
        assert!(state.diagnostics_open());
        state.toggle_diagnostics();
        assert!(!state.takes_every_key());
        assert!(!state.popup_open());
        assert!(!state.diagnostics_open());
        state.toggle_diagnostics();
        assert!(state.diagnostics_open());
    }

    #[test]
    fn opening_the_diagnostics_panel_closes_a_folders_list() {
        let mut state = ChromeState {
            open_folder: Some(FolderId(1)),
            ..ChromeState::default()
        };
        state.open_diagnostics();
        assert_eq!(state.open_folder, None);
    }

    #[test]
    fn closing_the_overlays_leaves_a_question_and_the_diagnostics_panel() {
        let mut state = ChromeState {
            open_folder: Some(FolderId(1)),
            downloads_open: true,
            ..ChromeState::default()
        };
        state.open_launcher();
        state.suggest.open = true;
        state.open_prompt(Prompt::RenameBookmarkGroup {
            group: "Later".into(),
        });
        state.open_diagnostics();
        state.close_overlays();
        assert!(!state.has_launcher());
        assert_eq!(state.open_folder, None);
        assert!(!state.suggest.open);
        assert!(!state.downloads_open);
        assert!(state.has_prompt());
        assert!(state.diagnostics_open());
    }

    #[test]
    fn the_strip_fades_from_the_swatch_to_the_toolbar() {
        let palette = Palette::new(ChromeColor::default(), false);
        assert_eq!(palette.strip_at(0.0), palette.strip);
        assert_eq!(palette.strip_at(1.0), palette.toolbar);
        // Mostly the swatch still halfway down.
        assert_eq!(
            palette.strip_at(0.5),
            blend(palette.strip, palette.toolbar, 0.25)
        );
        assert_eq!(palette.strip_at(2.0), palette.toolbar);
    }
    use keyboard_types::Modifiers;

    #[test]
    fn every_avatar_is_drawn_on_its_disc_at_the_toolbars_size() {
        // On a ground of the disc's own colour only the glyph shows, and
        // the faint rim of the disc.
        let color = ChromeColor::Shell;
        let [r, g, b] = color.rgb();
        let ground = Color32::from_rgb(r, g, b);
        let ink = Color32::from_gray(24);
        let middle = 14.0;
        for avatar in Avatar::ALL {
            let picture = crate::raster::render(1.0, Vec2::splat(28.0), false, ground, |ui| {
                let center = Pos2::new(middle, middle);
                paint_avatar(ui, center, AVATAR_RADIUS, color, avatar, "Thomas");
            });
            let mut inked = 0.0;
            for y in 0..picture.height {
                for x in 0..picture.width {
                    let covered = picture.coverage(x, y, ground, ink);
                    let (dx, dy) = (x as f32 + 0.5 - middle, y as f32 + 0.5 - middle);
                    if dx.hypot(dy) < AVATAR_RADIUS - 1.0 {
                        inked += covered;
                    } else {
                        // The rim is a sixth as dark as the ink; a
                        // glyph reaching it would be darker.
                        assert!(covered < 0.3, "{avatar:?} reaches ({x}, {y}): {covered}");
                    }
                }
            }
            // A glyph that small would be a speck on the disc.
            assert!(inked > 14.0, "{avatar:?} is hardly drawn: {inked}");
        }
    }

    #[test]
    fn the_profile_dialog_opens_on_the_current_avatars_tab() {
        assert_eq!(avatar_tab_for(Avatar::Initial), 0);
        assert_eq!(avatar_tab_for(Avatar::Crab), 0);
        // In the sea creatures and the assorted set: the first wins.
        assert_eq!(avatar_tab_for(Avatar::Whale), 0);
        assert_eq!(avatar_tab_for(Avatar::Wink), 1);
        assert_eq!(avatar_tab_for(Avatar::Rocket), 2);
    }

    #[test]
    fn full_urls_pass_through() {
        assert_eq!(
            location_input_to_url("https://example.com/a?b=c")
                .unwrap()
                .as_str(),
            "https://example.com/a?b=c"
        );
        assert_eq!(
            location_input_to_url("about:blank").unwrap().as_str(),
            "about:blank"
        );
    }

    #[test]
    fn bare_domains_get_https() {
        assert_eq!(
            location_input_to_url("example.com").unwrap().as_str(),
            "https://example.com/"
        );
        assert_eq!(
            location_input_to_url("  www.example.com/path ")
                .unwrap()
                .as_str(),
            "https://www.example.com/path"
        );
    }

    #[test]
    fn localhost_and_host_port_get_http() {
        assert_eq!(
            location_input_to_url("localhost").unwrap().as_str(),
            "http://localhost/"
        );
        assert_eq!(
            location_input_to_url("localhost:8080").unwrap().as_str(),
            "http://localhost:8080/"
        );
        assert_eq!(
            location_input_to_url("example.com:8080").unwrap().as_str(),
            "http://example.com:8080/"
        );
    }

    #[test]
    fn non_urls_are_rejected() {
        assert_eq!(location_input_to_url(""), None);
        assert_eq!(location_input_to_url("hello world"), None);
        assert_eq!(location_input_to_url("justaword"), None);
        assert_eq!(location_input_to_url(".hidden"), None);
    }

    #[test]
    fn localhost_with_a_path_gets_http() {
        assert_eq!(
            location_input_to_url("localhost/path").unwrap().as_str(),
            "http://localhost/path"
        );
        assert_eq!(
            location_input_to_url("localhost:8080/path?q=1")
                .unwrap()
                .as_str(),
            "http://localhost:8080/path?q=1"
        );
    }

    #[test]
    fn a_domain_that_starts_with_localhost_gets_https() {
        assert_eq!(
            location_input_to_url("localhostfoo.com").unwrap().as_str(),
            "https://localhostfoo.com/"
        );
    }

    #[test]
    fn bare_ipv4_addresses_get_http_with_or_without_port_and_path() {
        assert_eq!(
            location_input_to_url("192.168.1.1").unwrap().as_str(),
            "http://192.168.1.1/"
        );
        assert_eq!(
            location_input_to_url("192.168.1.1:8080").unwrap().as_str(),
            "http://192.168.1.1:8080/"
        );
        assert_eq!(
            location_input_to_url("10.0.0.1/admin").unwrap().as_str(),
            "http://10.0.0.1/admin"
        );
    }

    #[test]
    fn javascript_urls_are_refused() {
        assert_eq!(location_input_to_url("javascript:alert(1)"), None);
        assert_eq!(location_input_to_url("  JavaScript:void(0) "), None);
    }

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    #[test]
    fn arrow_keys_pick_matches_and_go_back_to_the_typed_text() {
        assert_eq!(step_pick(None, 3, true), Some(0));
        assert_eq!(step_pick(Some(0), 3, true), Some(1));
        assert_eq!(step_pick(Some(2), 3, true), Some(2), "stops at the last");
        assert_eq!(step_pick(Some(1), 3, false), Some(0));
        assert_eq!(
            step_pick(Some(0), 3, false),
            None,
            "up from the first: the typed text"
        );
        assert_eq!(step_pick(None, 3, false), None);
    }

    #[test]
    fn edited_address_text_survives_an_engine_url_change() {
        let mut state = ChromeState::default();
        sync_address_text(&mut state, TabId(1), &url("https://a.test/"));
        state.address_text = "typed by the user".into();
        state.address_dirty = true;
        sync_address_text(&mut state, TabId(1), &url("https://a.test/moved"));
        assert_eq!(state.address_text, "typed by the user");
        assert!(state.address_dirty);
    }

    #[test]
    fn switching_tabs_resets_edited_text_to_the_new_tab_url() {
        let mut state = ChromeState::default();
        sync_address_text(&mut state, TabId(1), &url("https://a.test/"));
        state.address_text = "typed by the user".into();
        state.address_dirty = true;
        sync_address_text(&mut state, TabId(2), &url("https://b.test/"));
        assert_eq!(state.address_text, "https://b.test/");
        assert!(!state.address_dirty);
    }

    #[test]
    fn clean_address_text_follows_the_url() {
        let mut state = ChromeState::default();
        sync_address_text(&mut state, TabId(1), &url("https://a.test/"));
        assert!(!state.address_dirty);
        sync_address_text(&mut state, TabId(1), &url("https://a.test/next"));
        assert_eq!(state.address_text, "https://a.test/next");
        assert!(!state.address_dirty);
    }

    #[test]
    fn tabs_share_the_strip_evenly_between_a_standard_and_a_minimum_width() {
        let plain = |n: usize| vec![TAB_MIN_WIDTH; n];
        let tab_width_for =
            |room: f32, tabs: usize, spacing: f32| tab_share(room, &plain(tabs), spacing);
        assert_eq!(tab_width_for(1000.0, 0, 2.0), TAB_WIDTH);
        assert_eq!(tab_width_for(1000.0, 1, 2.0), TAB_WIDTH);
        assert_eq!(tab_width_for(1000.0, 4, 2.0), TAB_WIDTH);
        // Ten tabs in 1000 points: the even share, spacing taken out.
        assert_eq!(tab_width_for(1000.0, 10, 2.0), (1000.0 - 18.0) / 10.0);
        assert_eq!(tab_width_for(100.0, 10, 2.0), TAB_MIN_WIDTH);
        assert_eq!(tab_width_for(-50.0, 3, 2.0), TAB_MIN_WIDTH);
    }

    #[test]
    fn the_active_and_the_recording_tabs_keep_their_own_least_widths() {
        let lead = REC_DOT + REC_GAP;
        assert_eq!(tab_min_width(false, false), TAB_MIN_WIDTH);
        assert_eq!(tab_min_width(true, false), TAB_ACTIVE_MIN_WIDTH);
        assert_eq!(tab_min_width(false, true), TAB_MIN_WIDTH + lead);
        assert_eq!(tab_min_width(true, true), TAB_ACTIVE_MIN_WIDTH + lead);
        // At its least width every tab still shows its icon; the
        // active one its close control too, a recording one its mark.
        for (active, recording) in [(false, false), (true, false), (false, true), (true, true)] {
            let layout = tab_layout(tab_min_width(active, recording), active, false, recording);
            assert!(layout.icon_left.is_some(), "{active} {recording}");
            assert_eq!(layout.close, active);
            assert_eq!(layout.dot_left.is_some(), recording);
        }
        // Twenty tabs in 900 points, one active: it keeps its 64 and
        // the others share the rest evenly.
        let mut mins = vec![TAB_MIN_WIDTH; 20];
        mins[3] = tab_min_width(true, false);
        let share = tab_share(900.0, &mins, 2.0);
        let expected = (900.0 - 19.0 * 2.0 - TAB_ACTIVE_MIN_WIDTH) / 19.0;
        assert!((share - expected).abs() < 1e-4, "{share} vs {expected}");
        assert!(share < TAB_ACTIVE_MIN_WIDTH && share > TAB_MIN_WIDTH);
        let total: f32 = mins.iter().map(|m| share.max(*m)).sum::<f32>() + 19.0 * 2.0;
        assert!((total - 900.0).abs() < 1e-2, "{total}");
        // A recording tab among them is held at its own width too.
        mins[7] = tab_min_width(false, true);
        let share = tab_share(900.0, &mins, 2.0);
        let total: f32 = mins.iter().map(|m| share.max(*m)).sum::<f32>() + 19.0 * 2.0;
        assert!((total - 900.0).abs() < 1e-2, "{total}");
        // With room to spare nobody is held: all share alike.
        assert_eq!(tab_share(5000.0, &mins, 2.0), TAB_WIDTH);
        let share = tab_share(2000.0, &mins, 2.0);
        assert!((share - (2000.0 - 38.0) / 20.0).abs() < 1e-4);
        // Past the least width of all, the share stops and the strip
        // scrolls.
        assert_eq!(tab_share(300.0, &mins, 2.0), TAB_MIN_WIDTH);
    }

    #[test]
    fn the_close_control_comes_in_as_the_selected_tab_grows() {
        assert_eq!(close_reveal(TAB_MIN_WIDTH), 0.0);
        assert_eq!(close_reveal(TAB_ACTIVE_MIN_WIDTH), 1.0);
        assert_eq!(close_reveal(TAB_WIDTH), 1.0);
        let half = close_reveal(f32::midpoint(TAB_MIN_WIDTH, TAB_ACTIVE_MIN_WIDTH));
        assert!((half - 0.5).abs() < 1e-6);
    }

    #[test]
    fn the_recording_mark_leads_the_icon_and_is_never_left_out() {
        let lead = REC_DOT + REC_GAP;
        // A wide tab: the mark at the padding, the icon and the title
        // moved over by it.
        let plain = tab_layout(TAB_WIDTH, false, false, false);
        let marked = tab_layout(TAB_WIDTH, false, false, true);
        assert_eq!(plain.dot_left, None);
        assert_eq!(marked.dot_left, Some(TAB_PADDING_X));
        assert_eq!(marked.icon_left, Some(TAB_PADDING_X + lead));
        assert_eq!(marked.title.unwrap().0, plain.title.unwrap().0 + lead);
        // A narrow tab with nothing else to show: the mark and the icon
        // centred together, the mark first.
        let least = tab_min_width(false, true);
        let narrow = tab_layout(least, false, false, true);
        assert_eq!(narrow.title, None);
        let group = lead + FAVICON_SIZE;
        assert_eq!(narrow.dot_left, Some((least - group) / 2.0));
        assert_eq!(narrow.icon_left, Some((least - group) / 2.0 + lead));
        // Too narrow for both: the mark stays, the icon goes.
        let tight = tab_layout(lead + 2.0 * TAB_PADDING_X + 4.0, false, false, true);
        assert!(tight.dot_left.is_some());
        assert_eq!(tight.icon_left, None);
    }

    #[test]
    fn the_recording_mark_fades_slowly_and_never_goes_out() {
        // Solid at the start of a period, faintest half way, and back.
        assert!((recording_alpha(0.0) - 1.0).abs() < 1e-6);
        assert!((recording_alpha(REC_PERIOD_SECS / 2.0) - 0.25).abs() < 1e-6);
        assert!((recording_alpha(REC_PERIOD_SECS) - 1.0).abs() < 1e-4);
        // Slow: a twentieth of a second moves it by less than a tenth.
        let mut t = 0.0;
        while t < 2.0 * REC_PERIOD_SECS {
            let (a, b) = (recording_alpha(t), recording_alpha(t + 0.05));
            assert!((0.25..=1.0).contains(&a), "{a} at {t}");
            assert!((a - b).abs() < 0.1, "{a} to {b} at {t}");
            t += 0.05;
        }
    }

    #[test]
    fn a_row_fades_only_at_an_end_with_tabs_beyond_it() {
        // Fits: no fade.
        assert_eq!(scroll_overflow(0.0, 800.0, 600.0), (false, false));
        assert_eq!(scroll_overflow(0.0, 800.0, 800.3), (false, false));
        // Longer than the view, scrolled home: more to the right only.
        assert_eq!(scroll_overflow(0.0, 800.0, 1200.0), (false, true));
        // In the middle: both ways.
        assert_eq!(scroll_overflow(150.0, 800.0, 1200.0), (true, true));
        // At the far end: more to the left only.
        assert_eq!(scroll_overflow(400.0, 800.0, 1200.0), (true, false));
        assert_eq!(scroll_overflow(399.8, 800.0, 1200.0), (true, false));
    }

    #[test]
    fn the_fade_is_the_strips_own_fill_solid_outside_and_clear_inside() {
        let palette = Palette::new(ChromeColor::default(), false);
        let strip = Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(900.0, 38.0));
        let area = Rect::from_min_max(Pos2::new(100.0, 0.0), Pos2::new(136.0, 37.0));
        for (side, solid_x, clear_x) in [
            (FadeSide::Left, 100.0, 136.0),
            (FadeSide::Right, 136.0, 100.0),
        ] {
            let mesh = strip_fade(area, strip, &palette, side, 1.0);
            assert_eq!(mesh.vertices.len(), 32);
            assert_eq!(mesh.indices.len(), 48);
            for vertex in &mesh.vertices {
                let u = vertex.pos.y / strip.height();
                if vertex.pos.x == solid_x {
                    // The colour the strip has at that height.
                    assert_eq!(vertex.color, palette.strip_at(u), "{side:?} at {u}");
                } else {
                    assert_eq!(vertex.pos.x, clear_x);
                    assert_eq!(vertex.color, Color32::TRANSPARENT);
                }
            }
            // Half way in or out, the solid edge is half as strong.
            let half = strip_fade(area, strip, &palette, side, 0.5);
            assert!(half.vertices[0].color.a() < 140 && half.vertices[0].color.a() > 110);
        }
    }

    #[test]
    fn the_plus_and_the_drag_area_are_never_the_tabs_room() {
        // A frameless strip keeps the "+" and the least drag area
        // whatever the tabs want; a framed one keeps the "+" alone.
        let plus = 2.0 + PLUS_GAP + MENU_WIDTH + 2.0;
        assert_eq!(tabs_room(1000.0, 2.0, true), 1000.0 - plus - GRAB_MIN_WIDTH);
        assert_eq!(tabs_room(1000.0, 2.0, false), 1000.0 - plus);
        // A window too narrow for either leaves the tabs nothing,
        // never less.
        assert_eq!(tabs_room(40.0, 2.0, true), 0.0);
    }

    #[test]
    fn the_grip_sits_beside_the_plus_inside_the_least_drag_area() {
        let area =
            Rect::from_min_size(Pos2::new(300.0, 6.0), Vec2::new(GRAB_MIN_WIDTH, TAB_HEIGHT));
        let grip = grip_rect(area);
        assert!(area.contains_rect(grip), "{grip:?} in {area:?}");
        assert_eq!(grip.left(), area.left() + GRIP_INSET);
        assert_eq!(grip.center().y, area.center().y);
        for ppp in [1.0, 1.25, 1.5, 2.0] {
            let dots = grip_dots(grip, ppp);
            assert_eq!(dots.len(), GRIP_ROWS * GRIP_COLUMNS);
            for dot in &dots {
                // On the pixel grid, inside the area.
                assert_eq!(*dot, dot.round_to_pixels(ppp));
                assert!(area.expand(1.0).contains_rect(*dot));
            }
            // With room between neighbours.
            assert!(dots[1].left() > dots[0].right(), "at {ppp}");
            assert!(dots[GRIP_COLUMNS].top() > dots[0].bottom(), "at {ppp}");
        }
    }

    #[test]
    fn a_narrow_inactive_tab_centres_its_icon_and_shows_the_close_control_hovered() {
        // 64 points: what was every tab's least width, and is still
        // the active tab's.
        let narrow = TAB_ACTIVE_MIN_WIDTH;
        let idle = tab_layout(narrow, false, false, false);
        assert_eq!(
            idle,
            TabLayout {
                dot_left: None,
                icon_left: Some((narrow - FAVICON_SIZE) / 2.0),
                title: None,
                close: false,
            }
        );
        let hovered = tab_layout(narrow, false, true, false);
        assert_eq!(hovered.icon_left, Some(TAB_PADDING_X));
        assert_eq!(hovered.title, None);
        assert!(hovered.close);
        // Narrower than both, down to an inactive tab's least width:
        // the icon stays, the control goes.
        let tight = tab_layout(TAB_MIN_WIDTH, false, true, false);
        assert_eq!(tight.icon_left, Some((TAB_MIN_WIDTH - FAVICON_SIZE) / 2.0));
        assert!(!tight.close);
    }

    #[test]
    fn a_narrow_active_tab_keeps_its_close_control_before_its_icon() {
        assert_eq!(
            tab_layout(TAB_ACTIVE_MIN_WIDTH, true, false, false),
            TabLayout {
                dot_left: None,
                icon_left: Some(TAB_PADDING_X),
                title: None,
                close: true,
            }
        );
        let tight = tab_layout(40.0, true, false, false);
        assert_eq!(tight.icon_left, None);
        assert!(tight.close);
    }

    #[test]
    fn a_wide_tab_shows_everything_with_the_title_between() {
        let layout = tab_layout(TAB_WIDTH, false, false, false);
        assert_eq!(layout.icon_left, Some(TAB_PADDING_X));
        assert!(layout.close);
        let (left, room) = layout.title.unwrap();
        assert_eq!(left, TAB_PADDING_X + FAVICON_SIZE + TAB_ICON_GAP);
        assert_eq!(
            left + room,
            TAB_WIDTH - TAB_PADDING_X + CLOSE_INSET - CLOSE_SIZE - TAB_ICON_GAP
        );
        // Under the close threshold and not hovered, the title has the
        // control's room too.
        let (_, wider) = tab_layout(100.0, false, false, false).title.unwrap();
        assert_eq!(
            wider,
            100.0 - 2.0 * TAB_PADDING_X - FAVICON_SIZE - TAB_ICON_GAP
        );
    }

    #[test]
    fn the_strip_edge_is_the_last_pixel_row() {
        assert_eq!(strip_edge_y(38.0, 1.0), 37.5);
        // 38 points at 1.25 is 47.5 pixels, rounded to 48: the row
        // ending there, centred at 47.5 pixels.
        assert!((strip_edge_y(38.0, 1.25) - 47.5 / 1.25).abs() < 1e-4);
    }

    #[test]
    fn truncate_adds_ellipsis_only_when_cut() {
        assert_eq!(truncate("short", 10), "short");
        assert_eq!(truncate("a longer title here", 8), "a longer…");
    }

    #[test]
    fn chord_labels_are_readable() {
        assert_eq!(
            describe_chord(KeyChord::new(Modifiers::CONTROL, Code::KeyT)),
            "Ctrl+T"
        );
        assert_eq!(
            describe_chord(KeyChord::new(
                Modifiers::CONTROL | Modifiers::SHIFT,
                Code::BracketRight
            )),
            "Ctrl+Shift+]"
        );
        assert_eq!(
            describe_chord(KeyChord::new(Modifiers::CONTROL, Code::Comma)),
            "Ctrl+,"
        );
        assert_eq!(
            describe_chord(KeyChord::new(Modifiers::CONTROL, Code::Digit1)),
            "Ctrl+1"
        );
        assert_eq!(
            describe_chord(KeyChord::new(Modifiers::empty(), Code::F5)),
            "F5"
        );
        assert_eq!(
            describe_chord(KeyChord::new(Modifiers::CONTROL, Code::PageDown)),
            "Ctrl+PgDn"
        );
        // Alt reads as Option on macOS.
        let alt = if cfg!(target_os = "macos") {
            "Option"
        } else {
            "Alt"
        };
        assert_eq!(
            describe_chord(KeyChord::new(Modifiers::ALT, Code::Home)),
            format!("{alt}+Home")
        );
        assert_eq!(
            describe_chord(KeyChord::new(Modifiers::empty(), Code::Numpad5)),
            "Num 5"
        );
    }

    #[test]
    fn the_block_prompt_names_one_site_and_lists_several() {
        assert_eq!(
            block_sites_prompt_text(&["youtube.com".to_string()]),
            (
                "Block site".to_string(),
                "Block youtube.com on this profile? Are you sure? Blocked sites can only be unblocked from profile settings."
                    .to_string(),
            )
        );
        let (title, body) =
            block_sites_prompt_text(&["a.example".to_string(), "b.example".to_string()]);
        assert_eq!(title, "Block sites");
        assert!(
            body.starts_with("Block these sites on this profile?"),
            "{body}"
        );
        assert!(body.contains("\n    a.example\n"), "{body}");
        assert!(body.contains("\n    b.example\n"), "{body}");
        assert!(
            body.ends_with(
                "Are you sure? Blocked sites can only be unblocked from profile settings."
            ),
            "{body}"
        );
    }

    #[test]
    fn the_block_prompt_answers_block_sites_on_block_and_nothing_on_cancel() {
        let sites = vec!["a.example".to_string(), "b.example".to_string()];
        // AC2.3: Cancel and Escape (both set `cancelled`) issue no command.
        assert_eq!(
            block_sites_answer(true, false, &sites),
            Some(vec![Command::BlockSites(sites.clone())])
        );
        assert_eq!(block_sites_answer(false, true, &sites), Some(Vec::new()));
        assert_eq!(block_sites_answer(false, false, &sites), None);
        // A click on Block wins over a Cancel or Escape in the same frame.
        assert_eq!(
            block_sites_answer(true, true, &sites),
            Some(vec![Command::BlockSites(sites.clone())])
        );
    }

    #[test]
    fn an_open_prompt_takes_every_key_even_without_a_field() {
        let mut state = ChromeState::default();
        assert!(!state.takes_every_key());
        state.open_prompt(Prompt::BlockSites {
            sites: vec!["a.example".to_string()],
        });
        assert!(state.takes_every_key(), "a block prompt must see Escape");
        state.prompt = None;
        state.open_launcher();
        assert!(state.takes_every_key(), "the Launch Panel takes every key");
        state.launcher = None;
        state.downloads_open = true;
        assert!(
            state.takes_every_key(),
            "the downloads popover takes every key"
        );
    }

    #[test]
    fn the_diagnostics_tones_and_hint_keep_aa_on_every_swatch() {
        use crate::diagnostics::{RowFill, RowInks};
        // Every colour a row's text is drawn in, on each fill a row is drawn
        // on (the surface, the hover fill, the selection), at 4.5:1 in both
        // modes for every swatch. The colours are `RowInks::on`, which
        // `draw_row` takes them from, so what is tested is what is drawn.
        for dark_mode in [false, true] {
            for color in ChromeColor::ALL {
                let p = Palette::new(color, dark_mode);
                for fill in [RowFill::Surface, RowFill::Hover, RowFill::Selection] {
                    let back = fill.colour(&p);
                    for (part, ink) in RowInks::on(&p, fill).parts() {
                        let ratio = wcag_contrast(ink, back);
                        assert!(
                            ratio >= 4.5,
                            "{part} on the {fill:?} of {color:?} (dark: {dark_mode}): {ratio:.2}"
                        );
                    }
                }
                // The hint row, the owner and what Enter does are drawn on the
                // surface of the detail block.
                let ratio = wcag_contrast(p.hint, p.surface);
                assert!(
                    ratio >= 4.5,
                    "the hint on the surface of {color:?} (dark: {dark_mode}): {ratio:.2}"
                );
            }
        }
    }

    #[test]
    fn a_news_chips_label_keeps_aa_on_its_wash_on_every_swatch() {
        // "Memory saved" is written in the accent on the accent's wash
        // over the toolbar, at rest and under the pointer.
        for dark_mode in [false, true] {
            for color in ChromeColor::ALL {
                let p = Palette::new(color, dark_mode);
                for lit in [false, true] {
                    let ratio = wcag_contrast(p.accent, news_chip_fill(&p, lit));
                    assert!(
                        ratio >= 4.5,
                        "the label on its wash (lit: {lit}) of {color:?} (dark: {dark_mode}): {ratio:.2}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_surfaces_keep_their_ink_legible_on_every_swatch() {
        // Text on the surface, the cards and both states of a field at
        // AA (4.5:1); the accent ring against the surface and the field
        // it rings at the non-text floor (3:1).
        for dark_mode in [false, true] {
            for color in ChromeColor::ALL {
                let p = Palette::new(color, dark_mode);
                for (name, fill) in [
                    ("surface", p.surface),
                    ("card", p.card),
                    ("field", p.field),
                    ("field_focus", p.field_focus),
                    ("selection", p.selection),
                ] {
                    let ratio = wcag_contrast(p.ink, fill);
                    assert!(
                        ratio >= 4.5,
                        "ink on {name} of {color:?} (dark: {dark_mode}): {ratio:.2}"
                    );
                }
                for (name, fill) in [("surface", p.surface), ("field_focus", p.field_focus)] {
                    let ratio = wcag_contrast(p.accent, fill);
                    assert!(
                        ratio >= 3.0,
                        "accent on {name} of {color:?} (dark: {dark_mode}): {ratio:.2}"
                    );
                }
                // The text of the toolbar's glyphs, on a hovered disc.
                let ratio = wcag_contrast(p.ink, p.hover);
                assert!(ratio >= 4.5, "ink on hover of {color:?}: {ratio:.2}");
                // The side panel's header: the extension's name on the
                // header's fill, and the close glyph on its hover disc.
                let header = side_panel_header_colours(&p);
                assert_eq!(header.fill, p.toolbar);
                let ratio = wcag_contrast(header.ink, header.fill);
                assert!(
                    ratio >= 4.5,
                    "panel header name of {color:?} (dark: {dark_mode}): {ratio:.2}"
                );
                let ratio = wcag_contrast(header.ink, header.hover);
                assert!(
                    ratio >= 4.5,
                    "panel close glyph on hover of {color:?} (dark: {dark_mode}): {ratio:.2}"
                );
            }
        }
    }

    /// WCAG 2.x contrast ratio of two opaque colours, by the standard's own
    /// formula: linearised channels, the 0.2126 / 0.7152 / 0.0722 weights,
    /// and (lighter + 0.05) / (darker + 0.05).
    fn wcag_contrast(a: Color32, b: Color32) -> f32 {
        fn linear(channel: u8) -> f32 {
            let c = f32::from(channel) / 255.0;
            if c <= 0.03928 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        }
        fn relative_luminance(c: Color32) -> f32 {
            0.2126 * linear(c.r()) + 0.7152 * linear(c.g()) + 0.0722 * linear(c.b())
        }
        let (la, lb) = (relative_luminance(a), relative_luminance(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    /// The size one line of `text` lays out to, as the block page lays it out.
    fn galley_size(ctx: &egui::Context, text: &str, size: f32, family: FontFamily) -> egui::Vec2 {
        ctx.fonts_mut(|f| {
            f.layout_job(egui::text::LayoutJob::simple_singleline(
                text.to_string(),
                FontId::new(size, family),
                Color32::BLACK,
            ))
        })
        .size()
    }

    /// Every block page line keeps a contrast floor against the fill under
    /// it, on every swatch in both modes: 3:1 for the tab's line and 4.5:1
    /// for the site and the hint. Each line is checked over its whole
    /// height, against the fill the page paints there, at three window
    /// heights and at widths that take the line from its widest to its
    /// smallest size.
    #[test]
    fn the_block_page_text_meets_its_contrast_floors_on_every_swatch() {
        let ctx = with_fonts();
        let medium = FontFamily::Name(theme::MEDIUM.into());
        let page = BlockedPage::new("example.com", 1);
        let text = page.text().to_string();
        let site = format!("{} is blocked on this profile", page.site);
        let hint = "Unblock it under Settings \u{203a} Blocked sites";
        for width in [120.0_f32, 400.0, 1200.0] {
            let widest = galley_size(&ctx, &text, 64.0, medium.clone()).x;
            let size = fit_size(64.0, widest, (width - 48.0).max(80.0));
            let heights = [
                galley_size(&ctx, &text, size, medium.clone()).y,
                galley_size(&ctx, &site, 15.0, FontFamily::Proportional).y,
                galley_size(&ctx, hint, 12.0, FontFamily::Proportional).y,
            ];
            for dark_mode in [false, true] {
                for color in ChromeColor::FAMILIES.iter().flatten().copied() {
                    let palette = Palette::new(color, dark_mode);
                    for page_height in [320.0_f32, 480.0, 720.0] {
                        let tops = block_page_tops(page_height, heights);
                        let ease_end = block_page_ease_end(page_height, tops);
                        let colours =
                            block_page_colours(&palette, page_height, ease_end, tops, heights);
                        // The mesh the page paints: every row of each line
                        // must show the colour the curve gives it.
                        let mesh = gradient_mesh(
                            Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, page_height)),
                            &palette,
                            BLOCK_BANDS,
                            ease_end,
                        );
                        for line in 0..3 {
                            for s in 0..=16 {
                                let y = tops[line] + heights[line] * s as f32 / 16.0;
                                let painted = painted_colour(&mesh, y);
                                let curve = block_page_fill(&palette, page_height, ease_end, y);
                                assert!(
                                    max_channel_difference(painted, curve) <= PAINT_TOLERANCE,
                                    "line {line} of {color:?} (dark: {dark_mode}) at height \
                                     {page_height}, row {y:.1}: painted {painted:?}, curve {curve:?}"
                                );
                            }
                        }
                        for (line, floor) in [3.0_f32, 4.5, 4.5].into_iter().enumerate() {
                            let samples = 16;
                            let worst = (0..=samples)
                                .map(|s| {
                                    let y = tops[line] + heights[line] * s as f32 / samples as f32;
                                    let fill = block_page_fill(&palette, page_height, ease_end, y);
                                    wcag_contrast(colours[line], fill)
                                })
                                .fold(f32::MAX, f32::min);
                            assert!(
                                worst >= floor,
                                "line {line} of {color:?} (dark: {dark_mode}) at width {width} \
                                 and height {page_height} is {worst:.2}:1, under {floor}:1"
                            );
                        }
                    }
                }
            }
        }
    }

    /// How far a painted channel may sit from the curve, in steps. Each
    /// band edge is rounded to a whole channel value and the band is then
    /// blended linearly, where the curve bends; over a band of 1/24 of the
    /// ease that bend is well under a step, so the painted value is at most
    /// one step from the curve's own rounded value.
    const PAINT_TOLERANCE: u8 = 1;

    /// The largest difference of any channel between two colours.
    fn max_channel_difference(a: Color32, b: Color32) -> u8 {
        [(a.r(), b.r()), (a.g(), b.g()), (a.b(), b.b())]
            .into_iter()
            .map(|(x, y)| x.abs_diff(y))
            .max()
            .unwrap_or(0)
    }

    /// The colour `mesh` paints at `y`, for a mesh built by
    /// `gradient_mesh`: the band holding `y`, its two edge colours blended
    /// linearly down the band, as egui blends a mesh's vertex colours.
    fn painted_colour(mesh: &egui::Mesh, y: f32) -> Color32 {
        for quad in mesh.vertices.chunks(4) {
            // Each quad is top-left, top-right, bottom-right, bottom-left.
            let (top, bottom) = (quad[0].pos.y, quad[3].pos.y);
            if (top..=bottom).contains(&y) {
                let share = if bottom > top {
                    (y - top) / (bottom - top)
                } else {
                    0.0
                };
                return blend(quad[0].color, quad[3].color, share);
            }
        }
        panic!("no band of the mesh covers y = {y}");
    }

    /// The strip's bands as they were written before `gradient_mesh` took
    /// an ease end: eight bands, each coloured by the strip's curve at its
    /// own edges. Kept here so the strip's mesh can be checked against it.
    fn legacy_strip_mesh(rect: Rect, palette: &Palette) -> egui::Mesh {
        let mut mesh = egui::Mesh::default();
        for band in 0..8u32 {
            let t0 = band as f32 / 8.0;
            let t1 = (band + 1) as f32 / 8.0;
            let y0 = rect.top() + rect.height() * t0;
            let y1 = rect.top() + rect.height() * t1;
            let (c0, c1) = (palette.strip_at(t0), palette.strip_at(t1));
            let base = mesh.vertices.len() as u32;
            mesh.colored_vertex(Pos2::new(rect.left(), y0), c0);
            mesh.colored_vertex(Pos2::new(rect.right(), y0), c0);
            mesh.colored_vertex(Pos2::new(rect.right(), y1), c1);
            mesh.colored_vertex(Pos2::new(rect.left(), y1), c1);
            mesh.add_triangle(base, base + 1, base + 2);
            mesh.add_triangle(base, base + 2, base + 3);
        }
        mesh
    }

    /// The strip's background is the mesh it was before the ease end was
    /// a parameter: the same vertices, indices and colours, for every
    /// swatch in both modes.
    #[test]
    fn the_strip_background_is_the_mesh_it_was_before_the_ease_end() {
        let rect = Rect::from_min_size(Pos2::new(3.0, 5.0), Vec2::new(640.0, 36.0));
        for dark_mode in [false, true] {
            for color in ChromeColor::FAMILIES.iter().flatten().copied() {
                let palette = Palette::new(color, dark_mode);
                let egui::Shape::Vec(parts) = strip_background(rect, &palette, 1.5) else {
                    panic!("the strip is a group of shapes");
                };
                let egui::Shape::Mesh(mesh) = &parts[0] else {
                    panic!("the strip's first shape is its mesh");
                };
                assert_eq!(
                    **mesh,
                    legacy_strip_mesh(rect, &palette),
                    "the strip's mesh changed for {color:?} (dark: {dark_mode})"
                );
            }
        }
    }

    /// A context with the chrome's fonts in it, which egui only builds
    /// once a frame has run.
    fn with_fonts() -> egui::Context {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let _ = ctx.run_ui(Default::default(), |_| {});
        ctx
    }

    /// The extension `ext`, enabled, with an action and a side panel.
    fn panel_extension(name: &str) -> Extension {
        Extension {
            id: "ext".to_string(),
            name: name.to_string(),
            version: "1".to_string(),
            description: String::new(),
            enabled: true,
            icon: None,
            action_title: Some("Open the panel".to_string()),
            side_panel: true,
            commands: Vec::<ExtensionCommand>::new(),
        }
    }

    /// `ext`'s panel, rendered by view 90.
    fn side_panel() -> SidePanel {
        SidePanel {
            extension: "ext".to_string(),
            page: "panel.html".to_string(),
            view: TabId(90),
        }
    }

    fn one_tab_window() -> Window {
        Window::with_tab(WindowId(1), Tab::new(TabId(1), url("https://a.example/")))
    }

    /// The content rectangle of a `width` by `height` window whose
    /// chrome is 80 points tall.
    fn content_of(width: f32, height: f32) -> Rect {
        Rect::from_min_max(Pos2::new(0.0, 80.0), Pos2::new(width, height))
    }

    #[test]
    fn the_header_keeps_its_parts_inside_the_panel_at_every_window_size() {
        // No header without the predicate, and none in a window too
        // narrow for the panel and a page: there are no rectangles to
        // draw it in.
        assert!(
            split_content(content_of(1280.0, 800.0), false)
                .panel
                .is_none()
        );
        let narrow = content_of(
            theme::SIDE_PANEL_WIDTH + theme::SIDE_PANEL_MIN_PAGE - 40.0,
            800.0,
        );
        assert!(split_content(narrow, true).panel.is_none());
        for (width, height) in [
            (720.0, 420.0),
            (1024.0, 700.0),
            (1600.0, 900.0),
            (2560.0, 1400.0),
        ] {
            let content = content_of(width, height);
            let rects = split_content(content, true)
                .panel
                .unwrap_or_else(|| panic!("a {width} by {height} window has room for the panel"));
            let header = rects.header;
            assert_eq!(header.width(), theme::SIDE_PANEL_WIDTH, "{width}x{height}");
            assert_eq!(
                header.height(),
                theme::SIDE_PANEL_HEADER,
                "{width}x{height}"
            );
            assert_eq!(header.right(), content.right(), "{width}x{height}");
            let layout = side_panel_header_layout(header);
            for (name, part) in [
                ("icon", layout.icon),
                ("title", layout.title),
                ("close", layout.close),
            ] {
                assert!(
                    header.contains_rect(part),
                    "{name} {part:?} leaves the header {header:?} at {width}x{height}"
                );
            }
            assert!(layout.icon.right() < layout.title.left());
            assert!(layout.title.right() < layout.close.left());
            assert!(layout.title.width() >= 200.0, "{:?}", layout.title);
        }
    }

    #[test]
    fn the_header_layout_puts_the_icon_left_the_close_control_right_and_the_title_between() {
        let header = Rect::from_min_size(Pos2::new(440.0, 80.0), Vec2::new(360.0, 36.0));
        let layout = side_panel_header_layout(header);
        // The icon: 16 points, 10 in from the left, centred on the row.
        assert_eq!(
            layout.icon,
            Rect::from_min_max(Pos2::new(450.0, 90.0), Pos2::new(466.0, 106.0))
        );
        // The close control: 24 points, 5 in from the right.
        assert_eq!(
            layout.close,
            Rect::from_min_max(Pos2::new(771.0, 86.0), Pos2::new(795.0, 110.0))
        );
        // The title: the row's height, 8 points clear of both.
        assert_eq!(
            layout.title,
            Rect::from_min_max(Pos2::new(474.0, 80.0), Pos2::new(763.0, 116.0))
        );
        // A header too narrow for a title gives it no width, never a
        // negative one.
        let sliver = Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(40.0, 36.0));
        assert_eq!(side_panel_header_layout(sliver).title.width(), 0.0);
    }

    #[test]
    fn the_header_names_the_extension_or_its_id() {
        let panel = side_panel();
        assert_eq!(
            side_panel_title(&panel, &[panel_extension("Reading List")]),
            "Reading List"
        );
        // Not in the list (removed while its panel is open): the id.
        assert_eq!(side_panel_title(&panel, &[]), "ext");
        let other = Extension {
            id: "other".to_string(),
            ..panel_extension("Other")
        };
        assert_eq!(side_panel_title(&panel, &[other]), "ext");
        // A blank name says nothing: the id again.
        assert_eq!(side_panel_title(&panel, &[panel_extension("  ")]), "ext");
    }

    #[test]
    fn the_close_control_answers_close_side_panel_and_nothing_otherwise() {
        assert_eq!(
            side_panel_header_answer(true, WindowId(7)),
            vec![Command::CloseSidePanel {
                window: WindowId(7)
            }]
        );
        assert_eq!(side_panel_header_answer(false, WindowId(7)), Vec::new());
    }

    #[test]
    fn a_long_extension_name_is_cut_to_the_header_with_an_ellipsis() {
        let ctx = with_fonts();
        let font = FontId::new(13.5, FontFamily::Proportional);
        let header = Rect::from_min_size(
            Pos2::new(440.0, 80.0),
            Vec2::new(theme::SIDE_PANEL_WIDTH, theme::SIDE_PANEL_HEADER),
        );
        let room = side_panel_header_layout(header).title.width();
        let long = "An Extension Whose Publisher Put The Whole Pitch In Its Name, Twice Over";
        let galley = ctx.fonts_mut(|f| {
            f.layout_job(side_panel_title_job(
                long,
                font.clone(),
                Color32::BLACK,
                room,
            ))
        });
        assert!(galley.elided, "the long name was not cut");
        assert_eq!(galley.rows.len(), 1);
        assert!(
            galley.size().x <= room + 0.5,
            "{} wide in {room}",
            galley.size().x
        );
        // `Galley::text` is the text asked for, not the text shown: the
        // ellipsis is read off the last glyph laid out.
        assert_eq!(galley.rows[0].glyphs.last().map(|g| g.chr), Some('…'));
        // A short name is left whole.
        let short = ctx
            .fonts_mut(|f| f.layout_job(side_panel_title_job("Notes", font, Color32::BLACK, room)));
        assert!(!short.elided);
        assert_eq!(short.rows[0].glyphs.len(), 5);
    }

    /// The ink of a laid-out line, as offsets from the galley's top.
    fn ink(ctx: &egui::Context, font: &egui::FontId, text: &str) -> (f32, f32) {
        let galley = ctx.fonts_mut(|f| {
            f.layout_job(egui::text::LayoutJob::simple_singleline(
                text.to_string(),
                font.clone(),
                Color32::WHITE,
            ))
        });
        let (mut top, mut bottom) = (f32::MAX, f32::MIN);
        for glyph in &galley.rows[0].glyphs {
            if glyph.uv_rect.is_nothing() {
                continue;
            }
            let y = glyph.pos.y + glyph.uv_rect.offset.y;
            top = top.min(y);
            bottom = bottom.max(y + glyph.uv_rect.size.y);
        }
        (top, bottom)
    }

    /// A strip label is placed by the band its capitals fill: not by the
    /// box the galley reports, which has room over the capitals and none
    /// under the baseline and so hung titles low beside a favicon, and
    /// not by a band with descenders in it, which lifted them.
    #[test]
    fn a_strip_label_is_centred_by_its_letters_not_by_its_box() {
        let ctx = with_fonts();
        let font = egui::FontId::new(TAB_FONT_SIZE, FontFamily::Proportional);
        let middle = 40.0;
        let top = ctx.layer_painter(egui::LayerId::background());
        let placed = text_top_centered(&top, &font, middle);

        let (ink_top, ink_bottom) = ink(&ctx, &font, TEXT_BAND);
        let centre = f32::midpoint(placed + ink_top, placed + ink_bottom);
        assert!(
            (centre - middle).abs() < 0.01,
            "the band sits at {centre}, not {middle}"
        );

        // A band with a descender in it (the rule before this one) would
        // lift the words above the favicon's middle; that is the fault
        // being fixed, so it is worth holding on to the size of it.
        let (hg_top, hg_bottom) = ink(&ctx, &font, "Hg");
        let by_the_descender = middle - f32::midpoint(hg_top, hg_bottom);
        assert!(
            placed > by_the_descender + 0.5,
            "placed {placed} is no lower than a band with a descender would put it ({by_the_descender})"
        );
    }

    /// The reference the band is taken from runs from the top of a
    /// capital to the baseline and no further. Put a descender in it
    /// and every title climbs a pixel or two above the favicon's
    /// middle, since the band is centred and few letters hang below
    /// the line.
    #[test]
    fn the_reference_band_stops_at_the_baseline() {
        let ctx = with_fonts();
        let font = egui::FontId::new(TAB_FONT_SIZE, FontFamily::Proportional);
        let (top, bottom) = ink(&ctx, &font, TEXT_BAND);
        let (cap_top, baseline) = ink(&ctx, &font, "H");
        let (_, descender) = ink(&ctx, &font, "g");
        assert_eq!(top, cap_top, "{TEXT_BAND:?} has no capital in it");
        assert_eq!(
            bottom, baseline,
            "{TEXT_BAND:?} reaches past the baseline: {bottom} against {baseline}"
        );
        assert!(
            descender > baseline,
            "a descender does hang below the baseline in this font"
        );
    }

    #[test]
    fn a_block_line_shrinks_to_its_width_and_no_further() {
        assert_eq!(fit_size(64.0, 300.0, 400.0), 64.0);
        assert_eq!(fit_size(64.0, 800.0, 400.0), 32.0);
        assert_eq!(fit_size(64.0, 8000.0, 100.0), 18.0);
        assert_eq!(fit_size(64.0, 0.0, 100.0), 64.0);
    }

    #[test]
    fn the_block_page_draws_narrow_and_wide_without_changing_its_line() {
        let ctx = with_fonts();
        for rect in [
            Rect::from_min_size(Pos2::ZERO, Vec2::new(320.0, 200.0)),
            Rect::from_min_size(Pos2::ZERO, Vec2::new(1600.0, 900.0)),
        ] {
            for line in 0..3u8 {
                let page = BlockedPage {
                    site: "youtube.com".to_string(),
                    line,
                };
                for _ in 0..2 {
                    let _ = ctx.run_ui(Default::default(), |ui| {
                        draw_blocked_page(ui, rect, ChromeColor::default(), &page)
                    });
                }
                assert_eq!(page.line, line);
            }
        }
    }

    /// Everything a click somewhere on the error page asks for.
    fn failure_answers(size: Vec2, failure: &LoadFailure) -> Vec<Command> {
        let ctx = with_fonts();
        let rect = Rect::from_min_size(Pos2::ZERO, size);
        let mut answers: Vec<Command> = Vec::new();
        let mut frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(rect),
                events,
                ..Default::default()
            };
            let _ = ctx.run_ui(input, |ui| {
                if let Some(answer) = draw_load_failure(ui, rect, TabId(7), failure)
                    && !answers.contains(&answer)
                {
                    answers.push(answer);
                }
            });
        };
        frame(Vec::new());
        for y in (0..size.y as i32).step_by(10) {
            for x in (0..size.x as i32).step_by(20) {
                let pos = Pos2::new(x as f32, y as f32);
                let button = |pressed| egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                };
                frame(vec![egui::Event::PointerMoved(pos), button(true)]);
                frame(vec![button(false)]);
            }
        }
        answers
    }

    #[test]
    fn the_error_page_offers_the_load_again_and_a_search_for_an_unknown_name() {
        let mut failure = LoadFailure {
            url: url("https://gjallar.on/"),
            kind: osmena_core::LoadFailureKind::NameNotFound,
            detail: "ERR_NAME_NOT_RESOLVED".to_string(),
        };
        let again = Command::Reload(TabId(7));
        let search = Command::Search {
            tab: TabId(7),
            query: "gjallar.on".to_string(),
        };
        // Wide enough for the buttons side by side, and too narrow.
        for size in [Vec2::new(700.0, 400.0), Vec2::new(200.0, 400.0)] {
            let answers = failure_answers(size, &failure);
            assert_eq!(answers.len(), 2, "{size:?}: {answers:?}");
            assert!(answers.contains(&again) && answers.contains(&search));
        }
        failure.kind = osmena_core::LoadFailureKind::Refused;
        assert_eq!(
            failure_answers(Vec2::new(700.0, 400.0), &failure),
            vec![again]
        );
    }

    #[test]
    fn a_pinned_action_without_a_popup_draws_a_button_named_by_its_title() {
        let ctx = with_fonts();
        let window = one_tab_window();
        let palette = Palette::new(ChromeColor::default(), false);
        let mut state = ChromeState::default();
        // The model cannot tell an action with a popup from one
        // without: both have a title, and both get the button.
        let extension = panel_extension("Panel");
        for _ in 0..2 {
            let _ = ctx.run_ui(Default::default(), |ui| {
                let _ = action_button(ui, &mut state, &palette, &window, &extension);
            });
        }
        assert!(state.action_anchor("ext").is_some());
        assert_eq!(action_tooltip(&extension), "Open the panel");
        // No title to show: the extension's name.
        let untitled = Extension {
            action_title: None,
            ..extension.clone()
        };
        assert_eq!(action_tooltip(&untitled), "Panel");
    }

    #[test]
    fn the_side_panel_header_draws_at_every_window_size() {
        let ctx = with_fonts();
        let panel = side_panel();
        let with_icon = Extension {
            icon: Some(RgbaImage {
                width: 2,
                height: 2,
                rgba: Arc::from(vec![255u8; 16]),
            }),
            ..panel_extension("Reading List")
        };
        let long = panel_extension(
            "An Extension Whose Publisher Put The Whole Pitch In Its Name, Twice Over",
        );
        // With an icon, with a long name and no icon, and with the
        // extension gone from the list.
        let lists: [Vec<Extension>; 3] = [vec![with_icon], vec![long], Vec::new()];
        for (width, height) in [
            (720.0, 420.0),
            (1024.0, 700.0),
            (1600.0, 900.0),
            (2560.0, 1400.0),
        ] {
            let rects = split_content(content_of(width, height), true)
                .panel
                .unwrap_or_else(|| panic!("a {width} by {height} window has room for the panel"));
            for (index, extensions) in lists.iter().enumerate() {
                let mut state = ChromeState::default();
                let mut answered = vec![Command::Quit];
                // Twice: the second frame draws from the cached icon.
                for _ in 0..2 {
                    let _ = ctx.run_ui(Default::default(), |ui| {
                        answered = draw_side_panel_header(
                            ui,
                            &mut state,
                            &rects,
                            ChromeColor::default(),
                            WindowId(1),
                            &panel,
                            extensions,
                        );
                    });
                }
                // Nobody clicked: the header answers nothing.
                assert_eq!(answered, Vec::new(), "{width}x{height}, list {index}");
                // The icon is uploaded once and kept under the id.
                assert_eq!(
                    state.extension_icons.contains_key("ext"),
                    index == 0,
                    "{width}x{height}, list {index}"
                );
            }
        }
    }
}

#[cfg(test)]
mod address_tests;
#[cfg(test)]
mod bookmark_tests;
#[cfg(test)]
mod diagnostics_tests;
#[cfg(test)]
mod drag_tests;
#[cfg(test)]
mod folder_tests;
#[cfg(test)]
mod repaint_tests;
#[cfg(test)]
mod sleep_tests;
