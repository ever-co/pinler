// SPDX-License-Identifier: Apache-2.0
//! The service `receivers.send@1` and what its methods take.

use ever_pinler_core::contract;
use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::id::ContactId;
use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_core::record::RecordRef;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The longest key, in characters.
pub const KEY_LENGTH: usize = 200;

/// The longest words of a step, in characters.
pub const WORDS_LENGTH: usize = 1_000;

ever_pinler_core::id_type!(
    /// An address of the workspace that takes events.
    ReceiverId
);
ever_pinler_core::id_type!(
    /// One event for one receiver, as its log lists it.
    SentEventId
);

/// A detail about the person of an event that an owner can let a receiver have. There are no others.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum PersonDetail {
    /// Their e-mail address.
    Email,
    /// Their first name.
    FirstName,
    /// Their last name.
    LastName,
    /// Where they work.
    Company,
    /// Their country.
    Country,
    /// Their language.
    Language,
    /// Their tags.
    Tags,
}

impl PersonDetail {
    /// Every one of them, in the order a page shows them.
    pub const ALL: [Self; 7] = [
        Self::Email,
        Self::FirstName,
        Self::LastName,
        Self::Company,
        Self::Country,
        Self::Language,
        Self::Tags,
    ];

    /// What a page calls it.
    #[must_use]
    pub const fn words(self) -> &'static str {
        match self {
            Self::Email => "e-mail address",
            Self::FirstName => "first name",
            Self::LastName => "last name",
            Self::Company => "company",
            Self::Country => "country",
            Self::Language => "language",
            Self::Tags => "tags",
        }
    }
}

/// How a receiver is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ReceiverState {
    /// It has not taken a test yet. What happens waits for it.
    New,
    /// It takes events.
    Works,
    /// It does not answer at the moment. One event at a time tries the way.
    Down,
    /// A person paused it.
    Paused,
    /// It took nothing for days, or said that its address is gone.
    Off,
}

/// A receiver as another module shows it. Its address stays in the module, because it can hold a key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReceiverLine {
    /// The receiver.
    pub id: ReceiverId,
    /// The host of its address, by which people know it.
    pub host: String,
    /// What it gets about a person, in the order of [`PersonDetail::ALL`].
    pub details: Vec<PersonDetail>,
    /// How it is.
    pub state: ReceiverState,
}

/// The question which receivers a project has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AskReceivers {
    /// The project.
    pub project: ProjectId,
}

/// What a step of an automation tells one receiver.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TellReceiver {
    /// Whoever repeats a call with the same key gets the first answer, and nothing is sent twice.
    pub key: String,
    /// The project of the step.
    pub project: ProjectId,
    /// Who is told.
    pub receiver: ReceiverId,
    /// The record the step works for.
    pub record: RecordRef,
    /// The person it is about. The receiver gets the details that an owner ticked for it, read when it is sent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact: Option<ContactId>,
    /// What an editor typed in the step, up to [`WORDS_LENGTH`] characters. It is sent as it stands.
    pub words: String,
}

/// What came of telling a receiver.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ToldReceiver {
    /// Its line in the log of the receiver, which says later whether it was taken.
    pub send: SentEventId,
    /// Whether the key was there before.
    pub was_there: bool,
}

impl TellReceiver {
    /// The same without spaces around its words, or what is wrong with it. Whoever fills the contract asks this first.
    pub fn check(self) -> Answer<Result<Self, Problem>> {
        let length = self.key.chars().count();
        if !(1..=KEY_LENGTH).contains(&length) {
            let log =
                format!("a key needs 1 to {KEY_LENGTH} characters, and this one has {length}");
            return Err(CallError::permanent("wrong_key", log));
        }
        let words = self.words.trim().to_owned();
        if words.chars().count() <= WORDS_LENGTH {
            return Ok(Ok(Self { words, ..self }));
        }
        let long = FieldProblem {
            path: "words".to_owned(),
            message: format!("must have at most {WORDS_LENGTH} characters"),
        };
        Ok(Err(Problem::invalid("Check the step.", vec![long])))
    }
}

/// No such receiver in this workspace, or one that is not for this project.
#[must_use]
pub fn receiver_not_found() -> Problem {
    Problem::not_found("Receiver was not found.")
}

contract! {
    /// The receivers of events in the workspace a call is for.
    pub trait ReceiversSend = "receivers.send" @ 1, Service {
        /// Puts one event of the kind [`STEP`](crate::STEP) on its way to one receiver, once for each key. It waits like
        /// every other event of that receiver, also while it is paused or off, and goes out after the caller's transaction.
        fn tell(in transaction, TellReceiver) -> Result<ToldReceiver, Problem> as "tell", resend Safe;
        /// The receivers of a project, ordered by their host.
        fn receivers(AskReceivers) -> Vec<ReceiverLine> as "receivers", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::Contract;

    use super::*;

    #[test]
    fn a_repeat_does_no_harm_and_an_event_leaves_with_the_change_of_its_caller() {
        let operations = <dyn ReceiversSend as Contract>::operations();
        let marks: Vec<(&str, bool)> = operations
            .iter()
            .map(|one| (one.name.as_str(), one.in_transaction))
            .collect();
        assert_eq!(marks, [("tell", true), ("receivers", false)]);
    }

    #[test]
    fn a_page_shows_the_details_in_words() {
        let words = PersonDetail::ALL.map(PersonDetail::words).join(", ");
        let expected = "e-mail address, first name, last name, company, country, language, tags";
        assert_eq!(words, expected);
        let mut sorted = PersonDetail::ALL;
        sorted.sort_unstable();
        assert_eq!(
            sorted,
            PersonDetail::ALL,
            "a list of them sorts as a page shows it"
        );
    }
}
