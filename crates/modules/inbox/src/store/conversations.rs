// SPDX-License-Identifier: Apache-2.0
//! The conversations. Whoever changes one holds it first, so two changes of one conversation come one after the other.

use std::cmp::Reverse;
use std::collections::HashMap;

use ever_pinler_core::id::{ContactId, PersonId};
use ever_pinler_core::record::RecordRef;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_inbox_api::{
    Conversation, ConversationId, LastWord, MAX_OF_A_RECORD, ThreadMessageId,
};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::ProjectId;
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::OnConflict;
use sea_orm::{Condition, QueryOrder as _, QuerySelect as _};
use time::OffsetDateTime;

use super::{messages, record, workspace};
use crate::persons::Somebody;
use crate::tables::conversation;
use crate::tables::conversation::Column as C;
use crate::tables::kinds::{ConversationKind, ConversationState};
use crate::tables::words::Words;

/// Where a conversation belongs. There is one for each project, person and record.
#[derive(Debug, Clone)]
pub(crate) struct Place {
    pub(crate) project: ProjectId,
    pub(crate) contact: ContactId,
    pub(crate) record: RecordRef,
}

/// How a conversation begins.
#[derive(Debug, Clone)]
pub(crate) struct Beginning {
    pub(crate) place: Place,
    pub(crate) kind: ConversationKind,
    pub(crate) title: Words,
    pub(crate) at: OffsetDateTime,
}

fn about(record: &RecordRef) -> Condition {
    Condition::all()
        .add(C::RecordId.eq(record.id))
        .add(C::RecordKind.eq(record.kind.as_str()))
        .add(C::RecordModule.eq(record.module.as_str()))
}

/// Holds one conversation until the transaction ends.
async fn hold_the_one(
    txn: &TenantTxn,
    which: Condition,
) -> Result<Option<conversation::Model>, DbErr> {
    let held = conversation::Entity::update_many()
        .col_expr(C::Turn, Expr::col(C::Turn))
        .filter(C::WorkspaceId.eq(workspace(txn)))
        .filter(which)
        .exec_with_returning(txn.conn())
        .await?;
    Ok(held.into_iter().next())
}

/// Holds the conversation with this id in this project.
pub(crate) async fn hold(
    txn: &TenantTxn,
    project: ProjectId,
    id: ConversationId,
) -> Result<Option<conversation::Model>, DbErr> {
    let which = Condition::all()
        .add(C::ProjectId.eq(project.uuid()))
        .add(C::Id.eq(id.uuid()));
    hold_the_one(txn, which).await
}

/// Holds the conversation at this place, if there is one.
pub(crate) async fn hold_at(
    txn: &TenantTxn,
    place: &Place,
) -> Result<Option<conversation::Model>, DbErr> {
    let which = about(&place.record)
        .add(C::ProjectId.eq(place.project.uuid()))
        .add(C::ContactId.eq(place.contact.uuid()));
    hold_the_one(txn, which).await
}

/// Holds the conversation at this place, and begins it when there is none.
pub(crate) async fn hold_or_begin(
    cx: &ModuleContext,
    txn: &TenantTxn,
    beginning: Beginning,
) -> Result<conversation::Model, DbErr> {
    let place = beginning.place;
    if let Some(held) = hold_at(txn, &place).await? {
        return Ok(held);
    }
    let row = conversation::ActiveModel {
        workspace_id: Set(workspace(txn)),
        id: Set(cx.ids().next()),
        project_id: Set(place.project.uuid()),
        contact_id: Set(place.contact.uuid()),
        record_module: Set(place.record.module.to_string()),
        record_kind: Set(place.record.kind.to_string()),
        record_id: Set(place.record.id),
        kind: Set(beginning.kind),
        title: Set(beginning.title),
        state: Set(ConversationState::Theirs),
        later_until: Set(None),
        given_to: Set(None),
        waits_since: Set(None),
        away_until: Set(None),
        last_at: Set(beginning.at),
        last_word_id: Set(None),
        turn: Set(1),
        created_at: Set(cx.now()),
        flooded_at: Set(None),
    };
    // Of two that begin it at once the second waits for the first here, and then goes on in its conversation.
    conversation::Entity::insert(row)
        .on_conflict(OnConflict::new().do_nothing().to_owned())
        .exec_without_returning(txn.conn())
        .await?;
    let gone = || DbErr::RecordNotFound("the conversation that was just begun".to_owned());
    hold_at(txn, &place).await?.ok_or_else(gone)
}

