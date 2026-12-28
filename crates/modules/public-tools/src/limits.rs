// SPDX-License-Identifier: Apache-2.0
//! How often one caller may run a check, and how many run at once. The counts are there to stop abuse: they live in the
//! memory of this process and end with it.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use ever_pinler_core::problem::Problem;
use ever_pinler_http::ApiError;
use time::{Duration, OffsetDateTime};

use crate::caller::Caller;

/// With more windows than this the ended ones are thrown away.
const MANY_WINDOWS: usize = 20_000;
/// The wait after too many checks at once.
const BUSY_SECONDS: u64 = 30;
const BUSY: &str =
    "Pinler is running as many of these checks as it can right now. Try again in a minute.";

const DAY_IS_FULL: &str =
    "This tool reached its daily limit on this installation. Try again tomorrow.";

/// The checks that share a limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Class {
    /// Works on a text the caller sends.
    Text,
    /// Reads a page or a file of a site.
    Check,
    /// Reads several pages of a site.
    Site,
    /// Asks the writing model of the operator.
    Model,
    /// Asks the keyword supplier of the operator.
    Keywords,
}

/// The limits of a class.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Rule {
    /// How many one caller may start in a window.
    pub(crate) for_a_caller: u32,
    /// How long a window is. It begins with the first call and does not move.
    pub(crate) window: Duration,
    /// How many run at once in this process, whoever started them.
    at_once: u32,
}

impl Class {
    pub(crate) const fn rule(self) -> Rule {
        let (for_a_caller, minutes, at_once) = match self {
            Self::Text => (120, 10, 32),
            Self::Check => (30, 10, 16),
            Self::Site => (3, 60, 2),
            Self::Model => (10, 60, 4),
            Self::Keywords => (5, 60, 2),
        };
        Rule {
            for_a_caller,
            window: Duration::minutes(minutes),
            at_once,
        }
    }
}

/// Why a check does not start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// As many of the class run as may.
    Busy,
    /// The caller used up the window.
    Window { rule: Rule, seconds: u64 },
    /// Everybody together used up the day.
    Day { seconds: u64 },
}

impl From<Refusal> for ApiError {
    /// Programs of the old server read `statusCode` and `message`, so both stay.
    fn from(refusal: Refusal) -> Self {
        let (problem, seconds) = match refusal {
            Refusal::Busy => (Problem::unavailable("busy", BUSY), BUSY_SECONDS),
            Refusal::Window { rule, seconds } => {
                let window = window_in_words(rule.window);
                let sentence = format!(
                    "You have run {} of these checks in {window}.",
                    rule.for_a_caller
                );
                (Problem::new(429, "too_many_requests", sentence), seconds)
            }
            Refusal::Day { seconds } => {
                (Problem::new(429, "too_many_requests", DAY_IS_FULL), seconds)
            }
        };
        let status = problem.status;
        Self::from(problem.with("statusCode", status)).retry_after(seconds)
    }
}

fn window_in_words(window: Duration) -> String {
    if window >= Duration::HOUR {
        return "an hour".to_owned();
    }
    format!("{} minutes", window.whole_minutes())
}

/// The counts of every class.
#[derive(Debug, Default)]
pub(crate) struct Limits(Mutex<Counts>);

#[derive(Debug, Default)]
struct Counts {
    windows: HashMap<(Class, Caller), Window>,
    running: HashMap<Class, u32>,
}

#[derive(Debug, Clone, Copy)]
struct Window {
    count: u32,
    ends_at: OffsetDateTime,
}

impl Limits {
    /// Counts a check and lets it start. A refused one counts nowhere; one that fails later counts.
    pub(crate) fn start(
        self: &Arc<Self>,
        class: Class,
        caller: &Caller,
        now: OffsetDateTime,
    ) -> Result<Running, Refusal> {
        let rule = class.rule();
        let mut counts = self.counts();
        let running = counts.running.get(&class).copied().unwrap_or_default();
        if running >= rule.at_once {
            return Err(Refusal::Busy);
        }
        let window = counts.window(class, caller, now);
        if window.count >= rule.for_a_caller {
            let seconds = seconds_until(window.ends_at, now);
            return Err(Refusal::Window { rule, seconds });
        }
        window.count += 1;
        counts.running.insert(class, running + 1);
        Ok(Running {
            limits: Arc::clone(self),
            class,
        })
    }

    /// No step leaves the counts half written, so they are good after a panic too.
    fn counts(&self) -> MutexGuard<'_, Counts> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Counts {
    /// The window of a caller, a new one when there is none or it ended.
    fn window(&mut self, class: Class, caller: &Caller, now: OffsetDateTime) -> &mut Window {
        let key = (class, caller.clone());
        // Only a new window makes the list longer, so a caller who keeps calling does not have it read through each time.
        if self.windows.len() > MANY_WINDOWS && !self.windows.contains_key(&key) {
            self.windows.retain(|_, window| window.ends_at > now);
        }
        let fresh = Window {
            count: 0,
            ends_at: now + class.rule().window,
        };
        let window = self.windows.entry(key).or_insert(fresh);
        if window.ends_at <= now {
            *window = fresh;
        }
        window
    }
}

