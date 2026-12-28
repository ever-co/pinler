// SPDX-License-Identifier: Apache-2.0
//! `subscribers.audience@1`: the audiences of a project, and everybody who gets their mail.

use std::collections::BTreeMap;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::ContactId;
use ever_pinler_core::problem::Problem;
use ever_pinler_module_api::ModuleContext;
use ever_pinler_subscribers_api::{
    AskRecipients, Audience, AudienceId, ListAudiences, MembershipId, RecipientPage,
    SubscriberAudiences, at_most_500,
};
use sea_orm::entity::prelude::*;
use sea_orm::{QueryOrder as _, QuerySelect as _};

use super::consent::proof;
use crate::persons;
use crate::tables::audience;
use crate::tables::kinds::StoredState;
use crate::tables::membership::{self, Column as C, Model};
use crate::work::{Halt, Work, begin};
use crate::{audiences, members};

pub(crate) struct AudiencesService(pub(crate) ModuleContext);

#[async_trait]
impl SubscriberAudiences for AudiencesService {
    async fn list(&self, call: &Call, wanted: ListAudiences) -> Answer<Vec<Audience>> {
        let txn = begin(&self.0, call).await?;
        let work = Work::new(&self.0, &txn, call);
        let listed = Halt::answer(list(&work, wanted).await)?;
        // Nothing refuses this question.
        Ok(listed.unwrap_or_default())
    }

    async fn recipients(
        &self,
        call: &Call,
        asked: AskRecipients,
    ) -> Answer<Result<RecipientPage, Problem>> {
        at_most_500(usize::from(asked.limit))?;
        let txn = begin(&self.0, call).await?;
        let work = Work::new(&self.0, &txn, call);
        Halt::answer(recipients(&work, asked).await)
    }
}

async fn list(work: &Work<'_>, wanted: ListAudiences) -> Result<Vec<Audience>, Halt> {
    let mut rows = audiences::of_project(work, wanted.project).await?;
    rows.sort_by_cached_key(|row| (row.name.to_lowercase(), row.id));
    let counts = subscribed(work, rows.iter().map(|row| row.id)).await?;
    let told = |row: audience::Model| Audience {
        subscribed: counts.get(&row.id).copied().unwrap_or_default(),
        id: AudienceId(row.id),
        name: row.name,
        purpose: row.purpose.into(),
        open: row.closed_at.is_none(),
    };
    Ok(rows.into_iter().map(told).collect())
}

/// How many are subscribed to each of these audiences.
async fn subscribed(
    work: &Work<'_>,
    audiences: impl IntoIterator<Item = Uuid>,
) -> Result<BTreeMap<Uuid, u64>, Halt> {
    let counted: Vec<(Uuid, i64)> = membership::Entity::find()
        .select_only()
        .column(C::AudienceId)
        .column_as(C::Id.count(), "count")
        .filter(members::here(work))
        .filter(C::AudienceId.is_in(audiences))
        .filter(C::State.eq(StoredState::Subscribed))
        .group_by(C::AudienceId)
        .into_tuple()
        .all(work.txn.conn())
        .await?;
    let counted = counted.into_iter();
    let counted = counted.map(|(id, count)| (id, u64::try_from(count).unwrap_or_default()));
    Ok(counted.collect())
}

/// One page of the people who get the mail. Somebody with two memberships comes with the one that counts, so a page can hold
/// fewer people than asked, and still say where the next one begins.
async fn recipients(work: &Work<'_>, asked: AskRecipients) -> Result<RecipientPage, Halt> {
    let audience = audiences::one(work, asked.project, asked.audience).await?;
    let limit = usize::from(asked.limit.max(1));
    let (rows, has_more) = page(work, audience.id, asked.after, limit).await?;
    let next = rows.last().filter(|_| has_more);
    let next = next.map(|row| MembershipId(row.id));
    let contacts: Vec<ContactId> = rows.iter().map(|row| ContactId(row.contact_id)).collect();
    let people = persons::behind(work, asked.project, &contacts).await?;
    let all = members::read(work, audience.id, &people).await?;
    let proofs = rows.iter().zip(&people).filter_map(|(row, person)| {
        let proof = proof(asked.project, person.id, person, &all).ok()?;
        (proof.membership().uuid() == row.id).then_some(proof)
    });
    Ok(RecipientPage {
        proofs: proofs.collect(),
        next,
    })
}

/// The next subscribed memberships in the order people joined, and whether there are more.
async fn page(
    work: &Work<'_>,
    audience: Uuid,
    after: Option<MembershipId>,
    limit: usize,
) -> Result<(Vec<Model>, bool), Halt> {
    let mut wanted = members::here(work)
        .add(C::AudienceId.eq(audience))
        .add(C::State.eq(StoredState::Subscribed));
    if let Some(after) = after {
        wanted = wanted.add(C::Id.gt(after.uuid()));
    }
    let one_more = u64::try_from(limit + 1).unwrap_or(u64::MAX);
    let mut rows = membership::Entity::find()
        .filter(wanted)
        .order_by_asc(C::Id)
        .limit(one_more)
        .all(work.txn.conn())
        .await?;
    let has_more = rows.len() > limit;
    rows.truncate(limit);
    Ok((rows, has_more))
}
