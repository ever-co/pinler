// SPDX-License-Identifier: Apache-2.0
//! Figures: a number somebody counted, or the reason why there is none.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

/// Why nobody can say a number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum NotMeasured {
    /// No mail of it left yet.
    NothingSent,
    /// The mail service tells nobody what became of a mail.
    NoReports,
    /// The sender counts no clicks.
    CountingOff,
    /// The text has no link that could be counted.
    NoCountedLink,
    /// Pinler does not see the answers to this address.
    NobodyReads,
    /// The module of the audiences is off, so nobody knows who left.
    AudiencesOff,
    /// Mail programs open mails by themselves, so an opening says nothing about a person.
    NoPicture,
    /// The part that counts it does not answer just now.
    NotAnswered,
}

impl NotMeasured {
    /// Every one of them.
    pub const ALL: [Self; 8] = [
        Self::NothingSent,
        Self::NoReports,
        Self::CountingOff,
        Self::NoCountedLink,
        Self::NobodyReads,
        Self::AudiencesOff,
        Self::NoPicture,
        Self::NotAnswered,
    ];

    /// What a person reads in place of the number.
    #[must_use]
    pub const fn sentence(self) -> &'static str {
        match self {
            Self::NothingSent => "Nothing was sent yet.",
            Self::NoReports => "Not measured: this mail service sends no reports.",
            Self::CountingOff => "Not measured: counting is off.",
            Self::NoCountedLink => "Not measured: there is no counted link.",
            Self::NobodyReads => "Not measured: nobody reads the answers to this address.",
            Self::AudiencesOff => "Not known while Audiences is off.",
            Self::NoPicture => "Not measured. Pinler puts no counting picture into a mail.",
            Self::NotAnswered => "Not known just now. It is asked again.",
        }
    }
}

/// How many people did something, or why nobody knows. Each person counts once, however often they did it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Figure {
    /// Somebody counted.
    Counted {
        /// How many people.
        people: u32,
        /// From when on it counts, when that is later than the first mail.
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            with = "time::serde::rfc3339::option"
        )]
        #[schemars(with = "Option<String>", extend("format" = "date-time"))]
        since: Option<OffsetDateTime>,
    },
    /// Nobody did.
    NotMeasured(NotMeasured),
}

impl Figure {
    /// This many, counted from the first mail on.
    #[must_use]
    pub const fn counted(people: u32) -> Self {
        Self::Counted {
            people,
            since: None,
        }
    }

    /// The number, when there is one. Whoever leaves the reason out says so, and never writes 0.
    #[must_use]
    pub const fn people(self) -> Option<u32> {
        match self {
            Self::Counted { people, .. } => Some(people),
            Self::NotMeasured(_) => None,
        }
    }
}

/// What came of an e-mail. Every number is read beside [`sent`](Self::sent): "12 of 214".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EmailFigures {
    /// How many mails the mail service took.
    pub sent: u32,
    /// How many of the people of the e-mail got none all the same: the service refused it, it was too late, or somebody
    /// stopped it. Whoever was [left out](crate::Email::left_out) before is not among them.
    pub not_sent: u32,
    /// Of how many nobody knows whether they went. They are never sent again.
    pub unknown: u32,
    /// How many arrived.
    pub arrived: Figure,
    /// How many came back.
    pub came_back: Figure,
    /// How many people pressed a counted link.
    pub clicked: Figure,
    /// How many people answered. A program that answers counts as nobody.
    pub answered: Figure,
    /// How many marked it as spam.
    pub spam: Figure,
    /// How many left the audience soon after it, and before another mail came.
    pub left: Figure,
    /// How many opened it. Nobody can say that today, and the reason stands here so that no page leaves it out in silence.
    pub opened: Figure,
}

impl EmailFigures {
    /// Before the first mail: nothing was sent, so nothing was measured.
    #[must_use]
    pub const fn nothing_sent() -> Self {
        const NOTHING: Figure = Figure::NotMeasured(NotMeasured::NothingSent);
        Self {
            sent: 0,
            not_sent: 0,
            unknown: 0,
            arrived: NOTHING,
            came_back: NOTHING,
            clicked: NOTHING,
            answered: NOTHING,
            spam: NOTHING,
            left: NOTHING,
            opened: Figure::NotMeasured(NotMeasured::NoPicture),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use time::macros::datetime;

    use super::*;

    #[test]
    fn a_figure_is_a_number_or_a_reason() {
        let since = Some(datetime!(2026-03-03 08:00 UTC));
        let table = [
            (Figure::counted(0), json!({ "counted": { "people": 0 } })),
            (
                Figure::Counted { people: 12, since },
                json!({ "counted": { "people": 12, "since": "2026-03-03T08:00:00Z" } }),
            ),
            (
                Figure::NotMeasured(NotMeasured::NoReports),
                json!({ "not-measured": "no-reports" }),
            ),
        ];
        for (figure, written) in table {
            assert_eq!(serde_json::to_value(figure).expect("JSON"), written);
            let back: Figure = serde_json::from_value(written).expect("a figure");
            assert_eq!(back, figure);
        }
        assert!(serde_json::from_value::<Figure>(json!(null)).is_err());
        assert!(serde_json::from_value::<Figure>(json!({ "counted": {} })).is_err());
    }

    #[test]
    fn what_nobody_measured_is_no_zero() {
        assert_eq!(Figure::counted(0).people(), Some(0));
        for reason in NotMeasured::ALL {
            assert_eq!(Figure::NotMeasured(reason).people(), None);
            let sentence = reason.sentence();
            assert!(sentence.ends_with('.'), "{sentence}");
            assert!(!sentence.contains('0'), "{sentence}");
        }
    }

    #[test]
    fn before_the_first_mail_every_figure_says_why_it_is_empty() {
        let written = serde_json::to_value(EmailFigures::nothing_sent()).expect("JSON");
        let nothing = json!({ "not-measured": "nothing-sent" });
        let expected = json!({
            "sent": 0,
            "not_sent": 0,
            "unknown": 0,
            "arrived": nothing,
            "came_back": nothing,
            "clicked": nothing,
            "answered": nothing,
            "spam": nothing,
            "left": nothing,
            "opened": { "not-measured": "no-picture" },
        });
        assert_eq!(written, expected);
    }
}
