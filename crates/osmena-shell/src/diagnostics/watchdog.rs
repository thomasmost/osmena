//! The watchdog: a thread that posts a beat to the event loop once a
//! second and judges how far the main thread has answered.
//!
//! The judging is [`Judge`], which knows no thread and no clock: it is
//! given the time, the beats sent and answered, and whether the main
//! thread is blocked on purpose.

use std::time::{Duration, Instant};

/// How often the watchdog looks.
pub(crate) const TICK: Duration = Duration::from_secs(1);
/// A beat unanswered this long begins a stall.
pub(crate) const STALL: Duration = Duration::from_secs(2);
/// A beat unanswered this long is a hang.
pub(crate) const HANG: Duration = Duration::from_secs(15);
/// A tick this much later than it was due means the whole process stood
/// still (the system slept, a debugger held it): nothing is concluded
/// from that time.
const LATE: Duration = Duration::from_secs(3);

/// What one look concluded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    Fine,
    /// A beat has gone unanswered for [`STALL`].
    StallBegan,
    /// The stall has lasted [`HANG`].
    Hang,
    /// The main thread is answering again, or is blocked on purpose.
    Recovered {
        stalled: Duration,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Fine,
    Stalled(Instant),
    Hung(Instant),
}

/// Decides stall, hang and recovery. One per process, owned by the
/// watchdog thread.
#[derive(Debug)]
pub(crate) struct Judge {
    last_tick: Option<Instant>,
    answered: u64,
    /// Since when the beat that is out has been waited for.
    waiting: Option<Instant>,
    state: State,
}

impl Default for Judge {
    fn default() -> Self {
        Judge {
            last_tick: None,
            answered: 0,
            waiting: None,
            state: State::Fine,
        }
    }
}

