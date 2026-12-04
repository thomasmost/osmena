//! When the tabs behind another have been there long enough to sleep.
//!
//! The shell keeps the clock and the model decides, as with warming: a
//! live tab that is not its window's active tab has a "hidden since"
//! time here, and once `Settings::tab_sleep` has passed the shell sends
//! `Command::SleepTab` for it. The model may refuse, and so may the
//! engine; either way the tab is given another full timeout before it is
//! asked about again, so a tab that cannot sleep costs one question per
//! timeout.
//!
//! A scripted run (`test-hooks`) may give the timeout in seconds, from one
//! second to one day inclusive. Any other value is no time (negative, not
//! finite, under a second, over a day, or beyond `Duration`'s range) and the
//! setting's minutes stand; see `VARIABLE` and `scripted_time`.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use osmena_core::{Browser, TabId, TabSleep};

/// The "hidden since" time of every live tab behind another.
#[derive(Debug, Default)]
pub(crate) struct SleepTimers {
    hidden: HashMap<TabId, Instant>,
}

/// What a tick found.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Tick {
    /// The tabs to send `Command::SleepTab` for, in the order given.
    pub due: Vec<TabId>,
    /// When the next tab is due, for the event loop's wake-up.
    pub next: Option<Instant>,
}

impl SleepTimers {
    /// Look at the clock. `hidden` is every live tab behind another
    /// (`hidden_live_tabs`); `timeout` is the setting, `None` for Off.
    /// A tab seen for the first time starts waiting now; a tab no longer
    /// in `hidden` (shown, closed, asleep) is forgotten; a tab whose time
    /// has come is due and starts waiting again.
    pub(crate) fn tick(
        &mut self,
        hidden: &[TabId],
        timeout: Option<Duration>,
        now: Instant,
    ) -> Tick {
        let Some(timeout) = timeout else {
            self.hidden.clear();
            return Tick::default();
        };
        self.hidden.retain(|tab, _| hidden.contains(tab));
        let mut tick = Tick::default();
        for tab in hidden {
            let since = self.hidden.entry(*tab).or_insert(now);
            if now.saturating_duration_since(*since) >= timeout {
                tick.due.push(*tab);
                *since = now;
            }
            // A deadline past the clock's range is no deadline: the tab is
            // never due, and nothing wakes the loop for it.
            let deadline = since.checked_add(timeout);
            tick.next = crate::repaint::earliest(tick.next, deadline);
        }
        tick
    }

    /// The setting changed: every tab waits the new time from now.
    pub(crate) fn rearm(&mut self, now: Instant) {
        for since in self.hidden.values_mut() {
            *since = now;
        }
    }
}

/// Every tab that has an engine tab and is not its window's active tab,
/// in strip order, window by window.
pub(crate) fn hidden_live_tabs(browser: &Browser) -> Vec<TabId> {
    browser
        .windows
        .iter()
        .flat_map(|w| {
            w.tabs
                .iter()
                .filter(move |t| t.id != w.active && !t.deferred)
                .map(|t| t.id)
        })
        .collect()
}

/// The variable a scripted run sets to make tabs sleep after seconds
/// rather than minutes. Only with the `test-hooks` feature. A time from one
/// second to one day inclusive is used; any other value is no time (negative,
/// not finite, under a second, over a day, or beyond `Duration`'s range) and
/// the setting's minutes stand.
pub(crate) const VARIABLE: &str = "OSMENA_TEST_TAB_SLEEP_SECS";

/// The shortest time a scripted run may give: a shorter one would have the
/// shell ask about every hidden tab on nearly every turn.
#[cfg(feature = "test-hooks")]
const SCRIPTED_MIN: Duration = Duration::from_secs(1);

/// The longest time a scripted run may give: one day.
#[cfg(feature = "test-hooks")]
const SCRIPTED_MAX: Duration = Duration::from_secs(24 * 60 * 60);

/// The timeout in force: the setting's, or a scripted run's.
pub(crate) fn timeout(setting: TabSleep) -> Option<Duration> {
    #[cfg(feature = "test-hooks")]
    {
        hooked(setting.timeout(), test_seconds())
    }
    #[cfg(not(feature = "test-hooks"))]
    {
        setting.timeout()
    }
}

