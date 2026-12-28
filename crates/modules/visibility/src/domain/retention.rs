// SPDX-License-Identifier: Apache-2.0
//! When the answers of a project leave. Nothing leaves while no months are chosen. With months, they leave by whole
//! months: those of a month on the first day by which each of them was kept that long. The owner is told two weeks before,
//! so an answer never leaves without notice, also after a shorter time was chosen.

use time::{Date, Duration};

use crate::domain::month::Month;

/// How long before the answers leave their owner is told: two whole weeks, whatever the hour of the day it is told on.
pub(crate) const NOTICE: Duration = Duration::days(15);

/// Answers told to leave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Leaving {
    /// The last day whose answers leave.
    pub(crate) through: Date,
    /// The day they leave.
    pub(crate) on: Date,
}

/// What to do for a project today.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    /// Nothing leaves today, and nobody is to be told.
    Rest,
    Tell(Leaving),
    /// Remove the answers up to this day.
    Remove(Date),
}

/// The last day whose answers were kept for so many months on this day.
pub(crate) fn past(on: Date, months: u32) -> Option<Date> {
    let mut month = Month::on(on);
    for _ in 0..months {
        month = month.before()?;
    }
    month.first().previous_day()
}

/// The answers that leave first when an owner is told today that they are kept for so many months.
pub(crate) fn told_today(today: Date, months: u32) -> Option<Leaving> {
    let on = today.saturating_add(NOTICE);
    let through = past(on, months)?;
    Some(Leaving { through, on })
}

/// The next step of a project: the day of its oldest answer, the months it keeps answers, none when it keeps everything,
/// and the answers told to leave.
pub(crate) fn step(today: Date, oldest: Date, months: Option<u32>, told: Option<Leaving>) -> Step {
    if let Some(leaving) = told.and_then(|told| still_leaving(told, today, months))
        && oldest <= leaving.through
    {
        return if today >= leaving.on {
            Step::Remove(leaving.through)
        } else {
            Step::Rest
        };
    }
    match months.and_then(|months| told_today(today, months)) {
        Some(leaving) if oldest <= leaving.through => Step::Tell(leaving),
        _ => Step::Rest,
    }
}

/// What still leaves of the answers told to, under the months chosen now. A longer time keeps what it covers.
pub(crate) fn still_leaving(told: Leaving, today: Date, months: Option<u32>) -> Option<Leaving> {
    let through = past(told.on.max(today), months?)?.min(told.through);
    Some(Leaving {
        through,
        on: told.on,
    })
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    #[test]
    fn the_answers_of_a_month_leave_when_all_of_them_were_kept_long_enough() {
        assert_eq!(past(date!(2027 - 01 - 01), 13), Some(date!(2025 - 11 - 30)));
        assert_eq!(past(date!(2026 - 12 - 31), 13), Some(date!(2025 - 10 - 31)));
        assert_eq!(past(date!(2026 - 03 - 31), 1), Some(date!(2026 - 01 - 31)));
        assert_eq!(past(date!(2028 - 03 - 15), 0), Some(date!(2028 - 02 - 29)));
    }

    #[test]
    fn without_months_nothing_leaves_and_what_was_told_to_stays() {
        let (today, oldest) = (date!(2027 - 01 - 01), date!(1999 - 11 - 09));
        assert_eq!(step(today, oldest, None, None), Step::Rest);
        let told = Leaving {
            through: date!(2025 - 11 - 30),
            on: today,
        };
        assert_eq!(step(today, oldest, None, Some(told)), Step::Rest);
        assert_eq!(still_leaving(told, today, None), None);
    }

    #[test]
    fn the_owner_is_told_two_whole_weeks_before_and_then_they_leave() {
        let oldest = date!(2025 - 11 - 09);
        let kept = Some(13);
        assert_eq!(step(date!(2026 - 12 - 16), oldest, kept, None), Step::Rest);
        let leaving = Leaving {
            through: date!(2025 - 11 - 30),
            on: date!(2027 - 01 - 01),
        };
        assert_eq!(
            step(date!(2026 - 12 - 17), oldest, kept, None),
            Step::Tell(leaving)
        );
        let told = Some(leaving);
        assert_eq!(step(date!(2026 - 12 - 31), oldest, kept, told), Step::Rest);
        for day in [date!(2027 - 01 - 01), date!(2027 - 01 - 20)] {
            let left = Step::Remove(date!(2025 - 11 - 30));
            assert_eq!(step(day, oldest, kept, told), left);
        }
        let next = date!(2025 - 12 - 03);
        assert_eq!(step(date!(2027 - 01 - 02), next, kept, told), Step::Rest);
    }

    #[test]
    fn a_shorter_time_still_gives_two_weeks_and_a_longer_one_keeps_what_it_covers() {
        let oldest = date!(2025 - 11 - 09);
        let today = date!(2026 - 06 - 10);
        let leaving = Leaving {
            through: date!(2026 - 02 - 28),
            on: date!(2026 - 06 - 25),
        };
        assert_eq!(step(today, oldest, Some(3), None), Step::Tell(leaving));
        let told = Some(leaving);
        let leaves = leaving.on;
        assert_eq!(
            step(leaves, oldest, Some(6), told),
            Step::Remove(date!(2025 - 11 - 30))
        );
        assert_eq!(step(leaves, oldest, Some(24), told), Step::Rest);
    }
}
