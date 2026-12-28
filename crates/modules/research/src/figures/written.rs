// SPDX-License-Identifier: Apache-2.0
//! How the figures read what a supplier wrote: texts that hold more than spaces, whole numbers, and the moment a
//! capture was made.

use std::borrow::Cow;

use serde_json::Value;
use time::{Date, Duration, Month, OffsetDateTime};

/// The supplier whose dates stand with a space instead of the `T`, and with one before the zone.
pub(super) const DATAFORSEO: &str = "dataforseo";
/// The largest whole number a web page can count to without a gap.
const LARGEST_WHOLE: f64 = 9_007_199_254_740_991.0;
/// A zone lies less than this many minutes from UTC.
const WIDEST_ZONE: i64 = 16 * 60;

/// A text without the spaces around it. Only spaces go: a text of one tab says something.
pub(super) fn trimmed(text: &str) -> &str {
    text.trim_matches(' ')
}

/// A text with more than spaces in it, as it was written.
pub(super) fn filled(value: Option<&Value>) -> Option<&str> {
    let text = value?.as_str()?;
    (!trimmed(text).is_empty()).then_some(text)
}

/// A value as a text: a text itself, another value as JSON, and nothing for null.
pub(crate) fn text_of(value: Option<&Value>) -> Option<Cow<'_, str>> {
    match value? {
        Value::Null => None,
        Value::String(text) => Some(Cow::Borrowed(text)),
        other => Some(Cow::Owned(other.to_string())),
    }
}

/// Whether a value is the text named.
pub(crate) fn is_text(value: Option<&Value>, text: &str) -> bool {
    value.and_then(Value::as_str) == Some(text)
}

/// Whether two values are the same, `1` and `1.0` among them. A missing value differs from null.
pub(super) fn is_same(one: Option<&Value>, other: Option<&Value>) -> bool {
    match (one, other) {
        (Some(Value::Number(one)), Some(Value::Number(other))) => one.as_f64() == other.as_f64(),
        (one, other) => one == other,
    }
}

/// A whole number from zero on.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the number was found whole and inside the range"
)]
pub(super) fn whole(value: Option<&Value>) -> Option<i64> {
    let number = value?.as_f64()?;
    let is_whole = number.fract() == 0.0 && (0.0..=LARGEST_WHOLE).contains(&number);
    is_whole.then_some(number as i64)
}

/// The moment a capture was made, when the supplier wrote one with its zone: `2026-06-10T08:00:00Z`. `dataforseo` also
/// writes `2026-06-10 08:00:00 +00:00`. Fractions count to a millionth of a second, and `24:00:00` and a leap second
/// are the start of what follows, as the old database read them.
pub(super) fn captured(provider: &str, written: &str) -> Option<OffsetDateTime> {
    let (day, rest) = written.split_at_checked(10)?;
    let rest = match rest.strip_prefix('T') {
        Some(rest) => rest,
        None if provider == DATAFORSEO => rest.strip_prefix(' ').filter(|rest| is_padded(rest))?,
        None => return None,
    };
    let (clock, minutes_ahead) = zoned(rest)?;
    let midnight = date_of(day)?.midnight().assume_utc();
    midnight
        .checked_add(since_midnight(clock.trim_end_matches(' '))?)?
        .checked_sub(Duration::minutes(minutes_ahead))
}

/// Whether a clock is written with two digits everywhere, seconds and one space before its zone.
fn is_padded(rest: &str) -> bool {
    let Some((clock, zone)) = rest.split_once(' ') else {
        return false;
    };
    let (whole, fraction) = clock.split_once('.').unwrap_or((clock, "0"));
    whole.len() == 8 && !fraction.is_empty() && zone.starts_with(['+', '-'])
}

fn date_of(day: &str) -> Option<Date> {
    let mut parts = day.split('-');
    let year = digits(parts.next()?, 4..=4)?;
    let month = u8::try_from(digits(parts.next()?, 2..=2)?).ok()?;
    let day = u8::try_from(digits(parts.next()?, 2..=2)?).ok()?;
    let is_whole = parts.next().is_none() && year > 0;
    let month = Month::try_from(month).ok()?;
    let date = Date::from_calendar_date(i32::try_from(year).ok()?, month, day).ok();
    date.filter(|_| is_whole)
}

fn digits(text: &str, length: std::ops::RangeInclusive<usize>) -> Option<i64> {
    let is_number = length.contains(&text.len()) && text.bytes().all(|one| one.is_ascii_digit());
    is_number.then(|| text.parse().ok()).flatten()
}

/// A clock apart from its zone, which is `Z` or hours and minutes ahead of UTC.
fn zoned(rest: &str) -> Option<(&str, i64)> {
    if let Some(clock) = rest.strip_suffix('Z') {
        return Some((clock, 0));
    }
    let (clock, zone) = rest.split_at_checked(rest.len().checked_sub(6)?)?;
    let (sign, zone) = zone.split_at_checked(1)?;
    let (hours, minutes) = zone.split_once(':')?;
    let (hours, minutes) = (digits(hours, 2..=2)?, digits(minutes, 2..=2)?);
    let ahead = hours * 60 + minutes;
    let is_zone = minutes < 60 && ahead < WIDEST_ZONE;
    let ahead = match sign {
        "+" => ahead,
        "-" => -ahead,
        _ => return None,
    };
    is_zone.then_some((clock, ahead))
}

/// How long after midnight a clock stands: hours and minutes, seconds, and a fraction of them. The day ends at
/// `24:00:00`, and second 60 is the first of the next minute.
fn since_midnight(clock: &str) -> Option<Duration> {
    let mut parts = clock.split(':');
    let hours = digits(parts.next()?, 1..=2)?;
    let minutes = digits(parts.next()?, 1..=2)?;
    let (seconds, fraction) = match parts.next() {
        Some(written) => written.split_once('.').unwrap_or((written, "")),
        None => ("0", ""),
    };
    let seconds = digits(seconds, 1..=2)?;
    let since = Duration::seconds((hours * 60 + minutes) * 60 + seconds) + millionths(fraction)?;
    let is_clock = parts.next().is_none() && hours <= 24 && minutes < 60 && seconds <= 60;
    let is_in_day = hours < 24 || since == Duration::DAY;
    (is_clock && is_in_day).then_some(since)
}

/// A fraction of a second, to its millionth.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a fraction of a second is less than a million millionths"
)]
fn millionths(fraction: &str) -> Option<Duration> {
    if !fraction.bytes().all(|one| one.is_ascii_digit()) {
        return None;
    }
    let part: f64 = format!("0.{fraction}0").parse().ok()?;
    let count = (part * 1_000_000.0).round_ties_even() as i64;
    Some(Duration::microseconds(count))
}
