// SPDX-License-Identifier: Apache-2.0
//! What happens to people when a workspace is exported, erased or moved.

mod about_one;

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::TableName;
use ever_pinler_db::{DbErr, Txn, erase_rows, move_rows};
use ever_pinler_module_api::{DataPlan, ExportSink, ModuleContext, Personal, PlanError};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Alias, ExprTrait as _, Func, Order, Query, SelectStatement};
use sea_orm::{QuerySelect as _, QueryTrait as _};
use serde_json::Value;

use crate::known;
use crate::same::nightly;
use crate::tables::kinds::Subject;
use crate::tables::{
    COMPANIES, COMPARES, DUPLICATES, FACTS, FIELDS, MERGES, NIGHTS, NOTES, PERSONS, POSITIONS,
    RELATIONS, SETTINGS, SOURCES, TAGGED, TAGS, about_any_of, company, declared, duplicate, fact,
    merge, merges_of, note, pairs_of, person, position, relation, source, tagged,
};

/// How many rows are in one page of an export.
const PAGE: u64 = 500;

pub(crate) struct PeoplePlan;

#[async_trait]
impl DataPlan for PeoplePlan {
    fn tables(&self) -> Vec<TableName> {
        declared().into_iter().map(|table| table.name).collect()
    }

    async fn export(
        &self,
        _: &ModuleContext,
        txn: &Txn,
        workspace: WorkspaceId,
        sink: &mut dyn ExportSink,
    ) -> Result<(), PlanError> {
        known::export(txn, workspace, sink).await?;
        for (table, order) in ORDERED {
            for page in 0.. {
                let rows = page_by(txn, &table, workspace, order, page).await?;
                if rows.is_empty() {
                    break;
                }
                for row in rows {
                    sink.row(&table, row).await?;
                }
            }
        }
        Ok(())
    }

    /// The people go before the ids they refer to.
    async fn erase(
        &self,
        _: &ModuleContext,
        txn: &Txn,
        workspace: WorkspaceId,
    ) -> Result<(), PlanError> {
        for table in [
            NIGHTS, COMPARES, MERGES, DUPLICATES, RELATIONS, POSITIONS, FACTS, NOTES, FIELDS,
            TAGGED, TAGS, SETTINGS, SOURCES, PERSONS, COMPANIES,
        ] {
            erase_rows(txn, &table, workspace).await?;
        }
        Ok(known::erase(txn, workspace).await?)
    }

    async fn relocate(
        &self,
        cx: &ModuleContext,
        txn: &Txn,
        from: WorkspaceId,
        to: WorkspaceId,
    ) -> Result<(), PlanError> {
        leave_examples(txn, from).await?;
        known::relocate(cx, txn, from, to).await?;
        // Who has a tag goes with the tag, and who worked at a company with the company.
        for table in [
            SOURCES, SETTINGS, TAGS, FIELDS, NOTES, FACTS, COMPANIES, RELATIONS, DUPLICATES,
            MERGES, COMPARES,
        ] {
            move_rows(txn, &table, from, to).await?;
        }
        Ok(nightly::relocate(txn, from, to).await?)
    }

    fn personal(&self) -> Personal {
        Personal::Held(Arc::new(Self))
    }
}

/// The tables of a project in the order they leave, each with the columns that say where a page ends. Somebody has a row
/// in every project that knows them, so it takes more than their id.
const ORDERED: [(TableName, &[&str]); 15] = [
    (COMPANIES, &["id"]),
    (PERSONS, &["project_id", "contact_id"]),
    (SOURCES, &["id"]),
    (SETTINGS, &["project_id"]),
    (TAGS, &["id"]),
    (TAGGED, &["tag_id", "subject", "subject_id"]),
    (FIELDS, &["project_id", "key"]),
    (NOTES, &["id"]),
    (FACTS, &["id"]),
    (POSITIONS, &["id"]),
    (RELATIONS, &["id"]),
    (DUPLICATES, &["id"]),
    (MERGES, &["id"]),
    (COMPARES, &["project_id"]),
    (NIGHTS, &["workspace_id"]),
];

async fn page_by(
    txn: &Txn,
    table: &TableName,
    workspace: WorkspaceId,
    order: &'static [&'static str],
    page: u64,
) -> Result<Vec<Value>, DbErr> {
    let mut rows = Query::select();
    rows.expr_as(Func::cust("to_jsonb").arg(Expr::col("one")), "one")
        .from_as(Alias::new(table.as_str()), "one")
        .and_where(Expr::col("workspace_id").eq(workspace.uuid()))
        .limit(PAGE)
        .offset(page * PAGE);
    for column in order {
        rows.order_by(*column, Order::Asc);
    }
    let rows = txn.conn().query_all(&rows).await?;
    rows.iter().map(|row| row.try_get("", "one")).collect()
}

