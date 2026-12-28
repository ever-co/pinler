// SPDX-License-Identifier: Apache-2.0
//! Whether a rank check moved: the one position of a run against the one of the run before it in its series. Pure: no
//! clock and no database, the runs come as `research` keeps them.

use ever_pinler_research_api::{Observed, RankEvidence};
use ever_pinler_text_rules::characters::trim;
use regex::Regex;
use serde_json::Value;
use time::{Date, Duration, Month, OffsetDateTime};

/// The highest position kept, the largest whole number of four bytes.
const HIGHEST: u64 = 2_147_483_647;
/// A time with a zone, with or without a fraction of a second.
const WITH_ZONE: &str = r"^(?<year>\d{4})-(?<month>\d\d)-(?<day>\d\d)T(?<hour>\d\d):(?<minute>\d\d):(?<second>\d\d)(?:\.(?<fraction>\d+))?(?:Z|(?<sign>[+-])(?<offset_hours>\d\d):(?<offset_minutes>\d\d))$";

/// A position that counts: its place, when it was observed and what it was observed for.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Position {
    place: u32,
    at: OffsetDateTime,
    search: Option<Value>,
    market: String,
    country: Value,
    language: String,
    device: String,
}

/// A change of place between two runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Moved {
    /// The place in the run before.
    pub(crate) previous: u32,
    /// The place now.
    pub(crate) current: u32,
    /// When the newer place was observed, to the millisecond.
    pub(crate) at: OffsetDateTime,
}

/// The position of a run: exactly one finding of the kind `rank`, a whole number from 1 to 2,147,483,647, a market, a
/// language and a device that are more than spaces, and a time with a zone.
pub(crate) fn position(evidence: &RankEvidence) -> Option<Position> {
    if evidence.ranks != 1 {
        return None;
    }
    let finding = evidence.single.as_ref()?;
    let place = place(finding.value.as_ref()?)?;
    let at = time_of(finding.observed_at.as_ref()?)?;
    Some(Position {
        place,
        at,
        search: finding.search_id.clone(),
        market: text(finding.market.as_ref())?,
        country: finding.country.clone().unwrap_or(Value::Null),
        language: text(finding.language.as_ref())?,
        device: text(finding.device.as_ref())?,
    })
}

/// The change from the run before to this one: none when either has no position, when they were observed for another
/// market, country, language or device, when the place is the same, when the newer one is not later, or when both carry
/// the same search of the supplier.
pub(crate) fn moved(earlier: Option<&Position>, now: Option<&Position>) -> Option<Moved> {
    let (earlier, now) = (earlier?, now?);
    let context = |one: &Position| {
        (
            one.market.clone(),
            one.country.clone(),
            one.language.clone(),
            one.device.clone(),
        )
    };
    if context(earlier) != context(now) || earlier.place == now.place || now.at <= earlier.at {
        return None;
    }
    if same_search(now.search.as_ref(), earlier.search.as_ref()) {
        return None;
    }
    Some(Moved {
        previous: earlier.place,
        current: now.place,
        at: now.at,
    })
}

/// A whole number from 1 to the highest; a fraction that is whole, such as `3.0`, counts as one.
fn place(value: &Observed) -> Option<u32> {
    let Observed::Number(number) = value else {
        return None;
    };
    let whole = match number.as_u64() {
        Some(whole) => whole,
        None => whole_of(number.as_f64()?)?,
    };
    let kept = (1..=HIGHEST).contains(&whole);
    kept.then(|| u32::try_from(whole).ok()).flatten()
}

/// The whole number a fraction is, when it has no part after the point.
fn whole_of(number: f64) -> Option<u64> {
    let is_whole = number.fract() == 0.0 && (1.0..=2_147_483_647.0).contains(&number);
    is_whole
        .then(|| format!("{number:.0}").parse().ok())
        .flatten()
}

/// A text that is more than spaces.
fn text(value: Option<&Value>) -> Option<String> {
    let text = value?.as_str()?;
    let kept = !trim(text).is_empty();
    kept.then(|| text.to_owned())
}

/// A time with a zone, read as the old product read it: to the millisecond, a day past the end of its month running on
/// into the next one, and 24:00 as the start of the next day.
fn time_of(value: &Value) -> Option<OffsetDateTime> {
    let written = value.as_str()?;
    let pattern = Regex::new(WITH_ZONE).ok()?;
    let parts = pattern.captures(written)?;
    let number = |name: &str| -> Option<i64> { parts.name(name)?.as_str().parse().ok() };
    let (year, month, day) = (number("year")?, number("month")?, number("day")?);
    let (hour, minute, second) = (number("hour")?, number("minute")?, number("second")?);
    let fraction = parts.name("fraction").map_or("", |found| found.as_str());
    let millisecond: i64 = format!("{fraction:0<3}").get(..3)?.parse().ok()?;
    let end_of_day = hour == 24 && minute == 0 && second == 0 && millisecond == 0;
    let in_range = (1..=12).contains(&month)
        && (1..=31).contains(&day)
        && (hour < 24 || end_of_day)
        && minute < 60
        && second < 60;
    if !in_range {
        return None;
    }
    let month = Month::try_from(u8::try_from(month).ok()?).ok()?;
    let first = Date::from_calendar_date(i32::try_from(year).ok()?, month, 1).ok()?;
    let clock = Duration::hours(hour)
        + Duration::minutes(minute)
        + Duration::seconds(second)
        + Duration::milliseconds(millisecond);
    let local = first.midnight().assume_utc() + Duration::days(day - 1) + clock;
    Some(local - offset_of(&parts)?)
}

/// The offset of a time: `Z`, or hours from 0 to 23 and minutes from 0 to 59 before or behind.
fn offset_of(parts: &regex::Captures<'_>) -> Option<Duration> {
    let Some(sign) = parts.name("sign") else {
        return Some(Duration::ZERO);
    };
    let number = |name: &str| -> Option<i64> { parts.name(name)?.as_str().parse().ok() };
    let (hours, minutes) = (number("offset_hours")?, number("offset_minutes")?);
    if hours > 23 || minutes > 59 {
        return None;
    }
    let offset = Duration::hours(hours) + Duration::minutes(minutes);
    Some(if sign.as_str() == "-" {
        -offset
    } else {
        offset
    })
}

/// Whether the newer search of the supplier is the earlier one: a newer id that is empty, zero or missing is never the
/// same, and two lists or objects never are.
fn same_search(now: Option<&Value>, earlier: Option<&Value>) -> bool {
    let (Some(now), Some(earlier)) = (now, earlier) else {
        return false;
    };
    match (now, earlier) {
        (Value::String(now), Value::String(earlier)) => !now.is_empty() && now == earlier,
        (Value::Number(now), Value::Number(earlier)) => {
            let now = now.as_f64().unwrap_or_default();
            now != 0.0 && Some(now) == earlier.as_f64()
        }
        (Value::Bool(now), Value::Bool(earlier)) => *now && *earlier,
        _ => false,
    }
}

#[cfg(test)]
mod tests;
