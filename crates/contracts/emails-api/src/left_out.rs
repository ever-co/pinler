// SPDX-License-Identifier: Apache-2.0
//! Why somebody does not get an e-mail.

use ever_pinler_delivery_api::BlockReason;
use ever_pinler_subscribers_api::NoConsent;
use ever_pinler_templates_api::FieldName;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Why somebody is left out before anything is queued for them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum LeftOut {
    /// Nothing shows that they want the mail of this audience.
    NoConsent(NoConsent),
    /// Something speaks against every mail to them.
    DoNotWrite(BlockReason),
    /// Somebody else of this e-mail has the same address and gets it.
    SameAddress,
    /// These fields are empty for them, and the text says nothing else in that place.
    EmptyFields(Vec<FieldName>),
    /// With their values the text is longer than a mail may be.
    TooLong,
    /// They belong to a group somebody left out: its number in the list of the e-mail, from 1.
    ByYou(u8),
    /// The project no longer knows them.
    NotThere,
}

impl LeftOut {
    /// The stable word for programs, for filters and for counting. The fields and the number of a group are not in it.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::NoConsent(why) => code_of_consent(*why),
            Self::DoNotWrite(why) => code_of_block(*why),
            Self::SameAddress => "same-address",
            Self::EmptyFields(_) => "empty-fields",
            Self::TooLong => "too-long",
            Self::ByYou(_) => "by-you",
            Self::NotThere => "not-there",
        }
    }

    /// What a person reads beside the name.
    #[must_use]
    pub fn sentence(&self) -> String {
        match self {
            Self::NoConsent(why) => why.sentence().to_owned(),
            Self::DoNotWrite(why) => why.sentence().to_owned(),
            Self::SameAddress => "Somebody else here has the same address and gets it.".to_owned(),
            Self::EmptyFields(fields) => {
                let names: Vec<&str> = fields.iter().map(FieldName::as_str).collect();
                format!("Empty for this person: {}.", names.join(", "))
            }
            Self::TooLong => "The text is too long with the values of this person.".to_owned(),
            Self::ByYou(_) => "Left out by you.".to_owned(),
            Self::NotThere => "Is no longer in this project.".to_owned(),
        }
    }
}

const fn code_of_consent(why: NoConsent) -> &'static str {
    match why {
        NoConsent::NotOnList => "not-on-list",
        NoConsent::WaitingToConfirm => "waiting-to-confirm",
        NoConsent::Left => "left",
        NoConsent::Bounced => "bounced",
        NoConsent::Complained => "complained",
        NoConsent::Archived => "archived",
        NoConsent::NoUsableConsent => "no-usable-consent",
    }
}

const fn code_of_block(why: BlockReason) -> &'static str {
    match why {
        BlockReason::UnsubscribeAll => "unsubscribe-all",
        BlockReason::Complaint => "complaint",
        BlockReason::HardBounce => "hard-bounce",
        BlockReason::Erased => "erased",
        BlockReason::Legal => "legal",
        BlockReason::Manual => "manual",
        BlockReason::NotThisProduct => "not-this-product",
        BlockReason::NotThisAudience => "not-this-audience",
        BlockReason::NoProof => "no-proof",
        BlockReason::SourceForbids => "source-forbids",
        BlockReason::Country => "country",
        BlockReason::Example => "example",
        BlockReason::NoAddress => "no-address",
        BlockReason::SharedAddress => "shared-address",
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use serde_json::{Value, json};

    use super::*;

    const CONSENT: [NoConsent; 7] = [
        NoConsent::NotOnList,
        NoConsent::WaitingToConfirm,
        NoConsent::Left,
        NoConsent::Bounced,
        NoConsent::Complained,
        NoConsent::Archived,
        NoConsent::NoUsableConsent,
    ];

    fn every() -> Vec<LeftOut> {
        let name = FieldName::parse("contact.company").expect("a field");
        let own = [
            LeftOut::SameAddress,
            LeftOut::EmptyFields(vec![name]),
            LeftOut::TooLong,
            LeftOut::ByYou(1),
            LeftOut::NotThere,
        ];
        let consent = CONSENT.map(LeftOut::NoConsent);
        let blocks = BlockReason::ALL.map(LeftOut::DoNotWrite);
        consent.into_iter().chain(blocks).chain(own).collect()
    }

    #[test]
    fn every_reason_has_a_code_and_a_sentence_of_its_own_place() {
        let every = every();
        let codes: BTreeSet<&str> = every.iter().map(LeftOut::code).collect();
        assert_eq!(codes.len(), every.len(), "two reasons share a code");
        for reason in &every {
            let sentence = reason.sentence();
            assert!(sentence.ends_with('.'), "{sentence}");
        }
    }

    #[test]
    fn the_code_of_a_borrowed_reason_is_the_word_its_owner_writes() {
        for reason in every() {
            let inner = match serde_json::to_value(&reason).expect("JSON") {
                Value::Object(one) => one.into_iter().next().map(|(_, value)| value),
                word => Some(word),
            };
            if let Some(Value::String(word)) = inner {
                assert_eq!(word, reason.code());
            }
        }
    }

    #[test]
    fn empty_fields_are_named() {
        let fields = ["contact.first_name", "contact.company"];
        let fields = fields.map(|name| FieldName::parse(name).expect("a field"));
        let reason = LeftOut::EmptyFields(fields.to_vec());
        assert_eq!(
            reason.sentence(),
            "Empty for this person: contact.first_name, contact.company."
        );
        let written = json!({ "empty-fields": ["contact.first_name", "contact.company"] });
        assert_eq!(serde_json::to_value(&reason).expect("JSON"), written);
    }
}
