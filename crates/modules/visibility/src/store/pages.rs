// SPDX-License-Identifier: Apache-2.0
//! The cited pages of a workspace that are due to be read, and what was read of them.

use std::collections::HashMap;

use ever_pinler_core::id::IdGenerator;
use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Expr, ExprTrait as _, IntoCondition as _, OnConflict, Query};
use sea_orm::{Condition, FromQueryResult, JoinType, QueryOrder, QuerySelect, RelationDef};
use time::OffsetDateTime;

use crate::domain::cited_page::Reading;
use crate::tables::answers::{answer, citation, page};
use crate::tables::kinds::ReadState;
use crate::tables::setup::pause;

/// A page to read, of one project.
#[derive(Debug, Clone, PartialEq, Eq, FromQueryResult)]
pub(crate) struct DuePage {
    pub(crate) project_id: Uuid,
    pub(crate) page_key: String,
    pub(crate) url: String,
}

fn to_answer() -> RelationDef {
    citation::Entity::belongs_to(answer::Entity)
        .from(citation::Column::AnswerId)
        .to(answer::Column::Id)
        .into()
}

/// To what was read of the page, in the same workspace and project.
fn to_page() -> RelationDef {
    citation::Entity::belongs_to(page::Entity)
        .from(citation::Column::PageKey)
        .to(page::Column::PageKey)
        .on_condition(|citations, pages| {
            let same = |of_page, of_citation| {
                Expr::col((pages.clone(), of_page)).equals((citations.clone(), of_citation))
            };
            same(page::Column::WorkspaceId, citation::Column::WorkspaceId)
                .and(same(page::Column::ProjectId, citation::Column::ProjectId))
                .into_condition()
        })
        .into()
}

