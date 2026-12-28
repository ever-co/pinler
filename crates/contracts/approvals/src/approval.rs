// SPDX-License-Identifier: Apache-2.0
//! One yes.

use ever_pinler_core::id::{ContactId, PersonMark};
use ever_pinler_core::problem::Problem;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::approver::Approver;
use crate::covers::{Covers, People};
use crate::fingerprint::Fingerprint;
use crate::refusals::approval_outdated;

/// What somebody said yes to, and when.
///
/// Only the library `approval-mark` makes one, because it computes the fingerprint. Nobody can write one down:
///
/// ```compile_fail,E0451
/// # use ever_pinler_approvals_api::{Approval, Approver, Covers, Fingerprint};
/// # fn made(covers: Covers, fingerprint: Fingerprint, at: time::OffsetDateTime) -> Approval {
/// Approval { covers, fingerprint, by: Approver::LocalOwner, at }
/// # }
/// ```
///
/// It can be read back from JSON, so it guards against mistakes and is no lock. The record it stands on is compared with
/// it again before anything is sent.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Approval {
    covers: Covers,
    fingerprint: Fingerprint,
    by: Approver,
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    at: OffsetDateTime,
}

impl Approval {
    /// The yes to this, with the fingerprint of it. For the library `approval-mark` alone.
    #[must_use]
    pub const fn issue(
        covers: Covers,
        fingerprint: Fingerprint,
        by: Approver,
        at: OffsetDateTime,
    ) -> Self {
        Self {
            covers,
            fingerprint,
            by,
            at,
        }
    }

    /// What it stands for.
    #[must_use]
    pub const fn covers(&self) -> &Covers {
        &self.covers
    }

    /// The fingerprint of what it stands for.
    #[must_use]
    pub const fn fingerprint(&self) -> &Fingerprint {
        &self.fingerprint
    }

    /// Who said yes.
    #[must_use]
    pub const fn by(&self) -> &Approver {
        &self.by
    }

    /// When.
    #[must_use]
    pub const fn at(&self) -> OffsetDateTime {
        self.at
    }

    /// Whether it still counts for a record whose fingerprint is this one now, or [`approval_outdated`].
    pub fn counts_for(&self, now: &Fingerprint) -> Result<(), Problem> {
        if self.fingerprint == *now {
            return Ok(());
        }
        Err(approval_outdated())
    }

    /// Whether it covers one message: this text, to this person, from this sender.
    ///
    /// For a snapshot and for whoever comes in, whether this person is one of them is asked elsewhere. A yes to a text
    /// alone covers no message. A yes without a sender covers every sender, and [`Covers::fits`] allows one for service mail
    /// only.
    #[must_use]
    pub fn covers_message(
        &self,
        text: &Fingerprint,
        contact: ContactId,
        sender: &Fingerprint,
    ) -> bool {
        let Covers {
            texts,
            people,
            sender: approved_sender,
            ..
        } = &self.covers;
        let is_for_them = match people {
            Some(People::One { person }) => *person == PersonMark::of(contact),
            Some(People::OneById { one }) => one.is(contact),
            Some(People::Snapshot { .. } | People::WhoEnters { .. }) => true,
            None => false,
        };
        let is_from_there = approved_sender.as_ref().is_none_or(|one| one == sender);
        texts.contains(text) && is_for_them && is_from_there
    }
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;
    use uuid::Uuid;

    use super::*;

    const INES: ContactId = ContactId(Uuid::from_u128(1));
    const TOM: ContactId = ContactId(Uuid::from_u128(2));

    fn mark(digit: char) -> Fingerprint {
        Fingerprint::parse(digit.to_string().repeat(64)).expect("a fingerprint")
    }

    fn yes_to(people: Option<People>, sender: Option<Fingerprint>) -> Approval {
        let covers = Covers {
            people,
            sender,
            ..Covers::texts(vec![mark('a'), mark('b')])
        };
        let at = datetime!(2026-03-02 09:00 UTC);
        Approval::issue(covers, mark('c'), Approver::LocalOwner, at)
    }

    #[test]
    fn a_message_is_covered_by_its_text_its_person_and_its_sender() {
        let ines = || {
            Some(People::One {
                person: PersonMark::of(INES),
            })
        };
        let yes = yes_to(ines(), Some(mark('d')));
        assert!(yes.covers_message(&mark('b'), INES, &mark('d')));
        assert!(!yes.covers_message(&mark('e'), INES, &mark('d')), "a text");
        assert!(!yes.covers_message(&mark('b'), TOM, &mark('d')), "a person");
        assert!(
            !yes.covers_message(&mark('b'), INES, &mark('e')),
            "a sender"
        );
        let any_sender = yes_to(ines(), None);
        assert!(any_sender.covers_message(&mark('a'), INES, &mark('e')));
        let everybody = People::Snapshot {
            snapshot: Uuid::nil(),
            count: 2,
        };
        assert!(yes_to(Some(everybody), None).covers_message(&mark('a'), TOM, &mark('e')));
        assert!(
            !yes_to(None, None).covers_message(&mark('a'), INES, &mark('e')),
            "a text alone"
        );
    }

    #[test]
    fn a_yes_that_names_its_person_by_id_still_covers_their_message() {
        let by_id = serde_json::json!({ "one": { "contact": INES } });
        let yes = yes_to(serde_json::from_value(by_id).expect("people"), None);
        assert!(yes.covers_message(&mark('b'), INES, &mark('d')));
        assert!(!yes.covers_message(&mark('b'), TOM, &mark('d')));
    }

    #[test]
    fn a_record_that_changed_needs_a_new_yes() {
        let yes = yes_to(None, None);
        assert_eq!(yes.counts_for(&mark('c')), Ok(()));
        assert_eq!(yes.counts_for(&mark('d')), Err(approval_outdated()));
        let written = serde_json::to_string(&yes).expect("JSON");
        assert_eq!(serde_json::from_str::<Approval>(&written).ok(), Some(yes));
    }
}
