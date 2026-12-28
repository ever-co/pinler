// SPDX-License-Identifier: Apache-2.0
//! `subscribers.consent@1`: who may get the mail of an audience.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::ContactId;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_subscribers_api::{
    AskProofs, ConsentProof, MayGet, Membership, NoConsent, ProofFor, StillHold, SubscriberConsent,
    Withdraw, at_most_500,
};
use sea_orm::entity::prelude::*;

use crate::leave::{Leaving, leave};
use crate::persons::{self, Person};
use crate::tables::membership::{self, Model};
use crate::work::{Halt, Work, begin};
use crate::{audiences, members};

pub(crate) struct ConsentService(pub(crate) ModuleContext);

#[async_trait]
impl SubscriberConsent for ConsentService {
    async fn proofs(
        &self,
        call: &Call,
        asked: AskProofs,
    ) -> Answer<Result<Vec<ProofFor>, Problem>> {
        at_most_500(asked.contacts.len())?;
        let txn = begin(&self.0, call).await?;
        let work = Work::new(&self.0, &txn, call);
        Halt::answer(proofs(&work, asked).await)
    }

    async fn still_holds(&self, call: &Call, held: StillHold) -> Answer<Vec<Option<NoConsent>>> {
        at_most_500(held.proofs.len())?;
        let txn = begin(&self.0, call).await?;
        let work = Work::new(&self.0, &txn, call);
        let answered = Halt::answer(still_hold(&work, &held.proofs).await)?;
        // Nothing refuses this question. If something did, no proof would hold.
        let nobody = |_| vec![Some(NoConsent::NotOnList); held.proofs.len()];
        Ok(answered.unwrap_or_else(nobody))
    }

    async fn withdraw(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        withdraw: Withdraw,
    ) -> Answer<Result<Membership, Problem>> {
        let work = Work::of_caller(&self.0, call, transaction)?;
        let leaving = Leaving {
            at: withdraw.at,
            how: withdraw.how,
            visit: withdraw.visit.unwrap_or_default(),
            reason: withdraw.reason,
            actor: &withdraw.actor,
        };
        let left = leave(&work, withdraw.membership.uuid(), &leaving).await;
        let left = left.map(|row| members::told(&row, ContactId(row.contact_id)));
        Halt::answer(left)
    }
}

async fn proofs(work: &Work<'_>, asked: AskProofs) -> Result<Vec<ProofFor>, Halt> {
    let audience = audiences::one(work, asked.project, asked.audience).await?;
    let people = persons::behind(work, asked.project, &asked.contacts).await?;
    let rows = members::read(work, audience.id, &people).await?;
    let one = |(contact, person): (&ContactId, &Person)| {
        let proof = proof(asked.project, *contact, person, &rows);
        ProofFor {
            contact: *contact,
            answer: proof.map_or_else(MayGet::No, MayGet::Yes),
        }
    };
    Ok(asked.contacts.iter().zip(&people).map(one).collect())
}

/// The proof for somebody under the id a caller knows them by. `rows` can hold the memberships of other people too.
pub(super) fn proof(
    project: ProjectId,
    contact: ContactId,
    person: &Person,
    rows: &[Model],
) -> Result<ConsentProof, NoConsent> {
    let theirs = rows.iter().filter(|row| person.is(row.contact_id));
    let row = members::counting(theirs).ok_or(NoConsent::NotOnList)?;
    ConsentProof::issue(project, &members::told(row, contact))
}

/// For each proof nothing while it holds, or why it does no more.
async fn still_hold(
    work: &Work<'_>,
    proofs: &[ConsentProof],
) -> Result<Vec<Option<NoConsent>>, Halt> {
    let people = holders(work, proofs).await?;
    let made_with = named(work, proofs).await?;
    let mut rows: BTreeMap<Uuid, Vec<Model>> = BTreeMap::new();
    for proof in proofs {
        let audience = proof.audience().uuid();
        if let Entry::Vacant(not_read) = rows.entry(audience) {
            not_read.insert(members::read(work, audience, &people).await?);
        }
    }
    let answers = proofs.iter().zip(&people).map(|(proof, person)| {
        let is_theirs = made_with
            .get(&proof.membership().uuid())
            .is_some_and(|row| is_about(proof, person, row));
        if !is_theirs {
            return Some(NoConsent::NotOnList);
        }
        let rows = rows.get(&proof.audience().uuid());
        let rows = rows.map_or(&[][..], Vec::as_slice);
        self::proof(proof.project(), proof.contact(), person, rows).err()
    });
    Ok(answers.collect())
}

/// Whether the membership a proof names is one of this person, in the audience and the project it names.
fn is_about(proof: &ConsentProof, person: &Person, row: &Model) -> bool {
    let named = (proof.project().uuid(), proof.audience().uuid());
    named == (row.project_id, row.audience_id) && person.is(row.contact_id)
}

/// Who holds each of the proofs, in their order. They can be of several projects.
async fn holders(work: &Work<'_>, proofs: &[ConsentProof]) -> Result<Vec<Person>, Halt> {
    let mut asked: BTreeMap<ProjectId, Vec<ContactId>> = BTreeMap::new();
    for proof in proofs {
        asked
            .entry(proof.project())
            .or_default()
            .push(proof.contact());
    }
    let mut found: BTreeMap<(ProjectId, ContactId), Person> = BTreeMap::new();
    for (project, contacts) in asked {
        let people = persons::behind(work, project, &contacts).await?;
        let people = contacts.into_iter().zip(people);
        found.extend(people.map(|(contact, person)| ((project, contact), person)));
    }
    let holder = |proof: &ConsentProof| {
        let known = found.get(&(proof.project(), proof.contact())).cloned();
        known.unwrap_or_else(|| Person::alone(proof.contact()))
    };
    Ok(proofs.iter().map(holder).collect())
}

/// The memberships the proofs were made with, by their id.
async fn named(work: &Work<'_>, proofs: &[ConsentProof]) -> Result<BTreeMap<Uuid, Model>, Halt> {
    let ids = proofs.iter().map(|proof| proof.membership().uuid());
    let rows = membership::Entity::find()
        .filter(members::here(work).add(membership::Column::Id.is_in(ids)))
        .all(work.txn.conn())
        .await?;
    Ok(rows.into_iter().map(|row| (row.id, row)).collect())
}
