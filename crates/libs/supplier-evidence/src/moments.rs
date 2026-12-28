// SPDX-License-Identifier: Apache-2.0
//! The time a supplier writes on its receipt.

use serde_json::{Map, Value};
use time::Date;
use time::format_description::BorrowedFormatItem;
use time::macros::format_description;

use crate::values::text;

const DAY: &[BorrowedFormatItem<'static>] = format_description!("[year]-[month]-[day]");
/// How long `2026-12-08 09:00:00` is.
const WITH_A_SPACE: usize = 19;

/// When the search was made, by the member `created_at` of its receipt. Two forms are known: a time of ISO 8601 with its
/// offset, and `2026-12-08 09:00:00 UTC`. Any other text is no time, and the finding goes without one.
#[must_use]
pub fn receipt_time(receipt: &Map<String, Value>) -> Option<String> {
    let written = text(receipt.get("created_at"));
    let moment = with_offset(written).unwrap_or_else(|| written.to_owned());
    is_moment(&moment).then_some(moment)
}

fn with_offset(written: &str) -> Option<String> {
    let plain = written.strip_suffix(" UTC")?;
    let (day, clock) = plain.split_once(' ')?;
    (plain.len() == WITH_A_SPACE).then(|| format!("{day}T{clock}Z"))
}

/// Whether a text is a time of ISO 8601 with its offset, such as `2026-12-08T09:00:00Z`. The seconds and their fraction
/// may be missing.
#[must_use]
pub fn is_moment(text: &str) -> bool {
    let Some((day, rest)) = text.split_once('T') else {
        return false;
    };
    let start = rest.find(['Z', '+', '-']).unwrap_or(rest.len());
    let (clock, offset) = rest.split_at(start);
    is_day(day) && is_clock(clock) && is_offset(offset)
}

fn is_day(text: &str) -> bool {
    let plain = text.starts_with(|first: char| first.is_ascii_digit());
    plain && Date::parse(text, DAY).is_ok()
}

/// `09:00`, `09:00:00` or `09:00:00.125`.
fn is_clock(text: &str) -> bool {
    let (clock, fraction) = text.split_once('.').unwrap_or((text, "0"));
    let mut parts = clock.split(':');
    let hour = parts.next().is_some_and(|hour| is_below(hour, 24));
    let minute = parts.next().is_some_and(|minute| is_below(minute, 60));
    let second = parts.next();
    let is_exact = second.map_or(!text.contains('.'), |second| is_below(second, 60));
    let digits = !fraction.is_empty() && fraction.bytes().all(|byte| byte.is_ascii_digit());
    hour && minute && is_exact && digits && parts.next().is_none()
}

/// `Z`, `+02:00` or `-05:30`.
fn is_offset(text: &str) -> bool {
    let Some(clock) = text.strip_prefix(['+', '-']) else {
        return text == "Z";
    };
    let parts = clock.split_once(':');
    parts.is_some_and(|(hour, minute)| is_below(hour, 24) && is_below(minute, 60))
}

/// Two digits below a limit.
fn is_below(text: &str, limit: u8) -> bool {
    let digits = text.len() == 2 && text.bytes().all(|byte| byte.is_ascii_digit());
    digits && text.parse::<u8>().is_ok_and(|number| number < limit)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn time(written: &str) -> Option<String> {
        let receipt = json!({ "created_at": written });
        receipt_time(receipt.as_object().expect("an object"))
    }

    #[test]
    fn both_forms_of_a_receipt_are_read() {
        assert_eq!(
            time("2026-12-08 09:00:00 UTC").as_deref(),
            Some("2026-12-08T09:00:00Z")
        );
        for kept in [
            "2026-07-15T10:17:00Z",
            "2026-07-15T10:17Z",
            "2026-07-15T10:17:00.125Z",
            "2026-07-15T10:17:00+02:00",
            "2028-02-29T00:00:00-05:30",
        ] {
            assert_eq!(time(kept).as_deref(), Some(kept));
        }
    }

    #[test]
    fn anything_else_is_no_time() {
        for refused in [
            "",
            "unspecified",
            "2026-12-08",
            "2026-12-08 09:00 UTC",
            "2026-12-08 9:00:00 UTC",
            "2026-12-08 09:00:00",
            "2026-12-08T09:00:00",
            "2026-12-08t09:00:00z",
            "2026-02-30T09:00:00Z",
            "2026-12-08T24:00:00Z",
            "2026-12-08T09:60:00Z",
            "2026-12-08T09:00:60Z",
            "2026-12-08T09:00:00.Z",
            "2026-12-08T09:00.5Z",
            "2026-12-08T09:00:00+0200",
            "2026-12-08T09:00:00Z later",
            "+2026-12-08T09:00:00Z",
        ] {
            assert_eq!(time(refused), None, "{refused}");
        }
        assert_eq!(receipt_time(&Map::new()), None);
    }
}