/// How many pages of the workspace were read from a moment on.
pub(crate) async fn read_from(txn: &TenantTxn, from: OffsetDateTime) -> Result<u64, DbErr> {
    page::Entity::find()
        .filter(page::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(page::Column::ReadAt.gte(from))
        .count(txn.conn())
        .await
}

/// Whether an answer of the workspace came from a moment on.
pub(crate) async fn is_answered_from(txn: &TenantTxn, from: OffsetDateTime) -> Result<bool, DbErr> {
    let found = answer::Entity::find()
        .select_only()
        .column(answer::Column::Id)
        .filter(answer::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(answer::Column::ReceivedAt.gte(from))
        .into_tuple::<Uuid>()
        .one(txn.conn())
        .await?;
    Ok(found.is_some())
}

/// The pages cited from a moment on that were not read since, the most cited first. A paused project has none.
pub(crate) async fn due(
    txn: &TenantTxn,
    from: OffsetDateTime,
    most: u64,
) -> Result<Vec<DuePage>, DbErr> {
    let read_at = || Expr::col((page::Entity, page::Column::ReadAt));
    let workspace = txn.scope().workspace().uuid();
    let mut paused = Query::select();
    paused
        .column(pause::Column::ProjectId)
        .from(pause::Entity)
        .and_where(pause::Column::WorkspaceId.eq(workspace))
        .and_where(pause::Column::ProjectId.is_not_null());
    citation::Entity::find()
        .select_only()
        .column(citation::Column::ProjectId)
        .column(citation::Column::PageKey)
        .column_as(
            Expr::col((citation::Entity, citation::Column::Url)).min(),
            "url",
        )
        .join(JoinType::InnerJoin, to_answer())
        .join(JoinType::LeftJoin, to_page())
        .filter(citation::Column::WorkspaceId.eq(workspace))
        .filter(answer::Column::WorkspaceId.eq(workspace))
        .filter(answer::Column::ReceivedAt.gte(from))
        .filter(citation::Column::ProjectId.not_in_subquery(paused))
        .filter(
            Condition::any()
                .add(read_at().is_null())
                .add(read_at().lt(from)),
        )
        .group_by(citation::Column::ProjectId)
        .group_by(citation::Column::PageKey)
        .order_by_desc(Expr::col((citation::Entity, citation::Column::Id)).count())
        .order_by_asc(citation::Column::PageKey)
        .limit(most)
        .into_model::<DuePage>()
        .all(txn.conn())
        .await
}

/// Keeps how the reading of a page ended. A page that is gone or did not answer keeps the text of its last reading.
pub(crate) async fn keep(
    txn: &TenantTxn,
    ids: &dyn IdGenerator,
    due: &DuePage,
    reading: Reading,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let mut changed = vec![
        page::Column::Url,
        page::Column::ReadAt,
        page::Column::ReadState,
        page::Column::UpdatedAt,
    ];
    let (state, says) = match reading {
        Reading::Read(says) => (ReadState::Read, Some(says)),
        Reading::Gone => (ReadState::Gone, None),
        Reading::Failed => (ReadState::Failed, None),
    };
    if says.is_some() {
        changed.extend([
            page::Column::Text,
            page::Column::PublishedAt,
            page::Column::Author,
        ]);
    }
    let row = page::ActiveModel {
        id: Set(ids.next()),
        workspace_id: Set(txn.scope().workspace().uuid()),
        project_id: Set(due.project_id),
        page_key: Set(due.page_key.clone()),
        url: Set(due.url.clone()),
        kind: Set(None),
        page_type: Set(None),
        read_at: Set(Some(now)),
        read_state: Set(state),
        published_at: Set(says.as_ref().and_then(|says| says.published_at)),
        author: Set(says.as_ref().and_then(|says| says.author.clone())),
        text: Set(says.map(|says| says.text)),
        created_at: Set(now),
        updated_at: Set(now),
    };
    let known = OnConflict::columns([
        page::Column::WorkspaceId,
        page::Column::ProjectId,
        page::Column::PageKey,
    ])
    .update_columns(changed)
    .to_owned();
    page::Entity::insert(row)
        .on_conflict(known)
        .exec_without_returning(txn.conn())
        .await?;
    Ok(())
}

/// Whether a stored answer cites a page. While a page was read, its last answer may have left.
pub(crate) async fn is_cited(txn: &TenantTxn, page: &DuePage) -> Result<bool, DbErr> {
    let found = citation::Entity::find()
        .select_only()
        .column(citation::Column::Id)
        .filter(citation::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(citation::Column::ProjectId.eq(page.project_id))
        .filter(citation::Column::PageKey.eq(page.page_key.as_str()))
        .into_tuple::<Uuid>()
        .one(txn.conn())
        .await?;
    Ok(found.is_some())
}

/// Removes what was read of the pages that no stored answer cites any more, of one project or of every project of the
/// workspace. Whoever removes answers asks for it, so the text of a page goes with the last answer that cites it.
pub(crate) async fn forget_uncited(txn: &TenantTxn, project: Option<Uuid>) -> Result<(), DbErr> {
    let workspace = txn.scope().workspace().uuid();
    let mut cited = Query::select();
    cited
        .column(citation::Column::Id)
        .from(citation::Entity)
        .and_where(Expr::col((citation::Entity, citation::Column::WorkspaceId)).eq(workspace))
        .and_where(
            Expr::col((citation::Entity, citation::Column::ProjectId))
                .equals((page::Entity, page::Column::ProjectId)),
        )
        .and_where(
            Expr::col((citation::Entity, citation::Column::PageKey))
                .equals((page::Entity, page::Column::PageKey)),
        );
    let mut uncited = page::Entity::delete_many()
        .filter(page::Column::WorkspaceId.eq(workspace))
        .filter(Expr::exists(cited).not());
    if let Some(project) = project {
        uncited = uncited.filter(page::Column::ProjectId.eq(project));
    }
    uncited.exec(txn.conn()).await?;
    Ok(())
}

/// What is kept of these pages of a project, by their key. The text is left out.
pub(crate) async fn readings(
    txn: &TenantTxn,
    project: Uuid,
    keys: Vec<String>,
) -> Result<HashMap<String, PageRow>, DbErr> {
    let rows = page::Entity::find()
        .select_only()
        .columns([
            page::Column::PageKey,
            page::Column::ReadState,
            page::Column::ReadAt,
            page::Column::PublishedAt,
            page::Column::Author,
        ])
        .filter(page::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(page::Column::ProjectId.eq(project))
        .filter(page::Column::PageKey.is_in(keys))
        .into_model::<PageRow>()
        .all(txn.conn())
        .await?;
    let named = rows.into_iter().map(|row| (row.page_key.clone(), row));
    Ok(named.collect())
}

/// How the last reading of a page ended.
#[derive(Debug, Clone, PartialEq, Eq, FromQueryResult)]
pub(crate) struct PageRow {
    pub(crate) page_key: String,
    pub(crate) read_state: ReadState,
    pub(crate) read_at: Option<OffsetDateTime>,
    pub(crate) published_at: Option<OffsetDateTime>,
    pub(crate) author: Option<String>,
}
