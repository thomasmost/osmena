//! Files dragged into a browser window from another application.
//!
//! winit says which files hover over the window (`HoveredFile`, once
//! each, as they arrive), that they left (`HoveredFileCancelled`) and
//! that they were dropped (`DroppedFile`, once each), and never where:
//! no pointer event comes while the system's drag is on. So the window
//! asks the system for the pointer on a short timer while files hover
//! ([`pointer_in`]) and [`FileDrag`] turns that into what the view under
//! it is told: `EngineInput::FilesHovered` as the files come over a page
//! and move, `FilesLeft` when they go off it, `FilesDropped` for the
//! drop. A drop on the chrome is nobody's.

use std::path::PathBuf;

use keyboard_types::Modifiers;
use osmena_core::{EngineInput, TabId};

/// The view under the pointer and the pointer's place in it (physical
/// pixels from the view's top left).
pub(crate) type Under = Option<(TabId, f32, f32)>;

/// One drag of files over a window, from its arrival to its end.
#[derive(Debug, Default)]
pub(crate) struct FileDrag {
    hovered: Vec<PathBuf>,
    dropped: Vec<PathBuf>,
    cancelled: bool,
    /// The view last told the files are over it, and where.
    over: Option<(TabId, f32, f32)>,
}

impl FileDrag {
    /// A file came over the window (`HoveredFile`).
    pub(crate) fn hovered(&mut self, path: PathBuf) {
        if self.cancelled || !self.dropped.is_empty() {
            // The end of the drag before was never ticked: this is a
            // new one.
            let over = self.over.take();
            *self = FileDrag::default();
            self.over = over;
        }
        self.hovered.push(path);
    }

    /// The files left the window (`HoveredFileCancelled`).
    pub(crate) fn cancelled(&mut self) {
        self.cancelled = true;
    }

    /// A file was let go of (`DroppedFile`).
    pub(crate) fn dropped(&mut self, path: PathBuf) {
        self.dropped.push(path);
    }

    /// Whether a drag is on, or its end is still to be told: the window
    /// keeps ticking while it is.
    pub(crate) fn active(&self) -> bool {
        !self.hovered.is_empty() || !self.dropped.is_empty() || self.over.is_some()
    }

    /// What to tell which view now, with the pointer over `under`. Ends
    /// the drag when it was dropped or called off.
    pub(crate) fn tick(&mut self, under: Under, modifiers: Modifiers) -> Vec<(TabId, EngineInput)> {
        let mut out = Vec::new();
        let leave =
            |over: &mut Option<(TabId, f32, f32)>, out: &mut Vec<_>, staying: Option<TabId>| {
                if let Some((view, ..)) = *over
                    && staying != Some(view)
                {
                    out.push((view, EngineInput::FilesLeft));
                    *over = None;
                }
            };
        if !self.dropped.is_empty() {
            let paths = std::mem::take(&mut self.dropped);
            leave(&mut self.over, &mut out, under.map(|(view, ..)| view));
            if let Some((view, x, y)) = under {
                out.push((
                    view,
                    EngineInput::FilesDropped {
                        paths,
                        x,
                        y,
                        modifiers,
                    },
                ));
            }
            *self = FileDrag::default();
        } else if self.cancelled || self.hovered.is_empty() {
            leave(&mut self.over, &mut out, None);
            *self = FileDrag::default();
        } else {
            leave(&mut self.over, &mut out, under.map(|(view, ..)| view));
            if let Some((view, x, y)) = under
                && under != self.over
            {
                out.push((
                    view,
                    EngineInput::FilesHovered {
                        paths: self.hovered.clone(),
                        x,
                        y,
                        modifiers,
                    },
                ));
                self.over = under;
            }
        }
        out
    }
}

