// SPDX-License-Identifier: Apache-2.0
//! Somebody wants no more mail of an audience. It holds for every address they have or had in the project.

use ever_pinler_core::actor::Actor;
use ever_pinler_core::id::ContactId;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_subscribers_api::{
    AudienceId, MembershipId, MembershipUnsubscribed, Visit, WithdrawnHow, membership_not_found,
};
use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use crate::persons::{self, Person};
use crate::record::{self, REASON_LENGTH, Said, Traces, words};
use crate::status::{Step, after};
use crate::tables::kinds::ConsentKind;
use crate::tables::membership::{self, Model};
use crate::work::{Halt, Work, kept};
use crate::{audiences, facts, members};

/// The word of somebody who leaves.
#[derive(Debug, Clone)]
pub(crate) struct Leaving<'a> {
    pub(crate) at: OffsetDateTime,
    pub(crate) how: WithdrawnHow,
    pub(crate) visit: Visit,
    pub(crate) reason: Option<String>,
    pub(crate) actor: &'a Actor,
}

/// Takes somebody out of the audience of this membership, and answers it as it is now.
pub(crate) async fn leave(
    work: &Work<'_>,
    membership: Uuid,
    leaving: &Leaving<'_>,
) -> Result<Model, Halt> {
    let asked = membership::Entity::find()
        .filter(members::here(work).add(membership::Column::Id.eq(membership)))
        .one(work.txn.conn())
        .await?;
    let asked = asked.ok_or_else(membership_not_found)?;
    let project = ProjectId(asked.project_id);
    let people = persons::behind(work, project, &[ContactId(asked.contact_id)]).await?;
    let person = people.into_iter().next().ok_or_else(membership_not_found)?;
    let mut now = None;
    for row in members::hold(work, asked.audience_id, &person).await? {
        let row = goes(work, &person, row, leaving).await?;
        if row.id == asked.id {
            now = Some(row);
        }
    }
    now.ok_or_else(|| membership_not_found().into())
}

/// One of their memberships ends, unless it did before or began after they said so.
async fn goes(
    work: &Work<'_>,
    person: &Person,
    mut row: Model,
    leaving: &Leaving<'_>,
) -> Result<Model, Halt> {
    let at = kept(leaving.at);
    let Some(state) = after(row.state, Step::Leaves).filter(|_| row.since <= at) else {
        return Ok(row);
    };
    let project = ProjectId(row.project_id);
    let audience = audiences::one(work, project, AudienceId(row.audience_id)).await?;
    members::moves(&mut row, state, at);
    let reason = leaving.reason.as_deref();
    row.unsubscribe_reason = reason.and_then(|text| words(text, REASON_LENGTH));
    let row = members::write(work, row).await?;
    let said = Said {
        kind: ConsentKind::Unsubscribe,
        contact: person.id,
        member: Some(&row),
        method: leaving.how.into(),
        at,
        actor: leaving.actor,
    };
    let traces = Traces {
        visit: leaving.visit.clone(),
        reason: leaving.reason.clone(),
        ..Traces::default()
    };
    let entry = record::row(work, &audience, &said)?;
    record::note(work, entry, person.id, &traces).await?;
    facts::put(work, person.id, &audience, &row).await?;
    let left = MembershipUnsubscribed {
        membership_id: MembershipId(row.id),
        contact_id: person.id,
        project_id: project,
        audience_id: AudienceId(row.audience_id),
        how: leaving.how,
    };
    work.emit(&left).await?;
    Ok(row)
}
