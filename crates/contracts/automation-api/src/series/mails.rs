// SPDX-License-Identifier: Apache-2.0
//! The mails of a series, the waits between them, and what is missing before it can start.

use ever_pinler_core::problem::FieldProblem;
use ever_pinler_inbox_api::GroupId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::format_description::BorrowedFormatItem;
use time::macros::format_description;
use time::{Duration, OffsetDateTime, Time};

use crate::form::Settings;

/// How many mails a series has at most.
pub const MAX_SERIES_MAILS: usize = 12;

/// How many hours lie at least between two mails to one person.
pub const HOURS_BETWEEN_MAILS: u32 = 20;

/// The longest wait, in days.
pub const LONGEST_WAIT_DAYS: u16 = 365;

/// The longest way through all waits together, in days.
pub const LONGEST_SERIES_DAYS: u16 = 730;

/// The longest id of a step, in characters.
pub const STEP_ID_LENGTH: usize = 8;

const HOURS_A_DAY: u32 = 24;
const HOUR_AND_MINUTE: &[BorrowedFormatItem<'_>] = format_description!("[hour]:[minute]");

/// The name of a step in its automation: 1 to [`STEP_ID_LENGTH`] small letters and digits. It stays when the step moves, and
/// is never used for another one.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(try_from = "String", into = "String")]
#[schemars(extend(
    "pattern" = "^[0-9a-z]{1,8}$",
    "x-public" = "the ids of steps say nothing about a person"
))]
pub struct StepId(String);

/// A text that names no step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoStepId;

impl std::fmt::Display for NoStepId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "must be 1 to {STEP_ID_LENGTH} small letters and digits"
        )
    }
}

impl std::error::Error for NoStepId {}

impl StepId {
    /// Reads one.
    pub fn parse(text: impl Into<String>) -> Result<Self, NoStepId> {
        let text = text.into();
        let is_known = |byte: u8| byte.is_ascii_digit() || byte.is_ascii_lowercase();
        let is_one = (1..=STEP_ID_LENGTH).contains(&text.len()) && text.bytes().all(is_known);
        is_one.then_some(Self(text)).ok_or(NoStepId)
    }

    /// The letters and digits.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for StepId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl TryFrom<String> for StepId {
    type Error = NoStepId;

    fn try_from(text: String) -> Result<Self, NoStepId> {
        Self::parse(text)
    }
}

impl From<StepId> for String {
    fn from(id: StepId) -> Self {
        id.0
    }
}

/// A time of a day, written as `09:00`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(try_from = "String", into = "String")]
#[schemars(with = "String", extend("pattern" = "^([01][0-9]|2[0-3]):[0-5][0-9]$"))]
pub struct ClockTime(Time);

/// A text that is no time of a day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoClockTime;

impl std::fmt::Display for NoClockTime {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("must be a time such as 09:00")
    }
}

impl std::error::Error for NoClockTime {}

impl ClockTime {
    /// Reads one.
    pub fn parse(text: &str) -> Result<Self, NoClockTime> {
        let time = Time::parse(text, HOUR_AND_MINUTE);
        time.map(Self).map_err(|_| NoClockTime)
    }

    /// The time.
    #[must_use]
    pub const fn time(self) -> Time {
        self.0
    }
}

impl std::fmt::Display for ClockTime {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{:02}:{:02}", self.0.hour(), self.0.minute())
    }
}

impl TryFrom<String> for ClockTime {
    type Error = NoClockTime;

    fn try_from(text: String) -> Result<Self, NoClockTime> {
        Self::parse(&text)
    }
}

impl From<ClockTime> for String {
    fn from(time: ClockTime) -> Self {
        time.to_string()
    }
}

/// One mail of a series, and the wait before it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SeriesMail {
    /// Its name in this series.
    pub id: StepId,
    /// Its group, a new id that its owner makes for this mail and uses for no other one. `delivery` keeps one mail of a group
    /// for each address, so somebody with two ids gets it once. A rule stops this mail for everybody by it, and whoever hears
    /// of a click finds the mail and the record.
    pub group: GroupId,
    /// How long everybody waits before it. Left out: it goes at once.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait: Option<SeriesWait>,
    /// What the step `emails.send` is told, such as which text goes out.
    pub with: Settings,
    /// Whether it waits for a yes of its own.
    #[serde(default)]
    pub asks_owner: bool,
}

/// How long to wait. It begins when the mail before really left.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum SeriesWait {
    /// So many hours.
    Hours(u16),
    /// So many days, in the [time zone of the series](super::SaveSeries::time_zone). It is the same time of day before and after
    /// a change of the clock, so three days can be 71 or 73 hours. A time that the clock leaves out that day is the one an hour
    /// later, and of a time that comes twice it is the first.
    Days {
        /// How many.
        days: u16,
        /// At which time of that day. Left out: at the time of day at which the wait begins.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<ClockTime>,
    },
    /// Until this moment, the same for everybody. One that is over is no wait.
    Until {
        /// When it ends.
        #[serde(with = "time::serde::rfc3339")]
        #[schemars(with = "String", extend("format" = "date-time"))]
        at: OffsetDateTime,
    },
}

