// SPDX-License-Identifier: Apache-2.0
//! Who somebody is, as `people` knows them, and what `delivery` says about writing to them.
//!
//! A membership stays on the id it was made with. So every question about somebody goes over all the ids they have in the
//! project: whoever left under an older address stays out under the new one.

use ever_pinler_core::id::ContactId;
use ever_pinler_delivery_api::{
    Addressee, AskBlocksHere, BlockReason, DeliverySuppression, Standing,
};
use ever_pinler_people_api::{AskKnownBy, Contact, Contacts, WhoIs};
use ever_pinler_projects_api::ProjectId;
use uuid::Uuid;

use crate::status::Word;
use crate::work::{Halt, Work};

/// Somebody, with every id they have in the project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Person {
    /// The id they have now.
    pub(crate) id: ContactId,
    also: Vec<ContactId>,
}

impl Person {
    /// The person with this id alone. The project does not know them any more, but may still have their memberships.
    pub(crate) const fn alone(id: ContactId) -> Self {
        let also = Vec::new();
        Self { id, also }
    }

    pub(crate) fn is(&self, id: Uuid) -> bool {
        self.ids().any(|one| one == id)
    }

    pub(crate) fn ids(&self) -> impl Iterator<Item = Uuid> {
        let also = self.also.iter().map(|id| id.uuid());
        std::iter::once(self.id.uuid()).chain(also)
    }
}

impl From<&Contact> for Person {
    fn from(contact: &Contact) -> Self {
        Self {
            id: contact.id,
            also: contact.also.clone(),
        }
    }
}

/// Who these are, one for each id in their order. At most 500 are asked at once.
pub(crate) async fn behind(
    work: &Work<'_>,
    project: ProjectId,
    asked: &[ContactId],
) -> Result<Vec<Person>, Halt> {
    if asked.is_empty() {
        return Ok(Vec::new());
    }
    let who = asked.iter().map(|id| WhoIs::Contact(*id)).collect();
    let question = AskKnownBy { project, who };
    let people = work.service::<dyn Contacts>().await?;
    let known = people.known_by_here(work.call, work.txn, question).await?;
    let persons = asked.iter().zip(known).map(|(asked, known)| {
        let also = known.also;
        known
            .contact
            .map_or(Person::alone(*asked), |id| Person { id, also })
    });
    Ok(persons.collect())
}

/// What stands against writing to this person.
pub(crate) async fn word(
    work: &Work<'_>,
    project: ProjectId,
    audience: Uuid,
    contact: ContactId,
) -> Result<Word, Halt> {
    let list = work.service::<dyn DeliverySuppression>().await?;
    let question = AskBlocksHere {
        project,
        audience: Some(audience.into()),
        who: Addressee::Contact(contact),
    };
    let standing = list.ask_here(work.call, work.txn, question).await?;
    Ok(weigh(&standing))
}

/// The heaviest of the words. What says only that nobody agreed yet is no word against a sign-up.
fn weigh(standing: &Standing) -> Word {
    let has =
        |wanted: fn(BlockReason) -> bool| standing.blocks.iter().any(|one| wanted(one.reason));
    if has(is_a_bar) {
        return Word::Barred;
    }
    if has(|reason| reason == BlockReason::Erased) {
        return Word::Erased;
    }
    if has(is_their_own_no) {
        return Word::Left;
    }
    Word::Free
}

/// What they cannot take back themselves.
const fn is_a_bar(reason: BlockReason) -> bool {
    matches!(
        reason,
        BlockReason::HardBounce | BlockReason::Complaint | BlockReason::Legal | BlockReason::Manual
    )
}

const fn is_their_own_no(reason: BlockReason) -> bool {
    matches!(
        reason,
        BlockReason::UnsubscribeAll | BlockReason::NotThisProduct | BlockReason::NotThisAudience
    )
}

#[cfg(test)]
mod tests;
