// SPDX-License-Identifier: Apache-2.0
//! The checks several kinds share: addresses, dates and counts.

use std::sync::LazyLock;

use ever_pinler_text_rules::loose;
use regex::{Captures, Regex};
use serde::Serialize;
use time::{Date, Month};
use url::Url;

use crate::JsonLd;

/// How bad a problem is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// Search engines refuse it.
    Error,
    /// Search engines take it, and show less of it.
    Warning,
}

/// One problem of a field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Issue {
    /// The field, such as `authors[0].name`.
    pub field: String,
    /// How bad it is.
    pub severity: Severity,
    /// What to do about it.
    pub message: String,
}

/// The problems found so far.
#[derive(Default)]
pub(crate) struct Issues {
    pub(crate) found: Vec<Issue>,
}

impl Issues {
    pub(crate) fn fail(&mut self, field: impl Into<String>, message: impl Into<String>) {
        self.add(field.into(), Severity::Error, message.into());
    }

    pub(crate) fn warn(&mut self, field: impl Into<String>, message: impl Into<String>) {
        self.add(field.into(), Severity::Warning, message.into());
    }

    fn add(&mut self, field: String, severity: Severity, message: String) {
        self.found.push(Issue {
            field,
            severity,
            message,
        });
    }

    /// An address must be one a browser opens as it is.
    pub(crate) fn check_address(&mut self, field: impl Into<String>, label: &str, address: &str) {
        let is_web = |url: Url| matches!(url.scheme(), "http" | "https");
        if address.is_empty() || Url::parse(address).is_ok_and(is_web) {
            return;
        }
        let message = format!("{label} must be a full URL, like https://example.com/page.");
        self.fail(field, message);
    }

    /// The date a text stands for, when it stands for one.
    pub(crate) fn check_date(&mut self, field: &str, label: &str, text: &str) -> Option<Moment> {
        if text.is_empty() {
            return None;
        }
        let Some(moment) = Moment::of(text) else {
            let message = format!(
                "{label} is not a valid ISO 8601 date. Use a format like 2026-03-14 or 2026-03-14T09:30:00+01:00."
            );
            self.fail(field, message);
            return None;
        };
        if moment.has_time && !moment.has_zone {
            let message = format!(
                "{label} has no time zone. Add one, like Z or +01:00, so the time is read correctly."
            );
            self.warn(field, message);
        }
        Some(moment)
    }

    /// The count a text stands for. No text is no count.
    pub(crate) fn check_count(&mut self, field: &str, label: &str, text: &str) -> Option<JsonLd> {
        if text.is_empty() {
            return None;
        }
        let is_count = |count: &f64| count.is_finite() && count.fract() == 0.0 && *count >= 0.0;
        let count = loose::number(text).filter(is_count);
        if count.is_none() {
            self.fail(field, format!("{label} must be a whole number, like 12."));
        }
        count.map(JsonLd::Count)
    }
}

#[expect(clippy::expect_used, reason = "a pattern written in the code")]
static ISO_DATE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^(?<day>[0-9]{4}-[0-9]{2}-[0-9]{2})(?:T(?<hour>[0-9]{2}):(?<minute>[0-9]{2})(?::(?<second>[0-9]{2})(?:\.[0-9]+)?)?(?<zone>Z|[+-][0-9]{2}(?::?[0-9]{2})?)?)?$",
    )
    .expect("a pattern")
});

/// A date, with a time or without one.
pub(crate) struct Moment {
    has_time: bool,
    has_zone: bool,
    /// The day as it was written, such as `2026-03-14`. Such texts sort as their days do.
    day: String,
    seconds: i64,
}

impl Moment {
    fn of(text: &str) -> Option<Self> {
        let parts = ISO_DATE.captures(text)?;
        let zone = parts.name("zone").map(|zone| zone.as_str());
        let offset = offset_minutes(zone.unwrap_or("Z"))?;
        let day = &parts["day"];
        let clock = date(day)?.with_hms(
            part(&parts, "hour")?,
            part(&parts, "minute")?,
            part(&parts, "second")?,
        );
        Some(Self {
            has_time: parts.name("hour").is_some(),
            has_zone: zone.is_some(),
            day: day.to_owned(),
            seconds: clock.ok()?.assume_utc().unix_timestamp() - offset * 60,
        })
    }

    /// When one of the two is only a day, the days are compared.
    pub(crate) fn is_before(&self, other: &Self) -> bool {
        if self.has_time && other.has_time {
            return self.seconds < other.seconds;
        }
        self.day < other.day
    }
}

fn part(parts: &Captures<'_>, name: &str) -> Option<u8> {
    parts
        .name(name)
        .map_or(Some(0), |part| part.as_str().parse().ok())
}

fn date(day: &str) -> Option<Date> {
    let mut parts = day.split('-');
    let year: i32 = parts.next()?.parse().ok()?;
    let month: u8 = parts.next()?.parse().ok()?;
    // The old tool took a year below 100 for one of the last century, so the year 0 had no 29 February.
    let year = if year < 100 { year + 1900 } else { year };
    let month = Month::try_from(month).ok()?;
    Date::from_calendar_date(year, month, parts.next()?.parse().ok()?).ok()
}

/// How many minutes a zone is east of UTC. None: there is no such zone.
fn offset_minutes(zone: &str) -> Option<i64> {
    if zone == "Z" {
        return Some(0);
    }
    let digits = zone[1..].replace(':', "");
    let (hours, minutes) = digits.split_at(2);
    let hours: i64 = hours.parse().ok()?;
    let minutes: i64 = if minutes.is_empty() {
        0
    } else {
        minutes.parse().ok()?
    };
    if hours > 14 || minutes > 59 {
        return None;
    }
    let offset = hours * 60 + minutes;
    Some(if zone.starts_with('-') {
        -offset
    } else {
        offset
    })
}
