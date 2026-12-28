// SPDX-License-Identifier: Apache-2.0
//! The daily caps of model calls outside tracking. A day runs from midnight to midnight in UTC.

use time::{Date, Duration, OffsetDateTime, Time, UtcOffset};

/// The day a call made now counts on.
pub(crate) fn day_of(now: OffsetDateTime) -> Date {
    now.to_offset(UtcOffset::UTC).date()
}

/// When the calls of the day of `now` stop counting.
pub(crate) fn next_day(now: OffsetDateTime) -> OffsetDateTime {
    let tomorrow = day_of(now) + Duration::days(1);
    tomorrow.with_time(Time::MIDNIGHT).assume_utc()
}

/// Whether one more call fits under the cap, or when the cap opens again.
pub(crate) fn one_more(
    used: u64,
    cap: Option<u32>,
    now: OffsetDateTime,
) -> Result<(), OffsetDateTime> {
    match cap {
        Some(cap) if used >= u64::from(cap) => Err(next_day(now)),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    #[test]
    fn the_call_over_the_cap_waits_for_midnight_utc() {
        let now = datetime!(2026-03-02 23:30 -05:00);
        assert_eq!(day_of(now), time::macros::date!(2026 - 03 - 03));
        let opens = datetime!(2026-03-04 00:00 UTC);
        assert_eq!(one_more(4, Some(5), now), Ok(()));
        assert_eq!(one_more(5, Some(5), now), Err(opens));
        assert_eq!(
            one_more(0, Some(0), now),
            Err(opens),
            "zero turns the calls off"
        );
        assert_eq!(
            one_more(900, None, now),
            Ok(()),
            "tracking has no daily cap"
        );
    }
}
