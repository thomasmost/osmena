//! At most one pump of the engines a pass of the event loop, for an
//! engine's wake.
//!
//! An engine asks for a turn through its `Waker`, which sends
//! `AppEvent::Wake`. winit hands the user events over in one drain, and
//! on macOS that drain takes every event sent while it runs: an engine
//! whose spin asks for another turn (one does, hundreds of times a
//! second, while a native dialog of its own is on screen) keeps the drain
//! going for ever, and the system never gets to deliver a click, a key
//! or a frame. So a wake that finds the engines already pumped in this
//! pass is owed, not served, and the pass ends; `Shell::about_to_wait`
//! sends one wake for whatever is owed, which the next pass serves after
//! the system has had its turn. A pump for any other reason (a window's
//! event, a menu pick) still runs, and counts.

/// Whether the engines were pumped in this pass, and whether a wake is
/// owed for the next.
#[derive(Debug, Default)]
pub(crate) struct PumpGate {
    pumped: bool,
    owed: bool,
}

impl PumpGate {
    /// An engine's wake arrived: true when it is to be served now, false
    /// when the engines were pumped in this pass already (it is then
    /// owed).
    pub(crate) fn wake(&mut self) -> bool {
        if self.pumped {
            self.owed = true;
            false
        } else {
            true
        }
    }

    /// The engines were pumped, for a wake or for anything else.
    pub(crate) fn pumped(&mut self) {
        self.pumped = true;
    }

    /// The pass is over (winit is about to wait): true when a wake was
    /// owed, which the caller sends again for the next pass.
    pub(crate) fn pass_ended(&mut self) -> bool {
        self.pumped = false;
        std::mem::take(&mut self.owed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_wake_of_a_pass_is_served() {
        let mut gate = PumpGate::default();
        assert!(gate.wake());
        gate.pumped();
        assert!(!gate.pass_ended(), "nothing was owed");
    }

    #[test]
    fn a_wake_after_a_pump_in_the_same_pass_is_owed_and_asked_for_once() {
        let mut gate = PumpGate::default();
        assert!(gate.wake());
        gate.pumped();
        // The spin asked for more, many times over.
        for _ in 0..500 {
            assert!(!gate.wake());
        }
        assert!(gate.pass_ended(), "one wake is owed to the next pass");
        assert!(gate.wake(), "and the next pass serves it");
        gate.pumped();
        assert!(!gate.pass_ended());
    }

    #[test]
    fn a_pump_for_a_window_event_counts_against_a_later_wake() {
        let mut gate = PumpGate::default();
        gate.pumped();
        assert!(!gate.wake());
        assert!(gate.pass_ended());
    }

    #[test]
    fn a_wake_never_served_in_a_pass_leaves_nothing_owed() {
        let mut gate = PumpGate::default();
        assert!(!gate.pass_ended());
        assert!(gate.wake());
        // The caller did not pump (the shell was exiting): nothing owed.
        assert!(!gate.pass_ended());
    }

    /// The drain of a pass, as winit runs it on macOS: every wake sent
    /// while it runs is handed over in the same drain. A spin that sends
    /// a wake must not keep the drain going.
    #[test]
    fn a_self_renewing_wake_ends_the_drain_after_one_pump() {
        let mut gate = PumpGate::default();
        let mut queue = std::collections::VecDeque::from([()]);
        let mut pumps = 0;
        let mut handled = 0;
        while queue.pop_front().is_some() {
            handled += 1;
            assert!(handled < 100, "the drain did not end");
            if gate.wake() {
                gate.pumped();
                pumps += 1;
                queue.push_back(()); // the spin asks for another turn
            }
        }
        assert_eq!(pumps, 1);
        assert!(gate.pass_ended());
    }
}
