// SPDX-License-Identifier: Apache-2.0
//! The tables of a project, as the code asks for them. What a workspace keeps of a person across its projects is in
//! `known.rs`, which nothing else reads.

pub(crate) mod company;
pub(crate) mod compare;
pub(crate) mod duplicate;
pub(crate) mod fact;
pub(crate) mod field;
pub(crate) mod kinds;
pub(crate) mod merge;
pub(crate) mod night;
pub(crate) mod note;
pub(crate) mod person;
pub(crate) mod position;
pub(crate) mod relation;
pub(crate) mod settings;
pub(crate) mod source;
pub(crate) mod tag;
pub(crate) mod tagged;

use std::collections::BTreeSet;

use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::TableName;
use ever_pinler_db::{DbErr, NoPolicy, TableDecl, Txn};
use ever_pinler_projects_api::ProjectId;
use sea_orm::Condition;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Func, SelectStatement};

use crate::known;
use crate::tables::kinds::Subject;

/// What each project knows about people.
pub(crate) const PERSONS: TableName = TableName::from_static("people_persons");
/// The companies of each project.
pub(crate) const COMPANIES: TableName = TableName::from_static("people_companies");
/// Where people and companies come from.
pub(crate) const SOURCES: TableName = TableName::from_static("people_sources");
/// The tags of a project.
pub(crate) const TAGS: TableName = TableName::from_static("people_tags");
/// Who has which tag.
pub(crate) const TAGGED: TableName = TableName::from_static("people_tagged");
/// The fields a project has of its own.
pub(crate) const FIELDS: TableName = TableName::from_static("people_fields");
/// What a project knows about people and companies, each with its source and its day.
pub(crate) const FACTS: TableName = TableName::from_static("people_facts");
/// What people of a project wrote down about somebody.
pub(crate) const NOTES: TableName = TableName::from_static("people_notes");
/// Where people worked before.
pub(crate) const POSITIONS: TableName = TableName::from_static("people_positions");
/// What people look after, and who introduced them.
pub(crate) const RELATIONS: TableName = TableName::from_static("people_relations");
/// Who is there twice.
pub(crate) const DUPLICATES: TableName = TableName::from_static("people_duplicates");
/// Who was made one of two, and what they had before.
pub(crate) const MERGES: TableName = TableName::from_static("people_merges");
/// When a project was compared, and how much there was to compare.
pub(crate) const COMPARES: TableName = TableName::from_static("people_compares");
/// Which workspaces the server asks each night whether anybody changed there.
pub(crate) const NIGHTS: TableName = TableName::from_static("people_nights");
/// How a project keeps people.
pub(crate) const SETTINGS: TableName = TableName::from_static("people_settings");

/// The tables in the order they are made: a table comes after every table it refers to.
pub(crate) fn declared() -> Vec<TableDecl> {
    let across = "It names, for a task of the server that works for every workspace, the workspaces with people.";
    let mut tables = known::declared();
    tables.extend([
        TableDecl::workspace(COMPANIES).entity(company::Entity),
        TableDecl::workspace(PERSONS).entity(person::Entity),
        TableDecl::workspace(SOURCES).entity(source::Entity),
        TableDecl::workspace(SETTINGS).entity(settings::Entity),
        TableDecl::workspace(TAGS).entity(tag::Entity),
        TableDecl::workspace(TAGGED).entity(tagged::Entity),
        TableDecl::workspace(FIELDS).entity(field::Entity),
        TableDecl::workspace(NOTES).entity(note::Entity),
        TableDecl::workspace(FACTS).entity(fact::Entity),
        TableDecl::workspace(POSITIONS).entity(position::Entity),
        TableDecl::workspace(RELATIONS).entity(relation::Entity),
        TableDecl::workspace(DUPLICATES).entity(duplicate::Entity),
        TableDecl::workspace(MERGES).entity(merge::Entity),
        TableDecl::workspace(COMPARES).entity(compare::Entity),
        TableDecl::listed(NIGHTS, NoPolicy::Installation, across).entity(night::Entity),
    ]);
    tables
}

/// What every project of a workspace knows about somebody. Only a move of the workspace may ask this.
pub(crate) async fn everywhere(
    txn: &Txn,
    workspace: WorkspaceId,
    contact: Uuid,
) -> Result<Vec<person::Model>, DbErr> {
    person::Entity::find()
        .filter(person::Column::WorkspaceId.eq(workspace.uuid()))
        .filter(person::Column::ContactId.eq(contact))
        .all(txn.conn())
        .await
}

