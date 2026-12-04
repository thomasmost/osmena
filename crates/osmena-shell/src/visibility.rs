//! Whether anyone can see a browser window.
//!
//! A window fully covered by others, or minimised, draws nothing and its
//! page is told it is hidden. The window system says so in different
//! ways: macOS (and X11) with `WindowEvent::Occluded`, which a minimised
//! window gets too; Windows with a `Resized` to nothing on minimise and a
//! real size on restore. A window that is given the keyboard is on
//! screen whatever was said before, so focus uncovers.

/// What the window system last said of a window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Visibility {
    occluded: bool,
    minimized: bool,
}

/// What a change means for the window's pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Turn {
    /// Nothing to do.
    Same,
    /// The window can no longer be seen: hide the views it draws.
    Covered,
    /// The window can be seen again: show them and draw.
    Uncovered,
}

impl Visibility {
    /// Nobody can see the window: it draws no frame.
    pub(crate) fn covered(self) -> bool {
        self.occluded || self.minimized
    }

    /// `WindowEvent::Occluded`.
    pub(crate) fn occluded(&mut self, occluded: bool) -> Turn {
        self.change(|v| v.occluded = occluded)
    }

    /// `WindowEvent::Resized`: a size of nothing is a minimised window
    /// where the system says it that way.
    pub(crate) fn resized(&mut self, width: u32, height: u32) -> Turn {
        self.change(|v| v.minimized = width == 0 || height == 0)
    }

    /// `WindowEvent::Focused(true)`: a window with the keyboard is on
    /// screen, whatever was last said.
    pub(crate) fn focused(&mut self) -> Turn {
        self.change(|v| *v = Visibility::default())
    }

    fn change(&mut self, change: impl FnOnce(&mut Visibility)) -> Turn {
        let before = self.covered();
        change(self);
        match (before, self.covered()) {
            (false, true) => Turn::Covered,
            (true, false) => Turn::Uncovered,
            _ => Turn::Same,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_starts_in_sight() {
        assert!(!Visibility::default().covered());
    }

    #[test]
    fn a_window_covered_and_uncovered_turns_once_each_way() {
        let mut v = Visibility::default();
        assert_eq!(v.occluded(true), Turn::Covered);
        assert!(v.covered());
        assert_eq!(v.occluded(true), Turn::Same, "said twice");
        assert_eq!(v.occluded(false), Turn::Uncovered);
        assert!(!v.covered());
        assert_eq!(v.occluded(false), Turn::Same);
    }

    #[test]
    fn a_window_minimised_by_a_size_of_nothing_is_restored_by_a_real_one() {
        let mut v = Visibility::default();
        assert_eq!(v.resized(800, 600), Turn::Same, "an ordinary resize");
        assert_eq!(v.resized(0, 0), Turn::Covered);
        assert_eq!(v.resized(0, 0), Turn::Same);
        assert_eq!(v.resized(800, 600), Turn::Uncovered);
    }

    #[test]
    fn a_window_both_minimised_and_covered_is_seen_only_when_neither() {
        let mut v = Visibility::default();
        assert_eq!(v.resized(0, 0), Turn::Covered);
        assert_eq!(v.occluded(true), Turn::Same, "covered already");
        assert_eq!(v.resized(800, 600), Turn::Same, "still occluded");
        assert_eq!(v.occluded(false), Turn::Uncovered);
    }

    #[test]
    fn focus_gained_while_covered_uncovers() {
        let mut v = Visibility::default();
        v.occluded(true);
        assert_eq!(v.focused(), Turn::Uncovered);
        assert!(!v.covered());
        assert_eq!(v.focused(), Turn::Same, "focus on a window in sight");
    }

    #[test]
    fn a_window_minimised_to_nothing_is_uncovered_by_focus_and_stays_in_sight() {
        let mut v = Visibility::default();
        assert_eq!(v.resized(0, 0), Turn::Covered);
        assert_eq!(v.focused(), Turn::Uncovered);
        assert!(!v.covered());
        assert_eq!(v.resized(800, 600), Turn::Same, "the next real size");
        assert!(!v.covered());
    }

    #[test]
    fn a_size_with_one_dimension_of_nothing_is_a_minimised_window() {
        let mut tall = Visibility::default();
        assert_eq!(tall.resized(0, 600), Turn::Covered, "no width");
        let mut wide = Visibility::default();
        assert_eq!(wide.resized(800, 0), Turn::Covered, "no height");
    }
}