impl SeriesWait {
    /// How many hours it takes, for a wait that has no fixed end.
    fn hours(self) -> Option<u32> {
        match self {
            Self::Hours(hours) => Some(hours.into()),
            Self::Days { days, .. } => Some(u32::from(days) * HOURS_A_DAY),
            Self::Until { .. } => None,
        }
    }
}

/// What has to be done before these mails can go out, each at its place and as a person reads it.
///
/// A day at a given time counts as a whole day here. Whoever runs the series keeps the [`HOURS_BETWEEN_MAILS`] in any case.
#[must_use]
pub fn missing_in(mails: &[SeriesMail]) -> Vec<FieldProblem> {
    let mut missing = Missing::default();
    if mails.is_empty() {
        missing.add("mails".to_owned(), "Add a step.");
    }
    if mails.len() > MAX_SERIES_MAILS {
        let most = format!("A series has at most {MAX_SERIES_MAILS} e-mails.");
        missing.add("mails".to_owned(), most);
    }
    for (place, mail) in mails.iter().enumerate() {
        if mail.with.is_empty() {
            let write = format!("Write the e-mail of step {}.", place + 1);
            missing.add(format!("mails.{place}.with"), write);
        }
    }
    missing.add_waits(mails);
    missing.add_mails_too_close(mails);
    missing.0
}

#[derive(Default)]
struct Missing(Vec<FieldProblem>);

impl Missing {
    fn add(&mut self, path: String, message: impl Into<String>) {
        let message = message.into();
        self.0.push(FieldProblem { path, message });
    }

    fn add_waits(&mut self, mails: &[SeriesMail]) {
        let mut hours_in_all = 0;
        for (place, mail) in mails.iter().enumerate() {
            let Some(hours) = mail.wait.and_then(SeriesWait::hours) else {
                continue;
            };
            hours_in_all += hours;
            if !(1..=u32::from(LONGEST_WAIT_DAYS) * HOURS_A_DAY).contains(&hours) {
                let limits = format!("A wait takes 1 hour to {LONGEST_WAIT_DAYS} days.");
                self.add(format!("mails.{place}.wait"), limits);
            }
        }
        if hours_in_all > u32::from(LONGEST_SERIES_DAYS) * HOURS_A_DAY {
            let most = format!("All waits together take at most {LONGEST_SERIES_DAYS} days.");
            self.add("mails".to_owned(), most);
        }
    }

    fn add_mails_too_close(&mut self, mails: &[SeriesMail]) {
        let least = Duration::hours(HOURS_BETWEEN_MAILS.into());
        // The first moment at which the mail before can leave. Only a wait until a given moment makes it known.
        let mut before: Option<OffsetDateTime> = None;
        for (place, mail) in mails.iter().enumerate() {
            let (gap, leaves) = after(before, mail.wait);
            if place > 0 && gap.is_some_and(|gap| gap < least) {
                let sentence = format!(
                    "Put a wait of at least {HOURS_BETWEEN_MAILS} hours between step {place} and step {}.",
                    place + 1
                );
                self.add(format!("mails.{place}.wait"), sentence);
            }
            before = leaves;
        }
    }
}

