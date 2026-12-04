//! When the macOS menu bar's entries are worth building again.
//!
//! The entries are built from the front profile's model (its focused
//! window, the closed tabs, the keymap, bookmarks, history, profiles, the
//! update status). Building them in every `Shell::about_to_wait`, after
//! every batch of events, was a cost of every turn of the event loop;
//! they are built when the profile in front changed, when that profile
//! says its model moved (`ProfileApp::menu_revision`), and once a beat
//! regardless, so a change nobody counted is at most a second late.

/// What the menu bar was last built from.
#[derive(Debug, Default)]
pub(crate) struct MenuWatch {
    seen: Option<(String, u64)>,
}

impl MenuWatch {
    /// Whether the bar must be built for `profile` at `revision`; records
    /// the pair when it must.
    pub(crate) fn due(&mut self, profile: &str, revision: u64) -> bool {
        let same = self
            .seen
            .as_ref()
            .is_some_and(|(name, seen)| name == profile && *seen == revision);
        if !same {
            self.seen = Some((profile.to_string(), revision));
        }
        !same
    }

    /// Forget what was seen: the next `due` is true. Called once a beat.
    pub(crate) fn expire(&mut self) {
        self.seen = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_is_built_once_and_then_only_on_a_change() {
        let mut watch = MenuWatch::default();
        assert!(watch.due("work", 4), "the first time");
        assert!(!watch.due("work", 4), "nothing changed");
        assert!(!watch.due("work", 4));
        assert!(watch.due("work", 5), "the model moved");
        assert!(!watch.due("work", 5));
    }

    #[test]
    fn another_profile_in_front_builds_the_bar_even_at_the_same_revision() {
        let mut watch = MenuWatch::default();
        assert!(watch.due("work", 4));
        assert!(watch.due("home", 4));
        assert!(!watch.due("home", 4));
    }

    #[test]
    fn a_beat_makes_the_next_look_build_it() {
        let mut watch = MenuWatch::default();
        assert!(watch.due("work", 4));
        watch.expire();
        assert!(watch.due("work", 4));
        assert!(!watch.due("work", 4));
    }
}