impl Judge {
    /// One look. `sent` and `answered` are the numbers of the last beat
    /// posted and the last one the main thread answered; `modal` says
    /// the main thread is in a phase it is blocked in on purpose.
    pub(crate) fn tick(&mut self, now: Instant, sent: u64, answered: u64, modal: bool) -> Verdict {
        let previous = self.last_tick.replace(now);
        let progressed = answered > self.answered;
        self.answered = answered;
        // The watchdog itself was not running: neither was anything else.
        if let Some(previous) = previous
            && now.duration_since(previous) > TICK + LATE
        {
            self.waiting = None;
            self.state = State::Fine;
            return Verdict::Fine;
        }
        if answered >= sent || progressed || modal {
            self.waiting = None;
            return match std::mem::replace(&mut self.state, State::Fine) {
                State::Fine => Verdict::Fine,
                State::Stalled(since) | State::Hung(since) => Verdict::Recovered {
                    stalled: now.duration_since(since),
                },
            };
        }
        // The beat that is out was posted at the previous look.
        let since = *self.waiting.get_or_insert(previous.unwrap_or(now));
        let waited = now.duration_since(since);
        match self.state {
            State::Fine if waited >= STALL => {
                self.state = State::Stalled(since);
                Verdict::StallBegan
            }
            State::Stalled(since) if waited >= HANG => {
                self.state = State::Hung(since);
                Verdict::Hang
            }
            _ => Verdict::Fine,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A judge and the verdicts of `seconds` looks a second apart, the
    /// main thread answering nothing after beat 1, starting at `start`.
    fn silent(
        judge: &mut Judge,
        start: Instant,
        from: u64,
        seconds: u64,
        modal: bool,
    ) -> Vec<Verdict> {
        (from..from + seconds)
            .map(|s| judge.tick(start + Duration::from_secs(s), 2, 1, modal))
            .collect()
    }

    #[test]
    fn a_main_thread_that_answers_every_beat_is_fine() {
        let mut judge = Judge::default();
        let start = Instant::now();
        for s in 0..120u64 {
            let verdict = judge.tick(start + Duration::from_secs(s), s, s, false);
            assert_eq!(verdict, Verdict::Fine, "at {s} s");
        }
    }

    #[test]
    fn two_seconds_unanswered_begin_a_stall_and_the_answer_ends_it() {
        let mut judge = Judge::default();
        let start = Instant::now();
        assert_eq!(judge.tick(start, 1, 1, false), Verdict::Fine);
        // Beat 2 was posted at 0 s and is never answered.
        assert_eq!(
            silent(&mut judge, start, 1, 4, false),
            [
                Verdict::Fine,
                Verdict::StallBegan,
                Verdict::Fine,
                Verdict::Fine
            ]
        );
        // Answered at 5 s: stalled since the beat was posted.
        assert_eq!(
            judge.tick(start + Duration::from_secs(5), 2, 2, false),
            Verdict::Recovered {
                stalled: Duration::from_secs(5)
            }
        );
        assert_eq!(
            judge.tick(start + Duration::from_secs(6), 3, 3, false),
            Verdict::Fine
        );
    }

    #[test]
    fn fifteen_seconds_unanswered_are_a_hang_reported_once() {
        let mut judge = Judge::default();
        let start = Instant::now();
        judge.tick(start, 1, 1, false);
        let verdicts = silent(&mut judge, start, 1, 30, false);
        assert_eq!(verdicts[1], Verdict::StallBegan);
        assert_eq!(verdicts[14], Verdict::Hang, "at 15 s");
        let hangs = verdicts.iter().filter(|v| **v == Verdict::Hang).count();
        let stalls = verdicts
            .iter()
            .filter(|v| **v == Verdict::StallBegan)
            .count();
        assert_eq!((stalls, hangs), (1, 1));
        // The answer after a hang is a recovery too, with the whole time.
        assert_eq!(
            judge.tick(start + Duration::from_secs(31), 2, 2, false),
            Verdict::Recovered {
                stalled: Duration::from_secs(31)
            }
        );
    }

    #[test]
    fn a_modal_phase_of_a_minute_is_neither_a_stall_nor_a_hang() {
        let mut judge = Judge::default();
        let start = Instant::now();
        judge.tick(start, 1, 1, false);
        let verdicts = silent(&mut judge, start, 1, 60, true);
        assert!(verdicts.iter().all(|v| *v == Verdict::Fine), "{verdicts:?}");
    }

    #[test]
    fn a_block_after_a_modal_phase_is_counted_from_the_phases_end() {
        let mut judge = Judge::default();
        let start = Instant::now();
        judge.tick(start, 1, 1, false);
        // A menu open for a minute, then the main thread blocks without
        // having answered the beat that was out.
        silent(&mut judge, start, 1, 60, true);
        let verdicts = silent(&mut judge, start, 61, 16, false);
        // Counted from 60 s, the last look that saw the menu.
        assert_eq!(verdicts[0], Verdict::Fine, "61 s: one second");
        assert_eq!(verdicts[1], Verdict::StallBegan, "62 s: two seconds");
        assert_eq!(verdicts[14], Verdict::Hang, "75 s: fifteen seconds");
    }

    #[test]
    fn a_stall_that_runs_into_a_modal_phase_ends_there() {
        let mut judge = Judge::default();
        let start = Instant::now();
        judge.tick(start, 1, 1, false);
        // A slow frame (3 s), then the menu it opens.
        assert_eq!(
            silent(&mut judge, start, 1, 3, false),
            [Verdict::Fine, Verdict::StallBegan, Verdict::Fine]
        );
        assert_eq!(
            judge.tick(start + Duration::from_secs(4), 2, 1, true),
            Verdict::Recovered {
                stalled: Duration::from_secs(4)
            }
        );
        let later = silent(&mut judge, start, 5, 60, true);
        assert!(later.iter().all(|v| *v == Verdict::Fine));
    }

    #[test]
    fn a_tick_that_comes_late_starts_the_count_again() {
        let mut judge = Judge::default();
        let start = Instant::now();
        judge.tick(start, 1, 1, false);
        assert_eq!(
            judge.tick(start + Duration::from_secs(1), 2, 1, false),
            Verdict::Fine
        );
        // The process slept for a minute with a beat out.
        assert_eq!(
            judge.tick(start + Duration::from_secs(61), 2, 1, false),
            Verdict::Fine
        );
        // Still unanswered: a stall two seconds after the late look, not at once.
        assert_eq!(
            judge.tick(start + Duration::from_secs(62), 2, 1, false),
            Verdict::Fine
        );
        assert_eq!(
            judge.tick(start + Duration::from_secs(63), 2, 1, false),
            Verdict::StallBegan
        );
    }

    #[test]
    fn a_stall_forgotten_by_a_late_tick_is_not_reported_as_recovered() {
        let mut judge = Judge::default();
        let start = Instant::now();
        judge.tick(start, 1, 1, false);
        silent(&mut judge, start, 1, 3, false);
        judge.tick(start + Duration::from_secs(64), 2, 1, false);
        assert_eq!(
            judge.tick(start + Duration::from_secs(65), 2, 2, false),
            Verdict::Fine
        );
    }
}
