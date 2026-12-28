// SPDX-License-Identifier: Apache-2.0
//! Why a person gets no message of a text.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::field::FieldName;

/// A field without words that this person may be shown.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
pub struct MissingField {
    /// The field.
    pub field: FieldName,
    /// What is wrong with it.
    pub why: WhyMissing,
}

/// Why a field counts as missing. The three about a name are asked only of what others wrote about a person: people sign
/// others up with a name that is a message of their own, so that our mail carries it.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum WhyMissing {
    /// Nobody knows a value, or a reader would see nothing of it.
    Empty,
    /// A mail program could make a link of it, alone or with what stands beside it in the text.
    LooksLikeAWebAddress,
    /// It has more letters than a name.
    TooLong,
    /// It has as many digits as a phone number.
    HoldsANumber,
    /// It has a value, and the subject says nothing for somebody who has one.
    LeavesNoSubject,
}

impl WhyMissing {
    /// Every reason, in the order in which a person reads them.
    pub const ALL: [Self; 5] = [
        Self::Empty,
        Self::LooksLikeAWebAddress,
        Self::TooLong,
        Self::HoldsANumber,
        Self::LeavesNoSubject,
    ];

    /// How the sentence for this reason begins. The names of the fields follow.
    const fn sentence(self) -> &'static str {
        match self {
            Self::Empty => "These fields are empty for this person",
            Self::LooksLikeAWebAddress => "These look like a web address",
            Self::TooLong => "These are too long for a name",
            Self::HoldsANumber => "These have a phone number in them",
            Self::LeavesNoSubject => "The subject is empty for whoever has these",
        }
    }
}

/// What a person reads when a message lacks values. It is no refusal: the others get theirs.
#[must_use]
pub fn fields_missing(missing: &[MissingField]) -> String {
    let sentences = WhyMissing::ALL.map(|why| {
        let names = missing.iter().filter(|one| one.why == why);
        let names: Vec<&str> = names.map(|one| one.field.as_str()).collect();
        if names.is_empty() {
            return String::new();
        }
        format!("{}: {}. ", why.sentence(), names.join(", "))
    });
    [
        &sentences.concat(),
        "Give each a fallback or leave the person out.",
    ]
    .concat()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn missing(field: &str, why: WhyMissing) -> MissingField {
        let field = FieldName::parse(field).expect("a field");
        MissingField { field, why }
    }

    #[test]
    fn the_sentence_names_each_field_beside_its_reason() {
        let empty = [
            missing("contact.company", WhyMissing::Empty),
            missing("contact.first_name", WhyMissing::Empty),
        ];
        assert_eq!(
            fields_missing(&empty),
            "These fields are empty for this person: contact.company, contact.first_name. Give each a fallback or leave \
             the person out."
        );
        let others = [
            missing("contact.city", WhyMissing::HoldsANumber),
            missing("contact.company", WhyMissing::LooksLikeAWebAddress),
            missing("contact.first_name", WhyMissing::TooLong),
            missing("contact.plan", WhyMissing::Empty),
            missing("contact.title", WhyMissing::LeavesNoSubject),
        ];
        assert_eq!(
            fields_missing(&others),
            "These fields are empty for this person: contact.plan. These look like a web address: contact.company. These \
             are too long for a name: contact.first_name. These have a phone number in them: contact.city. The \
             subject is empty for whoever has these: contact.title. Give each a fallback or leave the person out."
        );
    }

    #[test]
    fn a_reason_is_written_with_small_letters() {
        let written =
            serde_json::to_value(missing("contact.name", WhyMissing::LooksLikeAWebAddress));
        let expected = json!({ "field": "contact.name", "why": "looks-like-a-web-address" });
        assert_eq!(written.expect("JSON"), expected);
    }
}