/// How long this wait takes after a mail that left at `before`, and when it ends, each as far as anybody can know.
fn after(
    before: Option<OffsetDateTime>,
    wait: Option<SeriesWait>,
) -> (Option<Duration>, Option<OffsetDateTime>) {
    if let Some(SeriesWait::Until { at }) = wait {
        let ends = before.map_or(at, |before| before.max(at));
        return (before.map(|before| at - before), Some(ends));
    }
    let hours = wait.and_then(SeriesWait::hours).unwrap_or_default();
    let gap = Duration::hours(hours.into());
    let ends = before.and_then(|before| before.checked_add(gap));
    (Some(gap), ends)
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use time::macros::datetime;

    use super::*;

    fn mail(wait: Option<SeriesWait>) -> SeriesMail {
        let with = json!({ "text": "three-things" });
        SeriesMail {
            id: StepId::parse("a1").expect("an id"),
            group: GroupId(uuid::Uuid::nil()),
            wait,
            with: with.as_object().cloned().unwrap_or_default(),
            asks_owner: false,
        }
    }

    const fn days(days: u16) -> SeriesWait {
        SeriesWait::Days { days, at: None }
    }

    const fn until(at: OffsetDateTime) -> SeriesWait {
        SeriesWait::Until { at }
    }

    /// The sentences for mails with these waits, each with its place.
    fn missing(waits: &[Option<SeriesWait>]) -> Vec<(String, String)> {
        let mails: Vec<SeriesMail> = waits.iter().copied().map(mail).collect();
        let missing = missing_in(&mails).into_iter();
        missing.map(|one| (one.path, one.message)).collect()
    }

    fn at(path: &str, sentence: &str) -> Vec<(String, String)> {
        vec![(path.to_owned(), sentence.to_owned())]
    }

    #[test]
    fn a_series_needs_a_mail_and_has_a_limit() {
        assert_eq!(missing(&[]), at("mails", "Add a step."));
        assert_eq!(missing(&[None]), []);
        let most = [Some(days(1)); MAX_SERIES_MAILS];
        assert_eq!(missing(&most), []);
        let sentence = "A series has at most 12 e-mails.";
        assert_eq!(
            missing(&[Some(days(1)); MAX_SERIES_MAILS + 1]),
            at("mails", sentence)
        );
    }

    #[test]
    fn a_mail_without_a_text_is_named_by_its_number() {
        let mut mails = [mail(None), mail(Some(days(2)))];
        mails[1].with.clear();
        let missing = missing_in(&mails);
        let expected = FieldProblem {
            path: "mails.1.with".to_owned(),
            message: "Write the e-mail of step 2.".to_owned(),
        };
        assert_eq!(missing, [expected]);
    }

    #[test]
    fn twenty_hours_lie_between_two_mails() {
        let sentence = "Put a wait of at least 20 hours between step 1 and step 2.";
        let too_close = at("mails.1.wait", sentence);
        let hours = |hours| Some(SeriesWait::Hours(hours));
        assert_eq!(missing(&[None, None]), too_close);
        assert_eq!(missing(&[None, hours(19)]), too_close);
        assert_eq!(missing(&[None, hours(20)]), []);
        assert_eq!(missing(&[None, Some(days(1))]), []);
        let monday = datetime!(2026-03-02 09:00 UTC);
        let noon = Some(until(datetime!(2026-03-02 12:00 UTC)));
        let tuesday = Some(until(datetime!(2026-03-03 09:00 UTC)));
        assert_eq!(missing(&[Some(until(monday)), noon]), too_close);
        assert_eq!(
            missing(&[noon, Some(until(monday))]),
            too_close,
            "before the one before"
        );
        assert_eq!(missing(&[Some(until(monday)), tuesday]), []);
        assert_eq!(
            missing(&[None, noon]),
            [],
            "nobody knows when the first goes"
        );
        let third = at(
            "mails.2.wait",
            "Put a wait of at least 20 hours between step 2 and step 3.",
        );
        assert_eq!(
            missing(&[Some(until(monday)), Some(days(1)), tuesday]),
            third
        );
    }

    #[test]
    fn a_wait_and_all_of_them_have_a_limit() {
        let sentence = "A wait takes 1 hour to 365 days.";
        assert_eq!(missing(&[Some(days(366))]), at("mails.0.wait", sentence));
        assert_eq!(missing(&[Some(days(0))]), at("mails.0.wait", sentence));
        assert_eq!(missing(&[Some(days(365)), Some(days(365))]), []);
        let sentence = "All waits together take at most 730 days.";
        assert_eq!(
            missing(&[Some(days(365)), Some(days(365)), Some(days(1))]),
            at("mails", sentence)
        );
        assert_eq!(missing(&[Some(days(u16::MAX)); 2]).len(), 3, "no overflow");
    }

    #[test]
    fn an_id_and_a_time_are_read_as_they_are_written() {
        for good in ["s", "0a9z", "12345678"] {
            assert_eq!(StepId::parse(good).map(String::from), Ok(good.to_owned()));
        }
        for bad in ["", "123456789", "S1", "s-1", "ä"] {
            assert_eq!(StepId::parse(bad), Err(NoStepId), "{bad}");
        }
        for good in ["00:00", "09:05", "23:59"] {
            assert_eq!(
                ClockTime::parse(good).map(String::from),
                Ok(good.to_owned())
            );
        }
        for bad in ["", "9:00", "24:00", "09:60", "09:00:00"] {
            assert_eq!(ClockTime::parse(bad), Err(NoClockTime), "{bad}");
        }
    }

    #[test]
    fn a_wait_has_a_json_form() {
        let nine = ClockTime::parse("09:00").ok();
        let table = [
            (SeriesWait::Hours(4), json!({ "hours": 4 })),
            (
                SeriesWait::Days { days: 3, at: nine },
                json!({ "days": { "days": 3, "at": "09:00" } }),
            ),
            (
                SeriesWait::Until {
                    at: datetime!(2027-02-09 09:00 UTC),
                },
                json!({ "until": { "at": "2027-02-09T09:00:00Z" } }),
            ),
        ];
        for (wait, json) in table {
            assert_eq!(serde_json::to_value(wait).expect("JSON"), json);
            let back: SeriesWait = serde_json::from_value(json).expect("the same");
            assert_eq!(back, wait);
        }
    }
}
