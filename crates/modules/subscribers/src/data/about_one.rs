// SPDX-License-Identifier: Apache-2.0
//! What this module holds about one person: it goes when they are erased, and it is given out when they ask for it.
//!
//! Their memberships go, with the links they would confirm with, and every visit in which they said something. The record of
//! what was said stays, because the database lets nobody change it: that somebody agreed to this text at this moment. It
//! holds the mark of the person, and nobody gets the person out of that.

use ever_pinler_approvals_api::PersonMark;
use ever_pinler_core::actor::Actor;
use ever_pinler_core::async_trait;
use ever_pinler_core::id::ContactId;
use ever_pinler_core::name::TableName;
use ever_pinler_db::TenantTxn;
use ever_pinler_module_api::{
    Erasing, ExportSink, ModuleContext, OnePerson, PersonPlan, PlanError,
};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{ExprTrait as _, Func, Query, SelectStatement};
use sea_orm::{Condition, QuerySelect as _, QueryTrait as _};

use super::SubscribersPlan;
use crate::ID;
use crate::tables::kinds::ConsentKind;
use crate::tables::{
    CONSENT_DETAILS, CONSENT_EVENTS, MEMBERSHIPS, confirm_route, consent_detail, consent_event,
    membership,
};

/// How many visits go in one step.
const STEP: u64 = 500;

#[async_trait]
impl PersonPlan for SubscribersPlan {
    async fn export_person(
        &self,
        _: &ModuleContext,
        txn: &TenantTxn,
        person: &OnePerson,
        sink: &mut dyn ExportSink,
    ) -> Result<(), PlanError> {
        for (table, held) in held_about(txn, person) {
            let mut rows = Query::select();
            rows.expr_as(Func::cust("to_jsonb").arg(Expr::col("one")), "one")
                .from_subquery(held, "one");
            for row in txn.conn().query_all(&rows).await? {
                sink.row(&table, row.try_get("", "one")?).await?;
            }
        }
        Ok(())
    }

    async fn erase_person(
        &self,
        cx: &ModuleContext,
        txn: &TenantTxn,
        person: &OnePerson,
    ) -> Result<Erasing, PlanError> {
        if forget_visits(txn, person).await? == STEP {
            return Ok(Erasing::More);
        }
        forget_memberships(cx, txn, person).await?;
        Ok(Erasing::Done)
    }
}

/// The rows about somebody, by table.
fn held_about(txn: &TenantTxn, one: &OnePerson) -> [(TableName, SelectStatement); 3] {
    let memberships = membership::Entity::find().filter(memberships_of(txn, one));
    let events = consent_event::Entity::find().filter(events_of(txn, one));
    let visits = consent_detail::Entity::find().filter(visits_of(txn, one));
    [
        (MEMBERSHIPS, memberships.into_query()),
        (CONSENT_EVENTS, events.into_query()),
        (CONSENT_DETAILS, visits.into_query()),
    ]
}

/// Whoever signed up or left again after the order said something new, so that membership stays.
fn memberships_of(txn: &TenantTxn, one: &OnePerson) -> Condition {
    use membership::Column as C;
    let is_older = |before| C::CreatedAt.lt(before).and(C::Since.lt(before));
    Condition::all()
        .add(C::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .add(C::ContactId.is_in(one.ids.iter().map(|id| id.uuid())))
        .add_option(one.project.map(|project| C::ProjectId.eq(project.uuid())))
        .add_option(one.before.map(is_older))
}

/// The record knows them by their marks alone.
fn events_of(txn: &TenantTxn, one: &OnePerson) -> Condition {
    use consent_event::Column as C;
    let marks = one.ids.iter().map(|id| PersonMark::of(*id).uuid());
    Condition::all()
        .add(C::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .add(C::Person.is_in(marks))
        .add_option(one.project.map(|project| C::ProjectId.eq(project.uuid())))
        .add_option(one.before.map(|before| C::NotedAt.lt(before)))
}

/// A visit does not say its project and its moment. Its event does.
fn visits_of(txn: &TenantTxn, one: &OnePerson) -> Condition {
    use consent_detail::Column as C;
    let events = consent_event::Entity::find()
        .select_only()
        .column(consent_event::Column::Id)
        .filter(events_of(txn, one))
        .into_query();
    Condition::all()
        .add(C::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .add(C::ContactId.is_in(one.ids.iter().map(|id| id.uuid())))
        .add(C::EventId.in_subquery(events))
}

/// Takes one step of the visits away and answers how many went.
async fn forget_visits(txn: &TenantTxn, one: &OnePerson) -> Result<u64, DbErr> {
    let some = consent_detail::Entity::find()
        .select_only()
        .column(consent_detail::Column::EventId)
        .filter(visits_of(txn, one))
        .limit(STEP)
        .into_query();
    let gone = consent_detail::Entity::delete_many()
        .filter(consent_detail::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(consent_detail::Column::EventId.in_subquery(some))
        .exec(txn.conn())
        .await?;
    Ok(gone.rows_affected)
}

/// Takes the memberships away with their links. The record says at each that it ended here.
async fn forget_memberships(
    cx: &ModuleContext,
    txn: &TenantTxn,
    one: &OnePerson,
) -> Result<(), PlanError> {
    let gone = membership::Entity::delete_many()
        .filter(memberships_of(txn, one))
        .exec_with_returning(txn.conn())
        .await?;
    if gone.is_empty() {
        return Ok(());
    }
    confirm_route::Entity::delete_many()
        .filter(confirm_route::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(confirm_route::Column::MembershipId.is_in(gone.iter().map(|row| row.id)))
        .exec(txn.conn())
        .await?;
    let by = serde_json::to_value(Actor::Module(ID));
    let by = by.map_err(|error| PlanError(error.to_string()))?;
    let ends = gone.into_iter().map(|row| consent_event::ActiveModel {
        workspace_id: Set(row.workspace_id),
        id: Set(cx.ids().next()),
        project_id: Set(row.project_id),
        audience_id: Set(Some(row.audience_id)),
        membership_id: Set(Some(row.id)),
        person: Set(PersonMark::of(ContactId(row.contact_id)).uuid()),
        kind: Set(ConsentKind::Erasure),
        at: Set(cx.now()),
        noted_at: Set(cx.now()),
        actor: Set(by.clone()),
        ..Default::default()
    });
    consent_event::Entity::insert_many(ends)
        .exec_without_returning(txn.conn())
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests;