/// Takes the row an id leads to in a project for the rest of the transaction, and gives it as it is now. Whoever changes
/// somebody takes this row first.
pub(crate) async fn hold(
    txn: &Txn,
    workspace: WorkspaceId,
    project: ProjectId,
    contact: Uuid,
) -> Result<Option<person::Model>, DbErr> {
    use person::Column as C;
    let here = Condition::all()
        .add(C::WorkspaceId.eq(workspace.uuid()))
        .add(C::ProjectId.eq(project.uuid()));
    let leads_to = async || {
        let asked = person::Entity::find().filter(here.clone().add(C::ContactId.eq(contact)));
        let asked = asked.one(txn.conn()).await?;
        Ok::<_, DbErr>(asked.map(|row| row.merged_into.unwrap_or(row.contact_id)))
    };
    loop {
        let Some(id) = leads_to().await? else {
            return Ok(None);
        };
        let held = person::Entity::update_many()
            .col_expr(C::UpdatedAt, Expr::col(C::UpdatedAt))
            .filter(here.clone().add(C::ContactId.eq(id)))
            .exec_with_returning(txn.conn())
            .await?;
        let held = held.into_iter().next();
        // While this waited, they may have been merged into somebody else. Or a merge was taken back, and the id that was
        // asked for belongs to a person of its own again.
        let is_asked = |row: &person::Model| id == contact && row.merged_into.is_none();
        if held.as_ref().is_some_and(is_asked) || leads_to().await? == Some(id) {
            return Ok(held);
        }
    }
}

/// This id, and every other one its person has in the projects of these rows.
pub(crate) async fn ids_of(
    txn: &Txn,
    contact: Uuid,
    rows: &[person::Model],
) -> Result<BTreeSet<Uuid>, DbErr> {
    let mut ids = BTreeSet::from([contact]);
    for row in rows {
        let theirs = person::Entity::find()
            .filter(of_one(row))
            .all(txn.conn())
            .await?;
        ids.extend(theirs.iter().map(|one| one.contact_id));
    }
    Ok(ids)
}

/// Every row of the person this row is about, in its project.
pub(crate) fn of_one(row: &person::Model) -> Condition {
    use person::Column as C;
    let person = row.merged_into.unwrap_or(row.contact_id);
    let theirs = Condition::any()
        .add(C::ContactId.eq(person))
        .add(C::MergedInto.eq(person));
    Condition::all()
        .add(C::WorkspaceId.eq(row.workspace_id))
        .add(C::ProjectId.eq(row.project_id))
        .add(theirs)
}

