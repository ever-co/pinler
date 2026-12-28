// SPDX-License-Identifier: Apache-2.0
//! The clock of a server under test.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use ever_pinler_core::clock::{Clock, SystemClock};
use time::{Duration, OffsetDateTime};

/// The years a test can go to. Code that adds a few years to the time still gets one that can be written down.
const YEARS: std::ops::RangeInclusive<i32> = 1971..=8999;

/// The time is outside the years a server can be set to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("Choose a time from the year {} to the year {}.", YEARS.start(), YEARS.end())]
pub struct OutOfRange;

/// What a clock shows at the moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shown {
    /// The time.
    pub now: OffsetDateTime,
    /// Whether it goes on by itself.
    pub runs: bool,
}

#[derive(Debug, Clone, Copy)]
enum Hand {
    /// Goes with the clock beneath, so much ahead of it.
    Running { ahead: Duration },
    /// Stands until it is moved.
    Standing { at: OffsetDateTime },
}

/// A clock that shows the time of the system until a test sets it.
pub struct ControlledClock {
    beneath: Arc<dyn Clock>,
    hand: Mutex<Hand>,
}

impl Default for ControlledClock {
    fn default() -> Self {
        Self::over(Arc::new(SystemClock))
    }
}

impl std::fmt::Debug for ControlledClock {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.shown().fmt(formatter)
    }
}

impl Clock for ControlledClock {
    fn now(&self) -> OffsetDateTime {
        self.shown().now
    }
}

impl ControlledClock {
    /// A clock that goes with this one until it is set.
    #[must_use]
    pub fn over(beneath: Arc<dyn Clock>) -> Self {
        let ahead = Duration::ZERO;
        Self {
            beneath,
            hand: Mutex::new(Hand::Running { ahead }),
        }
    }

    /// What it shows.
    #[must_use]
    pub fn shown(&self) -> Shown {
        self.read(*self.hand())
    }

    /// Shows this time, or the one of the clock beneath. It stands there, unless it `runs`.
    pub fn set(&self, to: Option<OffsetDateTime>, runs: bool) -> Result<Shown, OutOfRange> {
        let beneath = self.beneath.now();
        let to = to.unwrap_or(beneath);
        let hand = if runs {
            let ahead = to - beneath;
            Hand::Running { ahead }
        } else {
            Hand::Standing { at: to }
        };
        self.put(&mut self.hand(), hand)
    }

    /// Goes forward. A clock that stands stays standing at the later time.
    pub fn advance(&self, by: Duration) -> Result<Shown, OutOfRange> {
        let mut hand = self.hand();
        let moved = match *hand {
            Hand::Running { ahead } => Hand::Running {
                ahead: ahead.checked_add(by).ok_or(OutOfRange)?,
            },
            Hand::Standing { at } => Hand::Standing {
                at: at.checked_add(by).ok_or(OutOfRange)?,
            },
        };
        self.put(&mut hand, moved)
    }

    fn put(&self, hand: &mut Hand, new: Hand) -> Result<Shown, OutOfRange> {
        let shown = self.read(new);
        if !YEARS.contains(&shown.now.year()) {
            return Err(OutOfRange);
        }
        *hand = new;
        Ok(shown)
    }

    fn read(&self, hand: Hand) -> Shown {
        match hand {
            Hand::Running { ahead } => Shown {
                now: self.beneath.now().saturating_add(ahead),
                runs: true,
            },
            Hand::Standing { at } => Shown {
                now: at,
                runs: false,
            },
        }
    }

    fn hand(&self) -> MutexGuard<'_, Hand> {
        self.hand.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::clock::FixedClock;
    use time::macros::datetime;

    use super::*;

    const START: OffsetDateTime = datetime!(2027-01-04 09:00 UTC);
    const LATER: OffsetDateTime = datetime!(2027-03-01 00:00 UTC);

    fn over_a_fixed_one() -> (Arc<FixedClock>, ControlledClock) {
        let beneath = Arc::new(FixedClock::at(START));
        (beneath.clone(), ControlledClock::over(beneath))
    }

    #[test]
    fn it_goes_with_the_system_until_it_is_set() {
        let (beneath, clock) = over_a_fixed_one();
        beneath.advance(Duration::minutes(1));
        assert_eq!(clock.now(), START + Duration::minutes(1));
        let shown = clock.advance(Duration::hours(2)).expect("a time");
        assert!(shown.runs);
        beneath.advance(Duration::minutes(1));
        assert_eq!(clock.now(), START + Duration::minutes(122));
    }

    #[test]
    fn a_set_clock_stands_until_it_is_moved() {
        let (beneath, clock) = over_a_fixed_one();
        let shown = clock.set(Some(LATER), false).expect("a time");
        assert_eq!((shown.now, shown.runs), (LATER, false));
        beneath.advance(Duration::days(3));
        assert_eq!(clock.now(), LATER);
        clock.advance(Duration::SECOND).expect("a time");
        assert_eq!(clock.now(), LATER + Duration::SECOND);
    }

    #[test]
    fn a_set_clock_can_run_on_and_go_back_to_the_system() {
        let (beneath, clock) = over_a_fixed_one();
        clock.set(Some(LATER), true).expect("a time");
        beneath.advance(Duration::minutes(5));
        assert_eq!(clock.now(), LATER + Duration::minutes(5));
        let shown = clock.set(None, true).expect("a time");
        assert_eq!(shown.now, START + Duration::minutes(5));
    }

    #[test]
    fn a_time_nobody_can_count_from_is_refused_and_changes_nothing() {
        let (_, clock) = over_a_fixed_one();
        let far = datetime!(9999-12-31 23:59 UTC);
        assert_eq!(clock.set(Some(far), false), Err(OutOfRange));
        for by in [Duration::MAX, Duration::days(365 * 7_500)] {
            assert_eq!(clock.advance(by), Err(OutOfRange), "{by}");
            clock.set(None, false).expect("a time");
        }
        assert_eq!(clock.now(), START);
    }
}
