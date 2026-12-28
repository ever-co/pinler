// SPDX-License-Identifier: Apache-2.0

use serde_json::Value;
use time::format_description::well_known::{Rfc2822, Rfc3339};
use time::{Duration, OffsetDateTime, UtcOffset};

use crate::value::number_of;

/// Counts above this are milliseconds: as seconds they would lie after the year 5000.
const LARGEST_SECONDS: f64 = 1e11;

/// The moment a value stands for, written `2026-12-20T09:00:00Z`. It may be an ISO 8601 text, the date of a mail, or the
/// seconds or milliseconds since 1970.
pub(crate) fn moment_in(value: &Value) -> Option<String> {
    let moment = match value {
        Value::Number(_) => from_count(number_of(value)?)?,
        Value::String(text) => from_text(text.trim())?,
        _ => return None,
    };
    let moment = moment
        .to_offset(UtcOffset::UTC)
        .replace_nanosecond(0)
        .ok()?;
    moment.format(&Rfc3339).ok()
}

/// The same moment as whole seconds since 1970.
pub(crate) fn seconds_in(value: &Value) -> Option<i64> {
    let moment = match value {
        Value::Number(_) => from_count(number_of(value)?)?,
        Value::String(text) => from_text(text.trim())?,
        _ => return None,
    };
    Some(moment.unix_timestamp())
}

fn from_count(count: f64) -> Option<OffsetDateTime> {
    let seconds = if count.abs() > LARGEST_SECONDS {
        count / 1000.0
    } else {
        count
    };
    let since = Duration::checked_seconds_f64(seconds)?;
    OffsetDateTime::UNIX_EPOCH.checked_add(since)
}

fn from_text(text: &str) -> Option<OffsetDateTime> {
    if is_count(text) {
        return from_count(text.parse().ok()?);
    }
    from_iso(text).or_else(|| from_mail(text))
}

/// Nine to fourteen digits are a count. Fewer are a year or a day written together.
fn is_count(text: &str) -> bool {
    let digits = text.strip_prefix('-').unwrap_or(text);
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, "0"));
    let are_digits = |part: &str| !part.is_empty() && part.bytes().all(|one| one.is_ascii_digit());
    (9..=14).contains(&whole.len()) && are_digits(whole) && are_digits(fraction)
}

/// `2026-12-20`, or the same with a time and a zone, which is UTC when it is missing.
fn from_iso(text: &str) -> Option<OffsetDateTime> {
    let day = text.get(..10)?;
    let rest = text.get(10..)?;
    if rest.is_empty() {
        return OffsetDateTime::parse(&format!("{day}T00:00:00Z"), &Rfc3339).ok();
    }
    let rest = rest.strip_prefix(['T', 't', ' '])?;
    let zone_start = rest.find(['Z', 'z', 'U', 'u', '+', '-']);
    let (clock, zone) = rest.split_at(zone_start.unwrap_or(rest.len()));
    let clock = clock.trim_end().replace(',', ".");
    let clock = if clock.len() == 5 {
        format!("{clock}:00")
    } else {
        clock
    };
    let zone = zone_of(zone)?;
    OffsetDateTime::parse(&format!("{day}T{clock}{zone}"), &Rfc3339).ok()
}

fn zone_of(text: &str) -> Option<String> {
    if text.is_empty() || text.eq_ignore_ascii_case("z") || text.eq_ignore_ascii_case("utc") {
        return Some("Z".to_owned());
    }
    let sign = text.get(..1)?;
    let digits = text.get(1..)?.replace(':', "");
    let is_zone = digits.len() == 4 && digits.bytes().all(|one| one.is_ascii_digit());
    is_zone.then(|| format!("{sign}{}:{}", &digits[..2], &digits[2..]))
}

/// `Sun, 20 Dec 2026 09:00:00 GMT`.
fn from_mail(text: &str) -> Option<OffsetDateTime> {
    let text = text
        .strip_suffix("UTC")
        .map_or_else(|| text.to_owned(), |rest| format!("{rest}GMT"));
    OffsetDateTime::parse(&text, &Rfc2822).ok()
}