/// A scripted run's seconds stand in for the setting's minutes, but Off
/// stays Off: the model refuses every tab then, whatever the clock says.
/// A value that is no time is ignored and the setting's minutes stand (see
/// `scripted_time` for which values those are and why).
#[cfg(feature = "test-hooks")]
fn hooked(setting: Option<Duration>, seconds: Option<f64>) -> Option<Duration> {
    let scripted = seconds.and_then(scripted_time);
    match setting {
        None => None,
        Some(setting) => scripted.or(Some(setting)),
    }
}

/// The timeout a scripted run's seconds give: a time from one second to one
/// day inclusive. Anything else is no time and gives `None`: negative, not
/// finite, under a second, over a day, or beyond `Duration`'s range. A time
/// under a second would have the shell ask about every hidden tab on nearly
/// every turn; a time too large cannot be added to the clock.
#[cfg(feature = "test-hooks")]
fn scripted_time(seconds: f64) -> Option<Duration> {
    Duration::try_from_secs_f64(seconds)
        .ok()
        .filter(|time| (SCRIPTED_MIN..=SCRIPTED_MAX).contains(time))
}

/// What the variable's text gives, and the line that says what became of
/// it: the seconds kept (`Some` only for an accepted time) and the line.
#[cfg(feature = "test-hooks")]
fn hook_line(text: &str) -> (Option<f64>, String) {
    let text = text.trim();
    match text.parse::<f64>() {
        Err(_) => (
            None,
            format!(
                "TEST HOOK: {VARIABLE} is {text:?}, which is not a number of seconds: \
                 the setting's minutes stand"
            ),
        ),
        Ok(seconds) if scripted_time(seconds).is_some() => (
            Some(seconds),
            format!(
                "TEST HOOK: tabs sleep after {seconds} s behind another, unless Tab sleep is off"
            ),
        ),
        Ok(seconds) => (
            None,
            format!(
                "TEST HOOK: {VARIABLE} is {seconds}, which is no time (from {} to {} s): \
                 the setting's minutes stand",
                SCRIPTED_MIN.as_secs(),
                SCRIPTED_MAX.as_secs()
            ),
        ),
    }
}

/// The variable's value, read once: kept only when it is a time (see
/// `scripted_time`), with the line that says what became of it.
#[cfg(feature = "test-hooks")]
fn test_seconds() -> Option<f64> {
    static SECONDS: std::sync::OnceLock<Option<f64>> = std::sync::OnceLock::new();
    *SECONDS.get_or_init(|| {
        let (seconds, line) = hook_line(&std::env::var(VARIABLE).ok()?);
        log::warn!("{line}");
        seconds
    })
}