/// Whole seconds, rounded up, at least one.
pub(crate) fn seconds_until(time: OffsetDateTime, now: OffsetDateTime) -> u64 {
    let milliseconds = u64::try_from((time - now).whole_milliseconds()).unwrap_or_default();
    milliseconds.div_ceil(1000).max(1)
}

/// A check that runs. It stops counting as one that runs when this is dropped.
#[derive(Debug)]
pub(crate) struct Running {
    limits: Arc<Limits>,
    class: Class,
}

impl Running {
    /// Takes the check out of the window of its caller again: it was refused after all.
    pub(crate) fn take_back(self, caller: &Caller) {
        let mut counts = self.limits.counts();
        if let Some(window) = counts.windows.get_mut(&(self.class, caller.clone())) {
            window.count = window.count.saturating_sub(1);
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(running) = self.limits.counts().running.get_mut(&self.class) {
            *running = running.saturating_sub(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_test_utils::TEST_NOW;

    use super::*;
    use crate::caller::tests::at;

    const EVERY_CLASS: [Class; 5] = [
        Class::Text,
        Class::Check,
        Class::Site,
        Class::Model,
        Class::Keywords,
    ];

    fn used_up(limits: &Arc<Limits>, class: Class, caller: &Caller, now: OffsetDateTime) {
        for call in 0..class.rule().for_a_caller {
            assert!(limits.start(class, caller, now).is_ok(), "call {call}");
        }
    }

    #[test]
    fn the_numbers_of_the_five_classes() {
        let rules = EVERY_CLASS.map(|class| {
            let rule = class.rule();
            (rule.for_a_caller, rule.window.whole_minutes(), rule.at_once)
        });
        assert_eq!(
            rules,
            [
                (120, 10, 32),
                (30, 10, 16),
                (3, 60, 2),
                (10, 60, 4),
                (5, 60, 2)
            ]
        );
    }

    #[test]
    fn a_window_begins_with_the_first_call_and_does_not_move() {
        for class in EVERY_CLASS {
            let limits = Arc::new(Limits::default());
            let (caller, other) = (at("198.51.100.7"), at("203.0.113.9"));
            let rule = class.rule();
            drop(limits.start(class, &caller, TEST_NOW));
            let half: Duration = rule.window / 2;
            let later = TEST_NOW + half;
            for _ in 1..rule.for_a_caller {
                assert!(limits.start(class, &caller, later).is_ok());
            }
            let seconds = u64::try_from(half.whole_seconds()).expect("seconds");
            let refused = limits.start(class, &caller, later).err();
            assert_eq!(refused, Some(Refusal::Window { rule, seconds }));
            assert!(limits.start(class, &other, later).is_ok(), "another caller");
            let last = TEST_NOW + rule.window - Duration::milliseconds(1);
            let refused = limits.start(class, &caller, last).err();
            assert_eq!(refused, Some(Refusal::Window { rule, seconds: 1 }));
            assert!(limits.start(class, &caller, TEST_NOW + rule.window).is_ok());
        }
    }

    #[test]
    fn a_class_runs_only_so_many_at_once_and_a_refused_one_counts_nowhere() {
        let limits = Arc::new(Limits::default());
        let caller = |number: u32| at(&format!("198.51.100.{number}"));
        let start = |number| limits.start(Class::Site, &caller(number), TEST_NOW);
        let running = [start(1).expect("a place"), start(2).expect("a place")];
        assert_eq!(start(3).err(), Some(Refusal::Busy));
        assert!(
            limits.start(Class::Check, &caller(3), TEST_NOW).is_ok(),
            "another class"
        );
        drop(running);
        used_up(&limits, Class::Site, &caller(3), TEST_NOW);
        assert!(start(3).is_err());
    }

    #[test]
    fn many_ended_windows_are_thrown_away() {
        let limits = Arc::new(Limits::default());
        for number in 0..=MANY_WINDOWS {
            let caller = at(&format!("10.{}.{}.1", number / 256, number % 256));
            drop(limits.start(Class::Text, &caller, TEST_NOW));
        }
        assert_eq!(limits.counts().windows.len(), MANY_WINDOWS + 1);
        let later = TEST_NOW + Duration::HOUR;
        drop(limits.start(Class::Text, &at("203.0.113.9"), later));
        assert_eq!(limits.counts().windows.len(), 1);
    }

    #[test]
    fn a_refusal_says_what_the_old_one_said() {
        let refusal = |class: Class| {
            let rule = class.rule();
            ApiError::from(Refusal::Window { rule, seconds: 42 })
        };
        let text = refusal(Class::Text);
        assert_eq!(
            text.problem.message,
            "You have run 120 of these checks in 10 minutes."
        );
        assert_eq!((text.problem.status, text.retry_after), (429, Some(42)));
        assert_eq!(text.problem.more["statusCode"], 429);
        let site = refusal(Class::Site).problem.message;
        assert_eq!(site, "You have run 3 of these checks in an hour.");
        let busy = ApiError::from(Refusal::Busy);
        assert_eq!((busy.problem.status, busy.retry_after), (503, Some(30)));
        assert_eq!(busy.problem.message, BUSY);
    }
}