/// Gives what every project knows about somebody to the id another workspace has for them.
pub(crate) async fn give(
    txn: &Txn,
    from: (WorkspaceId, Uuid),
    to: (WorkspaceId, Uuid),
) -> Result<(), DbErr> {
    use person::Column as C;
    let (own, before) = from;
    let (theirs, after) = to;
    person::Entity::update_many()
        .col_expr(C::WorkspaceId, Expr::value(theirs.uuid()))
        .col_expr(C::ContactId, Expr::value(after))
        .filter(C::WorkspaceId.eq(own.uuid()))
        .filter(C::ContactId.eq(before))
        .exec(txn.conn())
        .await?;
    // Whoever was merged into them is still on one side or already on the other.
    for leads in [C::MergedInto, C::JoinedTo] {
        person::Entity::update_many()
            .col_expr(leads, Expr::value(after))
            .filter(C::WorkspaceId.is_in([own.uuid(), theirs.uuid()]))
            .filter(leads.eq(before))
            .exec(txn.conn())
            .await?;
    }
    source::Entity::update_many()
        .col_expr(source::Column::WorkspaceId, Expr::value(theirs.uuid()))
        .col_expr(source::Column::SubjectId, Expr::value(after))
        .filter(source::Column::WorkspaceId.eq(own.uuid()))
        .filter(source::Column::Subject.eq(Subject::Person))
        .filter(source::Column::SubjectId.eq(before))
        .exec(txn.conn())
        .await?;
    note::Entity::update_many()
        .col_expr(note::Column::WorkspaceId, Expr::value(theirs.uuid()))
        .col_expr(note::Column::SubjectId, Expr::value(after))
        .filter(note::Column::WorkspaceId.eq(own.uuid()))
        .filter(note::Column::Subject.eq(Subject::Person))
        .filter(note::Column::SubjectId.eq(before))
        .exec(txn.conn())
        .await?;
    fact::Entity::update_many()
        .col_expr(fact::Column::WorkspaceId, Expr::value(theirs.uuid()))
        .col_expr(fact::Column::SubjectId, Expr::value(after))
        .filter(fact::Column::WorkspaceId.eq(own.uuid()))
        .filter(fact::Column::Subject.eq(Subject::Person))
        .filter(fact::Column::SubjectId.eq(before))
        .exec(txn.conn())
        .await?;
    relation::Entity::update_many()
        .col_expr(relation::Column::WorkspaceId, Expr::value(theirs.uuid()))
        .col_expr(relation::Column::ContactId, Expr::value(after))
        .filter(relation::Column::WorkspaceId.eq(own.uuid()))
        .filter(relation::Column::ContactId.eq(before))
        .exec(txn.conn())
        .await?;
    // Whoever they introduced is still on one side or already on the other.
    relation::Entity::update_many()
        .col_expr(relation::Column::OtherId, Expr::value(after))
        .filter(relation::Column::WorkspaceId.is_in([own.uuid(), theirs.uuid()]))
        .filter(relation::Column::OtherId.eq(before))
        .exec(txn.conn())
        .await?;
    move_pairs(txn, own, before, after).await?;
    // The merges move to another workspace with their project too.
    for whom in [merge::Column::Stays, merge::Column::Goes] {
        merge::Entity::update_many()
            .col_expr(whom, Expr::value(after))
            .filter(merge::Column::WorkspaceId.eq(own.uuid()))
            .filter(merge::Column::Subject.eq(Subject::Person))
            .filter(whom.eq(before))
            .exec(txn.conn())
            .await?;
    }
    // The companies and the tags themselves still belong to the first workspace. They take these rows along when they move.
    position::Entity::update_many()
        .col_expr(position::Column::ContactId, Expr::value(after))
        .filter(position::Column::WorkspaceId.eq(own.uuid()))
        .filter(position::Column::ContactId.eq(before))
        .exec(txn.conn())
        .await?;
    tagged::Entity::update_many()
        .col_expr(tagged::Column::SubjectId, Expr::value(after))
        .filter(tagged::Column::WorkspaceId.eq(own.uuid()))
        .filter(tagged::Column::Subject.eq(Subject::Person))
        .filter(tagged::Column::SubjectId.eq(before))
        .exec(txn.conn())
        .await?;
    Ok(())
}

/// Gives somebody another id in the pairs they are in. The smaller id stays the first one. The pairs move to another
/// workspace with their project.
async fn move_pairs(
    txn: &Txn,
    workspace: WorkspaceId,
    before: Uuid,
    after: Uuid,
) -> Result<(), DbErr> {
    use duplicate::Column as C;
    for (theirs, beside) in [(C::One, C::Other), (C::Other, C::One)] {
        let both = || [Expr::col(beside), Expr::value(after)];
        duplicate::Entity::update_many()
            .col_expr(C::One, Func::cust("least").args(both()).into())
            .col_expr(C::Other, Func::cust("greatest").args(both()).into())
            .filter(C::WorkspaceId.eq(workspace.uuid()))
            .filter(C::Subject.eq(Subject::Person))
            .filter(theirs.eq(before))
            .exec(txn.conn())
            .await?;
    }
    Ok(())
}

/// Every pair in which one of these people or companies is.
pub(crate) fn pairs_of(subject: Subject, ids: SelectStatement) -> Condition {
    let theirs = Condition::any()
        .add(duplicate::Column::One.in_subquery(ids.clone()))
        .add(duplicate::Column::Other.in_subquery(ids));
    Condition::all()
        .add(duplicate::Column::Subject.eq(subject))
        .add(theirs)
}

/// Every merge of one of these people or companies.
pub(crate) fn merges_of(subject: Subject, ids: SelectStatement) -> Condition {
    let theirs = Condition::any()
        .add(merge::Column::Stays.in_subquery(ids.clone()))
        .add(merge::Column::Goes.in_subquery(ids));
    Condition::all()
        .add(merge::Column::Subject.eq(subject))
        .add(theirs)
}

/// Every relation at one end of which one of these people is.
pub(crate) fn about_any_of(ids: SelectStatement) -> Condition {
    Condition::any()
        .add(relation::Column::ContactId.in_subquery(ids.clone()))
        .add(relation::Column::OtherId.in_subquery(ids))
}

#[cfg(test)]
pub(crate) mod tests;
