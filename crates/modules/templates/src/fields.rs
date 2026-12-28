// SPDX-License-Identifier: Apache-2.0
//! The fields a text may name. Whoever sends the message puts a value in the place of each.

use crate::tables::kinds::StoredKind;

/// A field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Known {
    /// How a text names it, such as `contact.first_name`.
    pub(crate) name: &'static str,
    /// What a person calls it.
    pub(crate) title: &'static str,
    pub(crate) example: &'static str,
    pub(crate) holds: Holds,
    /// Whether some people have none, so that the text needs other words for them.
    pub(crate) can_be_empty: bool,
    kinds: Kinds,
}

/// What stands in the place of a field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Holds {
    Words,
    /// Yes or no. It decides whether a part of the text shows.
    YesOrNo,
    /// The address of a page.
    Address,
}

/// In which kinds of text a field has a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kinds {
    Every,
    /// Those of an audience: the confirmation and the welcome.
    OfAudiences,
    Confirmation,
}

const fn words(name: &'static str, title: &'static str, example: &'static str) -> Known {
    Known {
        name,
        title,
        example,
        holds: Holds::Words,
        can_be_empty: false,
        kinds: Kinds::Every,
    }
}

impl Known {
    const fn or_empty(mut self) -> Self {
        self.can_be_empty = true;
        self
    }

    const fn of_audiences(mut self) -> Self {
        self.kinds = Kinds::OfAudiences;
        self
    }

    const fn of_confirmations(mut self) -> Self {
        self.kinds = Kinds::Confirmation;
        self
    }

    const fn holding(mut self, holds: Holds) -> Self {
        self.holds = holds;
        self
    }
}

const fn yes_or_no(name: &'static str, title: &'static str) -> Known {
    words(name, title, "yes")
        .of_audiences()
        .holding(Holds::YesOrNo)
}

const KNOWN: &[Known] = &[
    words("contact.first_name", "First name", "Maria").or_empty(),
    words("contact.last_name", "Last name", "Sommer").or_empty(),
    words("contact.name", "Full name", "Maria Sommer").or_empty(),
    words("contact.company", "Company", "Slotwise").or_empty(),
    words("project.name", "Name of the project", "Slotwise"),
    words(
        "project.website",
        "Website of the project",
        "https://slotwise.example.com",
    )
    .holding(Holds::Address),
    words("audience.name", "Name of the audience", "Product news").of_audiences(),
    words("audience.product", "Product of the audience", "Slotwise").of_audiences(),
    words(
        "audience.product_description",
        "Description of the product",
        "Slotwise finds a time that suits everybody.",
    )
    .of_audiences()
    .or_empty(),
    words(
        "audience.product_url",
        "Page of the product",
        "https://slotwise.example.com",
    )
    .of_audiences()
    .or_empty()
    .holding(Holds::Address),
    words(
        "audience.product_url_label",
        "Words of the link to that page",
        "slotwise.example.com",
    )
    .of_audiences()
    .or_empty(),
    words(
        "audience.from_name",
        "Name of the sender",
        "Maria of Slotwise",
    )
    .of_audiences(),
    words(
        "audience.from_email",
        "Address of the sender",
        "maria@slotwise.example.com",
    )
    .of_audiences(),
    words(
        "membership.source_site",
        "Site where they signed up",
        "slotwise.example.com",
    )
    .of_audiences()
    .or_empty(),
    words(
        "membership.signed_up_month",
        "Month they signed up in",
        "March 2026",
    )
    .of_audiences(),
    words(
        "membership.edition_interest",
        "Edition they asked for",
        "Team",
    )
    .of_audiences()
    .or_empty(),
    words("membership.role", "Role they asked for", "Designer")
        .of_audiences()
        .or_empty(),
    yes_or_no(
        "membership.imported",
        "Whether they came with an older list",
    ),
    yes_or_no("membership.late_welcome", "Whether they signed up long ago"),
    yes_or_no("membership.from_app", "Whether they signed up in the app"),
    yes_or_no("membership.intent_demo", "Whether they asked for a demo"),
    yes_or_no(
        "membership.intent_waitlist",
        "Whether they wait for the product",
    ),
    yes_or_no("membership.intent_hiring", "Whether they look for work"),
    words(
        "links.confirm",
        "Link to confirm",
        "https://slotwise.example.com/confirm",
    )
    .of_confirmations()
    .holding(Holds::Address),
    words(
        "links.confirm_valid_days",
        "Days the link to confirm works",
        "7",
    )
    .of_confirmations(),
    words(
        "links.unsubscribe",
        "Link to leave",
        "https://slotwise.example.com/leave",
    )
    .of_audiences()
    .holding(Holds::Address),
    words("sender.legal_name", "Company that sends", "Slotwise GmbH").of_audiences(),
    words(
        "sender.postal_address",
        "Postal address of that company",
        "Example Street 1, 10115 Berlin",
    )
    .of_audiences(),
];

/// The fields of a kind of text, or all of them.
pub(crate) fn known(kind: Option<StoredKind>) -> impl Iterator<Item = &'static Known> {
    let fits = move |known: &&Known| kind.is_none_or(|kind| known.is_in(kind));
    KNOWN.iter().filter(fits)
}

/// The field of this name in a kind of text.
pub(crate) fn find(kind: StoredKind, name: &str) -> Option<&'static Known> {
    known(Some(kind)).find(|known| known.name == name)
}

/// What stands in the place of a field that has no value yet.
pub(crate) fn example(name: &str) -> &'static str {
    let known = known(None).find(|known| known.name == name);
    known.map_or("…", |known| known.example)
}

impl Known {
    fn is_in(&self, kind: StoredKind) -> bool {
        match self.kinds {
            Kinds::Every => true,
            Kinds::OfAudiences => matches!(kind, StoredKind::Confirmation | StoredKind::Welcome),
            Kinds::Confirmation => kind == StoredKind::Confirmation,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use ever_pinler_templates_api::FieldName;

    use super::*;

    #[test]
    fn every_name_can_stand_in_a_text_and_is_there_once() {
        let mut names = BTreeSet::new();
        for field in KNOWN {
            assert!(FieldName::parse(field.name).is_ok(), "{}", field.name);
            assert!(names.insert(field.name), "{}", field.name);
        }
    }

    #[test]
    fn a_letter_knows_nothing_of_an_audience() {
        let of_letters: Vec<&str> = known(Some(StoredKind::Letter))
            .map(|one| one.name)
            .collect();
        let expected = [
            "contact.first_name",
            "contact.last_name",
            "contact.name",
            "contact.company",
            "project.name",
            "project.website",
        ];
        assert_eq!(of_letters, expected);
        let knows = |kind, name| known(Some(kind)).any(|one| one.name == name);
        assert!(knows(StoredKind::Confirmation, "links.confirm"));
        assert!(!knows(StoredKind::Welcome, "links.confirm"));
        assert!(knows(StoredKind::Welcome, "links.unsubscribe"));
    }
}
