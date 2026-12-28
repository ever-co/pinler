// SPDX-License-Identifier: Apache-2.0
//! Spans of time that follow each other. Whoever knows the calendar of a place cuts its days into them; whoever keeps
//! measurements counts what falls in each and needs to know no calendar.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

/// A span of time: from its first moment up to its end, which belongs to the next one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Span {
    /// The first moment in it.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub from: OffsetDateTime,
    /// The first moment after it.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub until: OffsetDateTime,
}

impl Span {
    /// From one moment up to another.
    #[must_use]
    pub const fn new(from: OffsetDateTime, until: OffsetDateTime) -> Self {
        Self { from, until }
    }

    /// Whether a moment falls in it.
    #[must_use]
    pub fn holds(&self, moment: OffsetDateTime) -> bool {
        (self.from..self.until).contains(&moment)
    }

    /// All of them as one, when there is one, each ends after it begins, and each begins where the one before it ends.
    #[must_use]
    pub fn whole(spans: &[Self]) -> Option<Self> {
        let (first, last) = spans.first().zip(spans.last())?;
        let follow = spans.windows(2).all(|pair| pair[0].until == pair[1].from);
        let end_later = spans.iter().all(|span| span.from < span.until);
        (follow && end_later).then_some(Self::new(first.from, last.until))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use time::macros::datetime;

    use super::*;

    const ONE: OffsetDateTime = datetime!(2026-03-01 22:00 UTC);
    const TWO: OffsetDateTime = datetime!(2026-03-02 22:00 UTC);
    const THREE: OffsetDateTime = datetime!(2026-03-03 22:00 UTC);

    #[test]
    fn a_span_holds_its_first_moment_and_not_its_end() {
        let day = Span::new(ONE, TWO);
        assert!(day.holds(ONE) && !day.holds(TWO));
        assert!(!day.holds(ONE - time::Duration::NANOSECOND));
        let written = serde_json::to_value(day).expect("JSON");
        let expected = json!({ "from": "2026-03-01T22:00:00Z", "until": "2026-03-02T22:00:00Z" });
        assert_eq!(written, expected);
    }

    #[test]
    fn spans_that_follow_each_other_are_one() {
        let days = [Span::new(ONE, TWO), Span::new(TWO, THREE)];
        assert_eq!(Span::whole(&days), Some(Span::new(ONE, THREE)));
        let wrong = [
            vec![],
            vec![Span::new(ONE, ONE)],
            vec![Span::new(TWO, ONE)],
            vec![days[1], days[0]],
            vec![days[0], Span::new(TWO + time::Duration::SECOND, THREE)],
            vec![days[0], Span::new(TWO - time::Duration::SECOND, THREE)],
        ];
        for spans in wrong {
            assert_eq!(Span::whole(&spans), None, "{spans:?}");
        }
    }
}
