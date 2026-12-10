//! Input for a tab, in the browser's own terms. The shell builds these from
//! window events; each engine crate converts them to its engine's events.
//! This keeps the windowing library out of the engines and the engines out
//! of the shell.

use std::path::PathBuf;

use keyboard_types::{Code, Key, KeyState, Location, Modifiers};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseButton {
    Primary,
    Secondary,
    Auxiliary,
    Back,
    Forward,
    Other(u16),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonAction {
    Down,
    Up,
}

/// A key event in `keyboard-types` terms (the W3C UI Events model).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyInput {
    pub state: KeyState,
    pub key: Key,
    pub code: Code,
    pub location: Location,
    pub modifiers: Modifiers,
    pub repeat: bool,
}

/// Input for a tab. Positions are physical pixels relative to the top-left
/// of the page area (below the toolbar). Every pointer event carries the
/// keyboard modifiers held at that moment, as the window knows them: an
/// engine never infers them from the key events it saw, because a
/// modifier can go down or up while the window is not focused (Alt+Tab
/// takes the Alt release with it).
#[derive(Clone, Debug, PartialEq)]
pub enum EngineInput {
    MouseMove {
        x: f32,
        y: f32,
        modifiers: Modifiers,
    },
    MouseButton {
        action: ButtonAction,
        button: MouseButton,
        x: f32,
        y: f32,
        modifiers: Modifiers,
    },
    /// The pointer left the page area.
    MouseLeft,
    /// Scroll by `(dx, dy)` pixels with the pointer at `(x, y)`; positive
    /// `dy` scrolls towards the top of the page (wheel rolled away from
    /// the user), as in winit.
    Wheel {
        dx: f64,
        dy: f64,
        x: f32,
        y: f32,
        modifiers: Modifiers,
    },
    /// Two fingers spread or pinched on a touchpad with the pointer at
    /// `(x, y)`: magnify the page's picture by `factor` (above 1 larger,
    /// below 1 smaller) about that point, without laying the page out
    /// again. Sent only to an engine whose `EngineInfo::pinch_zoom` is
    /// true; the magnification is the engine's to keep and to bound, and
    /// is no part of the model's zoom.
    Pinch {
        factor: f64,
        x: f32,
        y: f32,
    },
    Key(KeyInput),
    ImeStart,
    ImePreedit(String),
    ImeCommit(String),
    ImeDismissed,
    /// Files dragged in from another application (the desktop, a file
    /// manager) are over the page at `(x, y)`: sent when they arrive
    /// over it and again as they move. The engine tells the page a drag
    /// entered, the first time, and that it moved.
    FilesHovered {
        paths: Vec<PathBuf>,
        x: f32,
        y: f32,
        modifiers: Modifiers,
    },
    /// The files left the page, or their drag was called off.
    FilesLeft,
    /// The files were let go of over the page at `(x, y)`: the page's
    /// `drop`.
    FilesDropped {
        paths: Vec<PathBuf>,
        x: f32,
        y: f32,
        modifiers: Modifiers,
    },
}
