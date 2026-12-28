// SPDX-License-Identifier: Apache-2.0
//! A moment in JSON, written as the old API wrote every date: in UTC, with three digits of a second's fraction and `Z` at
//! the end, `2026-12-14T09:00:20.000Z`. A finer fraction is cut, as the old API cut the microseconds of the database.
//! Any time of RFC 3339 is read.
//!
//! ```
//! use serde::Serialize;
//! use time::OffsetDateTime;
//!
//! #[derive(Serialize)]
//! struct Invitation {
//!     #[serde(with = "ever_pinler_core::moment")]
//!     created_at: OffsetDateTime,
//!     #[serde(with = "ever_pinler_core::moment::option")]
//!     revoked_at: Option<OffsetDateTime>,
//! }
//! ```

use serde::de::Error as _;
use serde::ser::Error as _;
use serde::{Deserialize as _, Deserializer, Serializer};
use time::format_description::BorrowedFormatItem;
use time::format_description::well_known::Rfc3339;
use time::macros::format_description;
use time::{OffsetDateTime, UtcOffset};

/// How a moment is written.
const WRITTEN: &[BorrowedFormatItem<'static>] =
    format_description!("[year]-[month]-[day]T[hour]:[minute]:[second].[subsecond digits:3]Z");

/// The moment as the API writes it.
///
/// # Errors
///
/// When its year has more than four digits.
pub fn text(moment: OffsetDateTime) -> Result<String, time::error::Format> {
    moment.to_offset(UtcOffset::UTC).format(WRITTEN)
}

/// Writes a moment.
///
/// # Errors
///
/// When its year has more than four digits.
pub fn serialize<S: Serializer>(moment: &OffsetDateTime, serializer: S) -> Result<S::Ok, S::Error> {
    let written = text(*moment).map_err(S::Error::custom)?;
    serializer.serialize_str(&written)
}

/// Reads a moment.
///
/// # Errors
///
/// When the text is no time of RFC 3339.
pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<OffsetDateTime, D::Error> {
    let written = String::deserialize(deserializer)?;
    read(&written).map_err(D::Error::custom)
}

fn read(written: &str) -> Result<OffsetDateTime, time::error::Parse> {
    OffsetDateTime::parse(written, &Rfc3339)
}

/// The same for a moment that may be missing, written as `null`.
pub mod option {
    use serde::de::Error as _;
    use serde::{Deserialize as _, Deserializer, Serializer};
    use time::OffsetDateTime;

    /// Writes a moment, or `null`.
    ///
    /// # Errors
    ///
    /// When its year has more than four digits.
    pub fn serialize<S: Serializer>(
        moment: &Option<OffsetDateTime>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        match moment {
            Some(moment) => super::serialize(moment, serializer),
            None => serializer.serialize_none(),
        }
    }

    /// Reads a moment, or `null`.
    ///
    /// # Errors
    ///
    /// When the text is no time of RFC 3339.
    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<OffsetDateTime>, D::Error> {
        let written = Option::<String>::deserialize(deserializer)?;
        let read = written.as_deref().map(super::read);
        read.transpose().map_err(D::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use serde::{Deserialize, Serialize};
    use serde_json::{Value, json};
    use time::macros::datetime;

    use super::*;

    #[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
    struct Dated {
        #[serde(with = "super")]
        at: OffsetDateTime,
        #[serde(with = "super::option")]
        ended: Option<OffsetDateTime>,
    }

    fn written(at: OffsetDateTime, ended: Option<OffsetDateTime>) -> Value {
        serde_json::to_value(Dated { at, ended }).expect("written")
    }

    /// `createdAt` and `expiresAt` of the first invitation of the recording `tests/golden/workspaces/invitations.json`
    /// (G25): whole seconds, with the three digits all the same.
    #[test]
    fn a_whole_second_is_written_as_the_old_api_wrote_it() {
        let made = datetime!(2026-03-02 09:00:20 UTC);
        let ends = datetime!(2026-03-09 09:00:20 UTC);
        let expected =
            json!({ "at": "2026-03-02T09:00:20.000Z", "ended": "2026-03-09T09:00:20.000Z" });
        assert_eq!(written(made, Some(ends)), expected);
    }

    /// The database keeps microseconds; the old API had milliseconds of them and cut the rest. No recording holds a
    /// fraction: the old suites ran on a clock that stood still at whole seconds.
    #[test]
    fn a_fraction_keeps_its_three_first_digits() {
        let at = datetime!(2026-03-02 09:00:20.123_999 UTC);
        let expected = json!({ "at": "2026-03-02T09:00:20.123Z", "ended": null });
        assert_eq!(written(at, None), expected);
    }

    /// No recorded answer holds a time with an offset; the old texts give one as an example of what a person may send
    /// (`apps/api/src/public-tools-schema.ts:55`). Written, it is in UTC.
    #[test]
    fn a_time_with_an_offset_is_written_in_utc() {
        let at = datetime!(2026-03-14 09:30:00 +01:00);
        let expected = json!({ "at": "2026-03-14T08:30:00.000Z", "ended": null });
        assert_eq!(written(at, None), expected);
    }

    #[test]
    fn any_time_of_rfc_3339_is_read() {
        let texts = [
            "2026-03-02T09:00:20Z",
            "2026-03-02T09:00:20.000Z",
            "2026-03-02T10:00:20+01:00",
            "2026-03-02T09:00:20.000000000Z",
        ];
        for text in texts {
            let sent = json!({ "at": text, "ended": text });
            let read: Dated = serde_json::from_value(sent).expect("a time");
            let at = datetime!(2026-03-02 09:00:20 UTC);
            assert_eq!(
                read,
                Dated {
                    at,
                    ended: Some(at)
                },
                "{text}"
            );
        }
        let fine = json!({ "at": "2026-03-02T09:00:20.123456789Z", "ended": null });
        let read: Dated = serde_json::from_value(fine).expect("a time");
        assert_eq!(read.at, datetime!(2026-03-02 09:00:20.123_456_789 UTC));
        assert_eq!(read.ended, None);
        let wrong = json!({ "at": "2 March 2026", "ended": null });
        assert!(serde_json::from_value::<Dated>(wrong).is_err());
    }
}
