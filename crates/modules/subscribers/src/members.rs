// SPDX-License-Identifier: Apache-2.0
//! The memberships of an audience: found, taken, added and changed.
//!
//! Somebody can have several in one audience, one for each id: of a person who was merged into them, or of an address they
//! had. One of them says where they stand.

use ever_pinler_core::id::ContactId;
use ever_pinler_core::language::Language;
use ever_pinler_db::DbErr;
use ever_pinler_subscribers_api::{AudienceId, Membership, MembershipId};
use sea_orm::entity::prelude::*;
use sea_orm::{Condition, ExprTrait as _, IntoActiveModel as _, TryInsertResult};
use time::OffsetDateTime;

use crate::persons::Person;
use crate::tables::kinds::StoredState;
use crate::tables::membership::{self, Column as C, Model};
use crate::work::Work;

/// The rows of this workspace.
pub(crate) fn here(work: &Work<'_>) -> Condition {
    Condition::all().add(C::WorkspaceId.eq(work.workspace()))
}

/// The memberships these people have in an audience, in no order.
pub(crate) async fn read(
    work: &Work<'_>,
    audience: Uuid,
    people: &[Person],
) -> Result<Vec<Model>, DbErr> {
    let ids = people.iter().flat_map(Person::ids);
    let theirs = C::AudienceId.eq(audience).and(C::ContactId.is_in(ids));
    membership::Entity::find()
        .filter(here(work).add(theirs))
        .all(work.txn.conn())
        .await
}

/// Takes the memberships somebody has in an audience for the rest of the transaction, and gives them as they are now.
pub(crate) async fn hold(
    work: &Work<'_>,
    audience: Uuid,
    person: &Person,
) -> Result<Vec<Model>, DbErr> {
    let theirs = C::AudienceId
        .eq(audience)
        .and(C::ContactId.is_in(person.ids()));
    membership::Entity::update_many()
        .col_expr(C::ChangedAt, Expr::col(C::ChangedAt))
        .filter(here(work).add(theirs))
        .exec_with_returning(work.txn.conn())
        .await
}

/// Which of the memberships of one person says where they stand: the newest one that says something. A bounce says something
/// about its address only, and whoever never confirmed said nothing yet. Of a yes and a no of the same moment the no counts.
pub(crate) fn counting<'a>(rows: impl Iterator<Item = &'a Model> + Clone) -> Option<&'a Model> {
    let said = rows.clone().filter(|row| says_something(row.state));
    let said = said.max_by_key(|row| (row.since, row.state != StoredState::Subscribed, row.id));
    let waits = rows.clone().filter(|row| row.state == StoredState::Pending);
    let waits = waits.max_by_key(|row| (row.since, row.id));
    let is_newer = |waits: &&Model| {
        said.is_none_or(|said| said.state != StoredState::Subscribed && waits.since > said.since)
    };
    let newest = || rows.max_by_key(|row| (row.since, row.id));
    waits.filter(is_newer).or(said).or_else(newest)
}

const fn says_something(state: StoredState) -> bool {
    matches!(
        state,
        StoredState::Subscribed
            | StoredState::Unsubscribed
            | StoredState::Complained
            | StoredState::Archived
    )
}

/// Moves somebody to a state since then. In the state they have they stay as they are.
pub(crate) fn moves(row: &mut Model, state: StoredState, at: OffsetDateTime) {
    if row.state == state {
        return;
    }
    row.state_before = Some(row.state);
    row.state = state;
    row.since = at;
    if state == StoredState::Subscribed && row.first_subscribed_at.is_none() {
        row.first_subscribed_at = Some(at);
    }
    if state == StoredState::Unsubscribed {
        row.unsubscribed_at = Some(at);
    }
}

/// Writes a membership that was taken before.
pub(crate) async fn write(work: &Work<'_>, row: Model) -> Result<Model, DbErr> {
    let row = Model {
        changed_at: work.now(),
        ..row
    };
    let row = row.into_active_model().reset_all();
    row.update(work.txn.conn()).await
}

/// Adds a membership, unless somebody else added one for the same person at this moment.
pub(crate) async fn add(work: &Work<'_>, row: Model) -> Result<bool, DbErr> {
    let insert = membership::Entity::insert(row.into_active_model().reset_all());
    let insert = insert.on_conflict_do_nothing();
    let added = insert.exec_without_returning(work.txn.conn()).await?;
    Ok(matches!(added, TryInsertResult::Inserted(1)))
}

/// A membership as another module hears of it, for the id it asked with.
pub(crate) fn told(row: &Model, contact: ContactId) -> Membership {
    let language = row.language.as_ref();
    Membership {
        id: MembershipId(row.id),
        audience: AudienceId(row.audience_id),
        contact,
        state: row.state.into(),
        language: language.and_then(|tag| Language::parse(tag.as_str()).ok()),
        since: row.since,
    }
}

#[cfg(test)]
mod tests;