/// Where the pointer is over `window`'s content, in physical pixels from
/// its top left, asked of the system: the one way to know during a drag
/// from another application. `None` where the system is not asked (the
/// window's last pointer event then has to do).
#[cfg(target_os = "macos")]
pub(crate) fn pointer_in(
    window: &winit::window::Window,
) -> Option<winit::dpi::PhysicalPosition<f64>> {
    use objc2::msg_send;
    use objc2::runtime::AnyObject;
    use objc2_foundation::NSPoint;
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let handle = window.window_handle().ok()?;
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return None;
    };
    // SAFETY: plain AppKit getters on the window's live content view, on
    // the main thread (the event loop's); the window is nil-checked.
    let point: NSPoint = unsafe {
        let view: &AnyObject = handle.ns_view.cast::<AnyObject>().as_ref();
        let ns_window: *mut AnyObject = msg_send![view, window];
        let ns_window = ns_window.as_ref()?;
        let in_window: NSPoint = msg_send![ns_window, mouseLocationOutsideOfEventStream];
        // winit's view is flipped: its points count from the top left,
        // as the pointer events it reports do.
        msg_send![view, convertPoint: in_window, fromView: std::ptr::null::<AnyObject>()]
    };
    let scale = window.scale_factor();
    Some(winit::dpi::PhysicalPosition::new(
        point.x * scale,
        point.y * scale,
    ))
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn pointer_in(
    _window: &winit::window::Window,
) -> Option<winit::dpi::PhysicalPosition<f64>> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str) -> PathBuf {
        PathBuf::from(name)
    }

    fn hover(view: u64, x: f32, y: f32, names: &[&str]) -> (TabId, EngineInput) {
        (
            TabId(view),
            EngineInput::FilesHovered {
                paths: names.iter().map(|n| file(n)).collect(),
                x,
                y,
                modifiers: Modifiers::empty(),
            },
        )
    }

    const NONE: Modifiers = Modifiers::empty();

    #[test]
    fn files_over_a_page_enter_move_and_drop() {
        let mut drag = FileDrag::default();
        assert!(!drag.active());
        drag.hovered(file("/a.png"));
        drag.hovered(file("/b.png"));
        assert!(drag.active());
        assert_eq!(
            drag.tick(Some((TabId(1), 10.0, 20.0)), NONE),
            vec![hover(1, 10.0, 20.0, &["/a.png", "/b.png"])]
        );
        // Resting, nothing is said again; moved, the page hears of it.
        assert_eq!(drag.tick(Some((TabId(1), 10.0, 20.0)), NONE), vec![]);
        assert_eq!(
            drag.tick(Some((TabId(1), 30.0, 40.0)), NONE),
            vec![hover(1, 30.0, 40.0, &["/a.png", "/b.png"])]
        );
        drag.dropped(file("/a.png"));
        drag.dropped(file("/b.png"));
        assert_eq!(
            drag.tick(Some((TabId(1), 31.0, 41.0)), NONE),
            vec![(
                TabId(1),
                EngineInput::FilesDropped {
                    paths: vec![file("/a.png"), file("/b.png")],
                    x: 31.0,
                    y: 41.0,
                    modifiers: NONE,
                }
            )]
        );
        assert!(!drag.active(), "the drop ends the drag");
        assert_eq!(drag.tick(Some((TabId(1), 31.0, 41.0)), NONE), vec![]);
    }

    #[test]
    fn files_that_go_off_the_page_leave_it() {
        let mut drag = FileDrag::default();
        drag.hovered(file("/a.png"));
        assert_eq!(drag.tick(None, NONE), vec![], "over the chrome: nobody's");
        drag.tick(Some((TabId(1), 5.0, 5.0)), NONE);
        assert_eq!(
            drag.tick(None, NONE),
            vec![(TabId(1), EngineInput::FilesLeft)]
        );
        assert!(drag.active(), "the files still hover over the window");
        // Onto a side panel's view: the page before it is not told
        // twice, the panel is told they came.
        assert_eq!(
            drag.tick(Some((TabId(7), 1.0, 2.0)), NONE),
            vec![hover(7, 1.0, 2.0, &["/a.png"])]
        );
        assert_eq!(
            drag.tick(Some((TabId(1), 3.0, 4.0)), NONE),
            vec![
                (TabId(7), EngineInput::FilesLeft),
                hover(1, 3.0, 4.0, &["/a.png"])
            ]
        );
    }

    #[test]
    fn a_drag_called_off_leaves_and_a_drop_on_the_chrome_is_nobodys() {
        let mut drag = FileDrag::default();
        drag.hovered(file("/a.png"));
        drag.tick(Some((TabId(1), 5.0, 5.0)), NONE);
        drag.cancelled();
        assert_eq!(
            drag.tick(Some((TabId(1), 5.0, 5.0)), NONE),
            vec![(TabId(1), EngineInput::FilesLeft)]
        );
        assert!(!drag.active());

        drag.hovered(file("/b.png"));
        drag.tick(Some((TabId(1), 5.0, 5.0)), NONE);
        drag.dropped(file("/b.png"));
        assert_eq!(
            drag.tick(None, NONE),
            vec![(TabId(1), EngineInput::FilesLeft)],
            "let go of over the toolbar: the page is told the files left"
        );
        assert!(!drag.active());
    }

    #[test]
    fn a_new_drag_starts_clean_after_one_whose_end_was_never_ticked() {
        let mut drag = FileDrag::default();
        drag.hovered(file("/a.png"));
        drag.cancelled();
        drag.hovered(file("/b.png"));
        assert_eq!(
            drag.tick(Some((TabId(1), 1.0, 1.0)), NONE),
            vec![hover(1, 1.0, 1.0, &["/b.png"])]
        );
    }
}
