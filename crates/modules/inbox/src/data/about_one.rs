// SPDX-License-Identifier: Apache-2.0
//! What the inbox holds about one person: their conversations with everything in them, what they wrote in the conversation
//! of somebody else, and the records of other parts that show here for them.

use ever_pinler_core::async_trait;
use ever_pinler_core::name::TableName;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_module_api::{
    Erasing, ExportSink, ModuleContext, OnePerson, PersonPlan, PlanError,
};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Func, Query, SelectStatement};
use sea_orm::{Condition, QueryOrder as _, QuerySelect as _, QueryTrait as _, Select};

use super::InboxPlan;
use crate::store::workspace;
use crate::tables::kinds::ConversationState;
use crate::tables::{
    CONVERSATIONS, ELSEWHERE, MESSAGES, SORTINGS, TEXTS, conversation, elsewhere, message, sorting,
    text,
};

/// How many messages go in one step, and how many leave in one page.
const PAGE: u64 = 200;

/// The columns that say nothing to anybody: digests, and what a service calls a mail.
const NOT_GIVEN_OUT: [&str; 3] = ["number_hash", "key", "key_content"];

#[async_trait]
impl PersonPlan for InboxPlan {
    async fn export_person(
        &self,
        _: &ModuleContext,
        txn: &TenantTxn,
        person: &OnePerson,
        sink: &mut dyn ExportSink,
    ) -> Result<(), PlanError> {
        let conversations = conversations_with(txn, person).into_query();
        give_out(txn, &CONVERSATIONS, conversations, sink).await?;
        let mut after: Option<Uuid> = None;
        loop {
            let next = after.map(|last| message::Column::Id.gt(last));
            let next = Condition::all().add_option(next);
            let ids = a_page(txn, messages_about(txn, person).filter(next)).await?;
            let Some(last) = ids.last() else {
                break;
            };
            after = Some(*last);
            for (table, rows) in with_ids(txn, &ids) {
                give_out(txn, &table, rows, sink).await?;
            }
        }
        let elsewhere = elsewhere_about(txn, person).into_query();
        give_out(txn, &ELSEWHERE, elsewhere, sink).await
    }

    /// A page of messages in a step, the conversations when they are empty. What a message says goes before the message.
    async fn erase_person(
        &self,
        _: &ModuleContext,
        txn: &TenantTxn,
        person: &OnePerson,
    ) -> Result<Erasing, PlanError> {
        let of_theirs = messages_with(txn, person);
        if erase_messages(txn, of_theirs).await? || forget_words(txn, person).await? {
            return Ok(Erasing::More);
        }
        erase_conversations(txn, person).await?;
        elsewhere::Entity::delete_many()
            .filter(elsewhere_is_about(txn, person))
            .exec(txn.conn())
            .await?;
        Ok(Erasing::Done)
    }
}

fn ids_of(person: &OnePerson) -> Vec<Uuid> {
    person.ids.iter().map(|id| id.uuid()).collect()
}

/// The conversations with this person. One that began before they came back can hold what was written since.
fn conversations_with(txn: &TenantTxn, person: &OnePerson) -> Select<conversation::Entity> {
    use conversation::Column as C;
    let project = person
        .project
        .map(|project| C::ProjectId.eq(project.uuid()));
    let before = person.before.map(|moment| C::CreatedAt.lt(moment));
    conversation::Entity::find()
        .filter(C::WorkspaceId.eq(workspace(txn)))
        .filter(C::ContactId.is_in(ids_of(person)))
        .filter(Condition::all().add_option(project).add_option(before))
}

/// What came or went here before the person came back, in any project the order names.
fn in_question(txn: &TenantTxn, person: &OnePerson) -> Condition {
    use message::Column as C;
    let project = person
        .project
        .map(|project| C::ProjectId.eq(project.uuid()));
    let before = person.before.map(|moment| C::TakenAt.lt(moment));
    Condition::all()
        .add(C::WorkspaceId.eq(workspace(txn)))
        .add_option(project)
        .add_option(before)
}

/// That a message is in a conversation with this person, whoever wrote it.
fn is_with(txn: &TenantTxn, person: &OnePerson) -> Expr {
    let theirs = conversations_with(txn, person)
        .select_only()
        .column(conversation::Column::Id);
    message::Column::ConversationId.in_subquery(theirs.into_query())
}

fn messages_with(txn: &TenantTxn, person: &OnePerson) -> Select<message::Entity> {
    message::Entity::find()
        .filter(in_question(txn, person))
        .filter(is_with(txn, person))
}

/// Those, and what the person wrote in the conversation of somebody else.
fn messages_about(txn: &TenantTxn, person: &OnePerson) -> Select<message::Entity> {
    let theirs = Condition::any()
        .add(is_with(txn, person))
        .add(message::Column::WriterId.is_in(ids_of(person)));
    message::Entity::find()
        .filter(in_question(txn, person))
        .filter(theirs)
}

/// The rows about these messages, by table.
fn with_ids(txn: &TenantTxn, ids: &[Uuid]) -> [(TableName, SelectStatement); 3] {
    macro_rules! here {
        ($table:ident, $column:ident) => {
            $table::Entity::find()
                .filter($table::Column::WorkspaceId.eq(workspace(txn)))
                .filter($table::Column::$column.is_in(ids.to_vec()))
                .order_by_asc($table::Column::$column)
                .into_query()
        };
    }
    [
        (MESSAGES, here!(message, Id)),
        (TEXTS, here!(text, MessageId)),
        (SORTINGS, here!(sorting, MessageId)),
    ]
}