/// The made-up people and companies of a first project stay behind. Whoever moves in has seen how they look.
async fn leave_examples(txn: &Txn, workspace: WorkspaceId) -> Result<(), DbErr> {
    let of_people = person::Column::WorkspaceId
        .eq(workspace.uuid())
        .and(person::Column::Example.eq(true));
    let people = person::Entity::find()
        .select_only()
        .column(person::Column::ContactId)
        .filter(of_people.clone())
        .into_query();
    leave_all_about(txn, workspace, Subject::Person, people.clone()).await?;
    position::Entity::delete_many()
        .filter(position::Column::WorkspaceId.eq(workspace.uuid()))
        .filter(position::Column::ContactId.in_subquery(people.clone()))
        .exec(txn.conn())
        .await?;
    relation::Entity::delete_many()
        .filter(relation::Column::WorkspaceId.eq(workspace.uuid()))
        .filter(about_any_of(people))
        .exec(txn.conn())
        .await?;
    person::Entity::delete_many()
        .filter(of_people)
        .exec(txn.conn())
        .await?;
    let of_companies = company::Column::WorkspaceId
        .eq(workspace.uuid())
        .and(company::Column::Example.eq(true));
    let companies = company::Entity::find()
        .select_only()
        .column(company::Column::Id)
        .filter(of_companies.clone())
        .into_query();
    leave_all_about(txn, workspace, Subject::Company, companies.clone()).await?;
    // Nobody works at one of them who is not made up. If somebody does, they stay without it.
    person::Entity::update_many()
        .col_expr(person::Column::CompanyId, Expr::value(None::<Uuid>))
        .filter(person::Column::WorkspaceId.eq(workspace.uuid()))
        .filter(person::Column::CompanyId.in_subquery(companies.clone()))
        .exec(txn.conn())
        .await?;
    company::Entity::update_many()
        .col_expr(company::Column::BelongsTo, Expr::value(None::<Uuid>))
        .filter(company::Column::WorkspaceId.eq(workspace.uuid()))
        .filter(company::Column::BelongsTo.in_subquery(companies))
        .exec(txn.conn())
        .await?;
    company::Entity::delete_many()
        .filter(of_companies)
        .exec(txn.conn())
        .await?;
    Ok(())
}

/// Removes where these people or companies come from, their tags, and what is known and written about them.
async fn leave_all_about(
    txn: &Txn,
    workspace: WorkspaceId,
    subject: Subject,
    ids: SelectStatement,
) -> Result<(), DbErr> {
    source::Entity::delete_many()
        .filter(source::Column::WorkspaceId.eq(workspace.uuid()))
        .filter(source::Column::Subject.eq(subject))
        .filter(source::Column::SubjectId.in_subquery(ids.clone()))
        .exec(txn.conn())
        .await?;
    tagged::Entity::delete_many()
        .filter(tagged::Column::WorkspaceId.eq(workspace.uuid()))
        .filter(tagged::Column::Subject.eq(subject))
        .filter(tagged::Column::SubjectId.in_subquery(ids.clone()))
        .exec(txn.conn())
        .await?;
    note::Entity::delete_many()
        .filter(note::Column::WorkspaceId.eq(workspace.uuid()))
        .filter(note::Column::Subject.eq(subject))
        .filter(note::Column::SubjectId.in_subquery(ids.clone()))
        .exec(txn.conn())
        .await?;
    fact::Entity::delete_many()
        .filter(fact::Column::WorkspaceId.eq(workspace.uuid()))
        .filter(fact::Column::Subject.eq(subject))
        .filter(fact::Column::SubjectId.in_subquery(ids.clone()))
        .exec(txn.conn())
        .await?;
    duplicate::Entity::delete_many()
        .filter(duplicate::Column::WorkspaceId.eq(workspace.uuid()))
        .filter(pairs_of(subject, ids.clone()))
        .exec(txn.conn())
        .await?;
    merge::Entity::delete_many()
        .filter(merge::Column::WorkspaceId.eq(workspace.uuid()))
        .filter(merges_of(subject, ids))
        .exec(txn.conn())
        .await?;
    Ok(())
}