/// These conversations in any order, of one project or of all.
pub(crate) async fn by_ids(
    txn: &TenantTxn,
    project: Option<ProjectId>,
    ids: impl IntoIterator<Item = Uuid>,
) -> Result<Vec<conversation::Model>, DbErr> {
    let of_project = project.map(|project| C::ProjectId.eq(project.uuid()));
    conversation::Entity::find()
        .filter(C::WorkspaceId.eq(workspace(txn)))
        .filter(C::Id.is_in(ids))
        .filter(Condition::all().add_option(of_project))
        .all(txn.conn())
        .await
}

/// The conversations about a record, the newest message first.
pub(crate) async fn about_record(
    txn: &TenantTxn,
    project: ProjectId,
    record: &RecordRef,
) -> Result<Vec<conversation::Model>, DbErr> {
    conversation::Entity::find()
        .filter(C::WorkspaceId.eq(workspace(txn)))
        .filter(C::ProjectId.eq(project.uuid()))
        .filter(about(record))
        .order_by_desc(C::LastAt)
        .order_by_asc(C::Id)
        .limit(u64::try_from(MAX_OF_A_RECORD).unwrap_or(u64::MAX))
        .all(txn.conn())
        .await
}

/// How many conversations of one person are looked at to find the one they go on in.
const LOOKED_AT: u64 = 200;

/// The conversation somebody goes on in when they name no mail: of those that are not done and not older than this, the one
/// in which we wrote last. What they wrote elsewhere since then says nothing about which mail they have before them.
pub(crate) async fn newest_open(
    txn: &TenantTxn,
    who: &Somebody,
    since: OffsetDateTime,
) -> Result<Option<conversation::Model>, DbErr> {
    let open = conversation::Entity::find()
        .filter(C::WorkspaceId.eq(workspace(txn)))
        .filter(C::ProjectId.eq(who.project.uuid()))
        .filter(C::ContactId.is_in(who.ids.iter().map(|id| id.uuid())))
        .filter(C::State.ne(ConversationState::Done))
        .filter(C::LastAt.gte(since))
        .order_by_desc(C::LastAt)
        .order_by_asc(C::Id)
        .limit(LOOKED_AT)
        .all(txn.conn())
        .await?;
    let ours = messages::last_ours(txn, open.iter().map(|one| one.id)).await?;
    let open = open.into_iter();
    Ok(open.max_by_key(|one| (ours.get(&one.id).copied(), one.last_at, Reverse(one.id))))
}

/// The conversations as other parts see them, in the same order.
pub(crate) async fn whole(
    txn: &TenantTxn,
    rows: Vec<conversation::Model>,
) -> Result<Vec<Conversation>, DbErr> {
    let words = rows.iter().filter_map(|row| row.last_word_id);
    let words = messages::by_ids(txn, words).await?;
    let words: HashMap<Uuid, LastWord> = words
        .into_iter()
        .map(|word| {
            let last = LastWord {
                message: ThreadMessageId(word.id),
                at: word.happened_at,
                sorted: messages::sorted(&word),
            };
            (word.id, last)
        })
        .collect();
    let of = |row: &conversation::Model| {
        let id = row.last_word_id?;
        words.get(&id).cloned()
    };
    let rows = rows.into_iter();
    rows.map(|row| one(of(&row), row)).collect()
}

/// One conversation as other parts see it.
pub(crate) async fn whole_one(
    txn: &TenantTxn,
    row: conversation::Model,
) -> Result<Conversation, DbErr> {
    let found = whole(txn, vec![row]).await?.pop();
    found.ok_or_else(|| DbErr::RecordNotFound("the conversation that was just read".to_owned()))
}

fn one(last_word: Option<LastWord>, row: conversation::Model) -> Result<Conversation, DbErr> {
    Ok(Conversation {
        id: ConversationId(row.id),
        project: ProjectId(row.project_id),
        contact: ContactId(row.contact_id),
        record: record(&row.record_module, &row.record_kind, row.record_id)?,
        kind: row.kind.into(),
        title: row.title.0,
        state: row.state.into(),
        given_to: row.given_to.map(PersonId),
        waits_since: row.waits_since,
        away_until: row.away_until,
        last_at: row.last_at,
        last_word,
    })
}