async fn give_out(
    txn: &TenantTxn,
    table: &TableName,
    held: SelectStatement,
    sink: &mut dyn ExportSink,
) -> Result<(), PlanError> {
    let mut rows = Query::select();
    rows.expr_as(Func::cust("to_jsonb").arg(Expr::col("one")), "one")
        .from_subquery(held, "one");
    for row in txn.conn().query_all(&rows).await? {
        let mut row: Json = row.try_get("", "one")?;
        if let Some(row) = row.as_object_mut() {
            row.retain(|column, _| !NOT_GIVEN_OUT.contains(&column.as_str()));
        }
        sink.row(table, row).await?;
    }
    Ok(())
}

/// Erases a page of these messages with everything they say. Whether there was one.
async fn erase_messages(txn: &TenantTxn, messages: Select<message::Entity>) -> Result<bool, DbErr> {
    let ids = a_page(txn, messages).await?;
    if ids.is_empty() {
        return Ok(false);
    }
    let own = workspace(txn);
    text::Entity::delete_many()
        .filter(text::Column::WorkspaceId.eq(own))
        .filter(text::Column::MessageId.is_in(ids.clone()))
        .exec(txn.conn())
        .await?;
    sorting::Entity::delete_many()
        .filter(sorting::Column::WorkspaceId.eq(own))
        .filter(sorting::Column::MessageId.is_in(ids.clone()))
        .exec(txn.conn())
        .await?;
    message::Entity::delete_many()
        .filter(message::Column::WorkspaceId.eq(own))
        .filter(message::Column::Id.is_in(ids))
        .exec(txn.conn())
        .await?;
    Ok(true)
}

/// The ids of the first of these messages, in their order.
async fn a_page(txn: &TenantTxn, messages: Select<message::Entity>) -> Result<Vec<Uuid>, DbErr> {
    messages
        .select_only()
        .column(message::Column::Id)
        .order_by_asc(message::Column::Id)
        .limit(PAGE)
        .into_tuple()
        .all(txn.conn())
        .await
}

/// Takes what this person wrote out of the conversation of somebody else, a page at a time. That an answer came stays, and
/// so does the hash of its number, or a mailbox would bring the mail again. Whether there was one.
async fn forget_words(txn: &TenantTxn, person: &OnePerson) -> Result<bool, DbErr> {
    use message::Column as C;
    let written = message::Entity::find()
        .filter(in_question(txn, person))
        .filter(C::WriterId.is_in(ids_of(person)));
    let ids = a_page(txn, written).await?;
    if ids.is_empty() {
        return Ok(false);
    }
    text::Entity::delete_many()
        .filter(text::Column::WorkspaceId.eq(workspace(txn)))
        .filter(text::Column::MessageId.is_in(ids.clone()))
        .exec(txn.conn())
        .await?;
    message::Entity::update_many()
        .col_expr(C::WriterId, Expr::value(None::<Uuid>))
        .col_expr(C::WrittenFrom, Expr::value(None::<String>))
        .col_expr(C::MailNumber, Expr::value(None::<String>))
        .filter(C::WorkspaceId.eq(workspace(txn)))
        .filter(C::Id.is_in(ids))
        .exec(txn.conn())
        .await?;
    Ok(true)
}

/// Erases the conversations that are empty now. One that holds what was written since the person came back stays, and
/// forgets the word it waited for when that is gone.
async fn erase_conversations(txn: &TenantTxn, person: &OnePerson) -> Result<(), DbErr> {
    use conversation::Column as C;
    let rows: Vec<conversation::Model> = conversations_with(txn, person).all(txn.conn()).await?;
    let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
    if ids.is_empty() {
        return Ok(());
    }
    let of_messages = |column: message::Column| {
        message::Entity::find()
            .select_only()
            .column(column)
            .filter(message::Column::WorkspaceId.eq(workspace(txn)))
            .filter(message::Column::ConversationId.is_in(ids.clone()))
            .into_query()
    };
    conversation::Entity::delete_many()
        .filter(C::WorkspaceId.eq(workspace(txn)))
        .filter(C::Id.is_in(ids.clone()))
        .filter(C::Id.not_in_subquery(of_messages(message::Column::ConversationId)))
        .exec(txn.conn())
        .await?;
    conversation::Entity::update_many()
        .col_expr(C::LastWordId, Expr::value(None::<Uuid>))
        .col_expr(C::WaitsSince, Expr::value(None::<TimeDateTimeWithTimeZone>))
        .col_expr(C::LaterUntil, Expr::value(None::<TimeDateTimeWithTimeZone>))
        .col_expr(C::State, Expr::value(ConversationState::Theirs))
        .filter(C::WorkspaceId.eq(workspace(txn)))
        .filter(C::Id.is_in(ids.clone()))
        .filter(C::LastWordId.not_in_subquery(of_messages(message::Column::Id)))
        .exec(txn.conn())
        .await
        .map(drop)
}

fn elsewhere_is_about(txn: &TenantTxn, person: &OnePerson) -> Condition {
    use elsewhere::Column as C;
    let project = person
        .project
        .map(|project| C::ProjectId.eq(project.uuid()));
    let before = person.before.map(|moment| C::ChangedAt.lt(moment));
    Condition::all()
        .add(C::WorkspaceId.eq(workspace(txn)))
        .add(C::ContactId.is_in(ids_of(person)))
        .add_option(project)
        .add_option(before)
}

fn elsewhere_about(txn: &TenantTxn, person: &OnePerson) -> Select<elsewhere::Entity> {
    elsewhere::Entity::find().filter(elsewhere_is_about(txn, person))
}