/// A build without hooks says so when the variable is set.
#[cfg(not(feature = "test-hooks"))]
pub(crate) fn warn_of_hook_asked() {
    if std::env::var_os(VARIABLE).is_some() {
        log::warn!(
            "{VARIABLE} is set, but this build has no test hooks: build with `--features test-hooks`"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TIMEOUT: Duration = Duration::from_secs(600);

    #[test]
    fn a_tab_is_not_due_until_it_has_been_hidden_for_the_timeout() {
        let mut timers = SleepTimers::default();
        let start = Instant::now();
        let (a, b) = (TabId(1), TabId(2));
        assert_eq!(
            timers.tick(&[a, b], Some(TIMEOUT), start),
            Tick {
                due: vec![],
                next: Some(start + TIMEOUT)
            }
        );
        let almost = start + TIMEOUT - Duration::from_secs(1);
        assert!(timers.tick(&[a, b], Some(TIMEOUT), almost).due.is_empty());
        let tick = timers.tick(&[a, b], Some(TIMEOUT), start + TIMEOUT);
        assert_eq!(tick.due, vec![a, b], "both, in strip order");
    }

    #[test]
    fn a_tab_that_was_due_waits_another_full_timeout() {
        let mut timers = SleepTimers::default();
        let start = Instant::now();
        let a = TabId(1);
        timers.tick(&[a], Some(TIMEOUT), start);
        let first = start + TIMEOUT;
        assert_eq!(timers.tick(&[a], Some(TIMEOUT), first).due, vec![a]);
        // Refused, or it did not sleep: still hidden, still live.
        let tick = timers.tick(&[a], Some(TIMEOUT), first + Duration::from_secs(1));
        assert_eq!(
            tick,
            Tick {
                due: vec![],
                next: Some(first + TIMEOUT)
            }
        );
        assert_eq!(
            timers.tick(&[a], Some(TIMEOUT), first + TIMEOUT).due,
            vec![a]
        );
    }

    #[test]
    fn a_tab_hidden_later_has_its_own_time() {
        let mut timers = SleepTimers::default();
        let start = Instant::now();
        let (a, b) = (TabId(1), TabId(2));
        timers.tick(&[a], Some(TIMEOUT), start);
        let later = start + Duration::from_secs(100);
        assert_eq!(
            timers.tick(&[a, b], Some(TIMEOUT), later).next,
            Some(start + TIMEOUT)
        );
        let tick = timers.tick(&[a, b], Some(TIMEOUT), start + TIMEOUT);
        assert_eq!(tick.due, vec![a]);
        assert_eq!(tick.next, Some(later + TIMEOUT), "b's turn is next");
    }

    #[test]
    fn a_tab_that_was_shown_starts_over_when_hidden_again() {
        let mut timers = SleepTimers::default();
        let start = Instant::now();
        let a = TabId(1);
        timers.tick(&[a], Some(TIMEOUT), start);
        let shown = start + Duration::from_secs(500);
        assert_eq!(timers.tick(&[], Some(TIMEOUT), shown), Tick::default());
        let hidden = start + Duration::from_secs(550);
        timers.tick(&[a], Some(TIMEOUT), hidden);
        assert!(
            timers
                .tick(&[a], Some(TIMEOUT), start + TIMEOUT)
                .due
                .is_empty()
        );
        assert_eq!(
            timers.tick(&[a], Some(TIMEOUT), hidden + TIMEOUT).due,
            vec![a]
        );
    }

    #[test]
    fn off_clears_the_timers_and_wakes_nobody() {
        let mut timers = SleepTimers::default();
        let start = Instant::now();
        let a = TabId(1);
        timers.tick(&[a], Some(TIMEOUT), start);
        assert_eq!(
            timers.tick(&[a], None, start + TIMEOUT * 2),
            Tick::default()
        );
        // Switched on again: a full wait from then.
        let on = start + TIMEOUT * 3;
        let tick = timers.tick(&[a], Some(TIMEOUT), on);
        assert_eq!(
            tick,
            Tick {
                due: vec![],
                next: Some(on + TIMEOUT)
            }
        );
    }

    #[test]
    fn a_timeout_too_long_for_the_clock_makes_no_tab_due_and_sets_no_deadline() {
        let mut timers = SleepTimers::default();
        let start = Instant::now();
        let a = TabId(1);
        let none = Tick {
            due: vec![],
            next: None,
        };
        assert_eq!(timers.tick(&[a], Some(Duration::MAX), start), none);
        let later = start + TIMEOUT * 1000;
        assert_eq!(timers.tick(&[a], Some(Duration::MAX), later), none);
    }

    #[test]
    fn a_changed_setting_makes_every_tab_wait_the_new_time_from_now() {
        let mut timers = SleepTimers::default();
        let start = Instant::now();
        let (a, b) = (TabId(1), TabId(2));
        timers.tick(&[a, b], Some(TIMEOUT), start);
        let changed = start + Duration::from_secs(590);
        timers.rearm(changed);
        let shorter = Duration::from_secs(300);
        let tick = timers.tick(&[a, b], Some(shorter), start + TIMEOUT);
        assert_eq!(
            tick,
            Tick {
                due: vec![],
                next: Some(changed + shorter)
            }
        );
        assert_eq!(
            timers.tick(&[a, b], Some(shorter), changed + shorter).due,
            vec![a, b]
        );
    }

    #[test]
    fn the_hidden_live_tabs_are_those_behind_each_windows_own_active_tab_in_strip_order() {
        use osmena_core::{Profile, Settings, Tab, Window, WindowId};
        use std::path::PathBuf;
        use url::Url;

        let profile = Profile {
            name: "default".to_string(),
            dir: PathBuf::from("profile"),
            engine_dir: PathBuf::from("profile/engine"),
            guest: false,
        };
        let mut b = Browser::new(profile, Settings::default());
        let page = |n: u64| {
            Tab::new(
                TabId(n),
                Url::parse(&format!("https://site{n}.example/")).expect("a test address"),
            )
        };
        // The first window: the second tab is active, the third asleep.
        let mut first = Window::with_tab(WindowId(1), page(1));
        first.tabs.push(page(2));
        first.tabs.push(page(3));
        first.tabs[2].deferred = true;
        first.active = TabId(2);
        b.windows.push(first);
        // The second window: its active tab is the third of four, not the
        // first, and its second tab is asleep.
        let mut second = Window::with_tab(WindowId(2), page(4));
        second.tabs.push(page(5));
        second.tabs.push(page(6));
        second.tabs.push(page(7));
        second.tabs[1].deferred = true;
        second.active = TabId(6);
        b.windows.push(second);
        assert_eq!(
            hidden_live_tabs(&b),
            vec![TabId(1), TabId(4), TabId(7)],
            "the first window's tab behind its active one, then the second window's, \
             each judged by its own active tab"
        );
    }

    #[cfg(feature = "test-hooks")]
    #[test]
    fn a_scripted_runs_seconds_stand_in_for_the_minutes_but_off_stays_off() {
        let setting = Some(Duration::from_secs(900));
        assert_eq!(hooked(setting, Some(20.0)), Some(Duration::from_secs(20)));
        assert_eq!(hooked(setting, None), setting);
        assert_eq!(hooked(None, Some(20.0)), None);
        assert_eq!(hooked(setting, Some(-1.0)), setting, "not a time");
        assert_eq!(hooked(setting, Some(0.0)), setting, "zero is no timeout");
        assert_eq!(hooked(setting, Some(1e-12)), setting, "under a second");
        assert_eq!(hooked(setting, Some(f64::NAN)), setting, "not a number");
        assert_eq!(hooked(setting, Some(f64::INFINITY)), setting, "not finite");
    }

    #[cfg(feature = "test-hooks")]
    #[test]
    fn a_scripted_time_is_from_a_second_to_a_day_inclusive() {
        assert_eq!(scripted_time(1.0), Some(Duration::from_secs(1)));
        assert_eq!(scripted_time(86400.0), Some(Duration::from_secs(86400)));
        assert_eq!(scripted_time(0.999), None, "under a second");
        assert_eq!(scripted_time(86400.5), None, "over a day");
        assert_eq!(scripted_time(86401.0), None, "over a day");
        assert_eq!(
            scripted_time(1e19),
            None,
            "over a day, and more than the clock can add"
        );
        assert_eq!(scripted_time(1e20), None, "beyond Duration's range");
        let setting = Some(Duration::from_secs(900));
        assert_eq!(hooked(setting, Some(0.999)), setting, "the minutes stand");
        assert_eq!(hooked(setting, Some(1e19)), setting, "the minutes stand");
        assert_eq!(hooked(setting, Some(1e20)), setting, "the minutes stand");
    }

    #[cfg(feature = "test-hooks")]
    #[test]
    fn the_hook_line_for_an_accepted_time_keeps_it_and_says_off_stays_off() {
        assert_eq!(
            hook_line(" 20 "),
            (
                Some(20.0),
                "TEST HOOK: tabs sleep after 20 s behind another, unless Tab sleep is off"
                    .to_string()
            )
        );
    }

    #[cfg(feature = "test-hooks")]
    #[test]
    fn the_hook_line_for_a_number_that_is_no_time_keeps_nothing_and_says_so() {
        assert_eq!(
            hook_line("0.999"),
            (
                None,
                "TEST HOOK: OSMENA_TEST_TAB_SLEEP_SECS is 0.999, which is no time \
                 (from 1 to 86400 s): the setting's minutes stand"
                    .to_string()
            )
        );
    }

    #[cfg(feature = "test-hooks")]
    #[test]
    fn the_hook_line_for_a_value_that_is_not_a_number_keeps_nothing_and_says_so() {
        assert_eq!(
            hook_line("5s"),
            (
                None,
                "TEST HOOK: OSMENA_TEST_TAB_SLEEP_SECS is \"5s\", which is not a number \
                 of seconds: the setting's minutes stand"
                    .to_string()
            )
        );
    }
}
