// SPDX-License-Identifier: Apache-2.0
//! Who somebody is in a project, under every id and every address they have or had there. A "never again" has to hold
//! for all of them.

use ever_pinler_core::contract::Answer;
use ever_pinler_core::id::ContactId;
use ever_pinler_mail_api::Address;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::contacts::{MAX_PEOPLE, check_count};
use crate::whom::WrittenAddress;

/// Somebody, named by what a caller has of them.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum WhoIs {
    /// The person with this id.
    Contact(ContactId),
    /// Whoever has or had this address.
    Address(Address),
}

impl WhoIs {
    /// The address that was asked for, in the one form in which addresses are kept. Nothing for an id, and for an address
    /// that has no such form and so belongs to nobody.
    #[must_use]
    pub fn address(&self) -> Option<Address> {
        match self {
            Self::Contact(_) => None,
            Self::Address(address) => WrittenAddress::from(address.as_str()).read().ok(),
        }
    }
}

/// Up to [`MAX_PEOPLE`] people to look up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AskKnownBy {
    /// The project.
    pub project: ProjectId,
    /// The people.
    pub who: Vec<WhoIs>,
}

impl AskKnownBy {
    /// Refuses more than [`MAX_PEOPLE`]. Whoever implements [`Contacts`](crate::Contacts) asks this first.
    pub fn check(&self) -> Answer<()> {
        check_count(&self.who, MAX_PEOPLE)
    }
}

/// What a project knows one person by.
///
/// It says what this project learned and nothing of another one. An id behind which this project knows nobody, also of
/// somebody who was erased, answers with nothing at all.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct KnownBy {
    /// The person, or nothing when the project does not know them. Somebody the project removed counts for as long as they
    /// can be put back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact: Option<ContactId>,
    /// The other ids they have in this project, at most [`MAX_ALSO`](crate::MAX_ALSO).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<ContactId>,
    /// Where a mail to them goes now, or the address that was asked for when nobody has it here. Nothing for somebody known
    /// by a login only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<Address>,
    /// Every address they have or had in this project, the one of now first, or the address that was asked for. Each has
    /// an id of its own, so there are no more of them than ids.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub addresses: Vec<Address>,
    /// Whether they are made up, to show a first project how people look.
    #[serde(default)]
    pub example: bool,
}

impl KnownBy {
    /// The answer for somebody the project does not know.
    #[must_use]
    pub fn nobody(who: &WhoIs) -> Self {
        let address = who.address();
        Self {
            addresses: address.iter().cloned().collect(),
            address,
            ..Self::default()
        }
    }

    /// The same person with the addresses they had before. One that is there already is not added again.
    #[must_use]
    pub fn with_addresses(mut self, before: impl IntoIterator<Item = Address>) -> Self {
        for address in self.address.clone().into_iter().chain(before) {
            if !self.addresses.contains(&address) {
                self.addresses.push(address);
            }
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;

    fn address(text: &str) -> Address {
        Address::parse(text).expect("an address")
    }

    #[test]
    fn nobody_is_known_by_the_address_that_was_asked_for() {
        let written = WhoIs::Address(address("Ines@EXAMPLE.com"));
        let nobody = KnownBy::nobody(&written);
        assert_eq!(nobody.contact, None);
        assert_eq!(nobody.address, Some(address("ines@example.com")));
        assert_eq!(nobody.addresses, [address("ines@example.com")]);
        let by_id = WhoIs::Contact(ContactId(Uuid::from_u128(2)));
        assert_eq!(KnownBy::nobody(&by_id), KnownBy::default());
        let of_no_form = WhoIs::Address(address("jos\u{e9}@example.com"));
        assert_eq!(KnownBy::nobody(&of_no_form), KnownBy::default());
    }

    #[test]
    fn the_address_of_now_is_the_first_and_each_is_there_once() {
        let known = KnownBy {
            address: Some(address("new@example.com")),
            ..KnownBy::default()
        };
        let before = ["old@example.com", "new@example.com", "old@example.com"];
        let known = known.with_addresses(before.map(address));
        let expected = ["new@example.com", "old@example.com"].map(address);
        assert_eq!(known.addresses, expected);
    }

    #[test]
    fn a_question_names_at_most_500_people() {
        let ask = |count| AskKnownBy {
            project: ProjectId(Uuid::from_u128(1)),
            who: vec![WhoIs::Contact(ContactId(Uuid::from_u128(2))); count],
        };
        assert_eq!(ask(MAX_PEOPLE).check(), Ok(()));
        let error = ask(MAX_PEOPLE + 1).check().expect_err("one more");
        assert_eq!(error.code, "too_many");
    }
}
