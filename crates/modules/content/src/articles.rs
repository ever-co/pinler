// SPDX-License-Identifier: Apache-2.0
//! The articles of a project in the database, with every version somebody saved.
//!
//! A change applies only to the version that was read, so nobody overwrites a change they have not seen, and an approval
//! applies only to the content that was read.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_projects_api::ProjectId;
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::{IntoActiveModel as _, QueryOrder as _, QuerySelect as _, Select, SqlErr};
use serde_json::Value;
use time::OffsetDateTime;

use crate::checks::Checks;
use crate::drafts::{Draft, stored};
use crate::headlines::Page;
use crate::tables::kinds::{ArticleOrigin, ArticleState};
use crate::tables::{article, version};

/// Why an article was not kept. The transaction is over after [`NotSaved::SecondArticle`] and [`NotSaved::SlugTaken`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NotSaved {
    /// The headline has an article.
    SecondArticle,
    /// Another article of the project has the slug.
    SlugTaken,
    /// It is another version than the one that was read.
    ChangedMeanwhile,
}

/// The first version of an article.
#[derive(Debug, Clone)]
pub(crate) struct NewArticle {
    pub(crate) id: Uuid,
    pub(crate) version: Uuid,
    pub(crate) project: ProjectId,
    pub(crate) headline: Uuid,
    pub(crate) language: String,
    pub(crate) draft: Draft,
    pub(crate) checks: Checks,
    pub(crate) origin: ArticleOrigin,
}

/// A later version of an article.
#[derive(Debug, Clone)]
pub(crate) struct NextVersion {
    pub(crate) version: Uuid,
    pub(crate) draft: Draft,
    pub(crate) checks: Checks,
    pub(crate) origin: ArticleOrigin,
    /// When a person approved exactly this text before. None: it waits for an approval.
    pub(crate) approved_at: Option<OffsetDateTime>,
}

fn of_project(txn: &TenantTxn, project: ProjectId) -> Select<article::Entity> {
    article::Entity::find()
        .filter(article::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(article::Column::ProjectId.eq(project.uuid()))
}

/// One article of a project.
pub(crate) async fn find(
    txn: &TenantTxn,
    project: ProjectId,
    id: Uuid,
) -> Result<Option<article::Model>, DbErr> {
    let found = of_project(txn, project).filter(article::Column::Id.eq(id));
    found.one(txn.conn()).await
}

/// The article of a headline.
pub(crate) async fn of_headline(
    txn: &TenantTxn,
    project: ProjectId,
    headline: Uuid,
) -> Result<Option<article::Model>, DbErr> {
    let found = of_project(txn, project).filter(article::Column::HeadlineId.eq(headline));
    found.one(txn.conn()).await
}

/// The articles of a project, the latest change first.
pub(crate) async fn list(
    txn: &TenantTxn,
    project: ProjectId,
    state: Option<ArticleState>,
    page: Page,
) -> Result<Vec<article::Model>, DbErr> {
    let mut rows = of_project(txn, project);
    if let Some(state) = state {
        rows = rows.filter(article::Column::State.eq(state));
    }
    let rows = rows
        .order_by_desc(article::Column::UpdatedAt)
        .order_by_desc(article::Column::Id)
        .limit(page.limit)
        .offset(page.offset);
    rows.all(txn.conn()).await
}

/// Keeps the first version of an article.
pub(crate) async fn create(
    txn: &TenantTxn,
    new: NewArticle,
    now: OffsetDateTime,
) -> Result<Result<article::Model, NotSaved>, DbErr> {
    let NewArticle { draft, .. } = new;
    let hash = draft.hash();
    let row = article::ActiveModel {
        id: Set(new.id),
        workspace_id: Set(txn.scope().workspace().uuid()),
        project_id: Set(new.project.uuid()),
        headline_id: Set(new.headline),
        cover: Set(optional(draft.cover.as_ref())?),
        tool: Set(optional(draft.tool.as_ref())?),
        title: Set(draft.title),
        slug: Set(draft.slug),
        meta_description: Set(draft.meta_description),
        markdown: Set(draft.markdown),
        sources: Set(draft.sources),
        language: Set(new.language),
        checks: Set(stored(&new.checks)?),
        state: Set(ArticleState::Draft),
        origin: Set(new.origin),
        revision: Set(1),
        content_hash: Set(hash),
        approved_hash: Set(None),
        approved_at: Set(None),
        published_revision: Set(None),
        published_at: Set(None),
        created_at: Set(now),
        updated_at: Set(now),
    };
    let saved = match row.insert(txn.conn()).await {
        Ok(saved) => saved,
        Err(error) => return refused(error).map(Err),
    };
    keep_version(txn, &saved, new.version, now).await?;
    Ok(Ok(saved))
}

/// Keeps the next version of an article. It waits for an approval, unless a person approved exactly this text before.
pub(crate) async fn save(
    txn: &TenantTxn,
    read: &article::Model,
    next: NextVersion,
    now: OffsetDateTime,
) -> Result<Result<article::Model, NotSaved>, DbErr> {
    let NextVersion { draft, .. } = next;
    let hash = draft.hash();
    let state = match next.approved_at {
        Some(_) => ArticleState::Approved,
        None => ArticleState::Draft,
    };
    let values = article::ActiveModel {
        cover: Set(optional(draft.cover.as_ref())?),
        tool: Set(optional(draft.tool.as_ref())?),
        title: Set(draft.title),
        slug: Set(draft.slug),
        meta_description: Set(draft.meta_description),
        markdown: Set(draft.markdown),
        sources: Set(draft.sources),
        checks: Set(stored(&next.checks)?),
        state: Set(state),
        origin: Set(next.origin),
        revision: Set(read.revision + 1),
        approved_hash: Set(next.approved_at.map(|_| hash.clone())),
        content_hash: Set(hash),
        approved_at: Set(next.approved_at),
        updated_at: Set(now),
        ..Default::default()
    };
    let update = article::Entity::update_many()
        .set(values)
        .filter(article::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(article::Column::Id.eq(read.id))
        .filter(article::Column::Revision.eq(read.revision));
    let changed = match update.exec(txn.conn()).await {
        Ok(changed) => changed.rows_affected,
        Err(error) => return refused(error).map(Err),
    };
    if changed == 0 {
        return Ok(Err(NotSaved::ChangedMeanwhile));
    }
    let project = ProjectId::from(read.project_id);
    let Some(saved) = find(txn, project, read.id).await? else {
        return Ok(Err(NotSaved::ChangedMeanwhile));
    };
    keep_version(txn, &saved, next.version, now).await?;
    Ok(Ok(saved))
}

/// Keeps what the checks found today, with the approval when nothing holds it. It applies only to the content that was
/// read.
pub(crate) async fn decide(
    txn: &TenantTxn,
    read: &article::Model,
    checks: &Checks,
    now: OffsetDateTime,
) -> Result<Result<article::Model, NotSaved>, DbErr> {
    let mut values = article::ActiveModel {
        checks: Set(stored(checks)?),
        updated_at: Set(now),
        ..Default::default()
    };
    let is_approved = checks.blocking().next().is_none();
    if is_approved {
        values.state = Set(ArticleState::Approved);
        values.approved_hash = Set(Some(read.content_hash.clone()));
        values.approved_at = Set(Some(now));
    }
    let update = article::Entity::update_many()
        .set(values)
        .filter(article::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(article::Column::Id.eq(read.id))
        .filter(article::Column::ContentHash.eq(read.content_hash.as_str()));
    if update.exec(txn.conn()).await?.rows_affected == 0 {
        return Ok(Err(NotSaved::ChangedMeanwhile));
    }
    let saved = find(txn, ProjectId::from(read.project_id), read.id).await?;
    if let Some(approved) = saved.as_ref().filter(|_| is_approved) {
        remember_approval(txn, approved, now).await?;
    }
    Ok(saved.ok_or(NotSaved::ChangedMeanwhile))
}

/// Writes the approval on the version it is about.
async fn remember_approval(
    txn: &TenantTxn,
    approved: &article::Model,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let values = version::ActiveModel {
        approved_at: Set(Some(now)),
        ..Default::default()
    };
    let update = version::Entity::update_many()
        .set(values)
        .filter(version::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(version::Column::ArticleId.eq(approved.id))
        .filter(version::Column::Revision.eq(approved.revision));
    update.exec(txn.conn()).await?;
    Ok(())
}

/// When a person last approved exactly this text of the article.
pub(crate) async fn approval_of(
    txn: &TenantTxn,
    article: Uuid,
    hash: &str,
) -> Result<Option<OffsetDateTime>, DbErr> {
    let approved = versions_of(txn, article)
        .filter(version::Column::ContentHash.eq(hash))
        .filter(version::Column::ApprovedAt.is_not_null())
        .order_by_desc(version::Column::ApprovedAt);
    let approved = approved.one(txn.conn()).await?;
    Ok(approved.and_then(|version| version.approved_at))
}

/// Who wrote the mini-tool of an article: the first version with exactly this tool says it, whoever changed the text
/// around it since.
pub(crate) async fn origin_of_tool(
    txn: &TenantTxn,
    article: &article::Model,
) -> Result<Option<ArticleOrigin>, DbErr> {
    let Some(tool) = article.tool.clone() else {
        return Ok(None);
    };
    let first = versions_of(txn, article.id)
        .filter(version::Column::Tool.eq(tool))
        .order_by_asc(version::Column::Revision);
    let first = first.one(txn.conn()).await?;
    Ok(first.map(|version| version.origin))
}

async fn keep_version(
    txn: &TenantTxn,
    saved: &article::Model,
    id: Uuid,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let saved = saved.clone();
    let row = version::Model {
        id,
        workspace_id: saved.workspace_id,
        article_id: saved.id,
        revision: saved.revision,
        title: saved.title,
        slug: saved.slug,
        meta_description: saved.meta_description,
        markdown: saved.markdown,
        sources: saved.sources,
        cover: saved.cover,
        tool: saved.tool,
        origin: saved.origin,
        content_hash: saved.content_hash,
        approved_at: saved.approved_at,
        created_at: now,
    };
    let insert = version::Entity::insert(row.into_active_model());
    insert.exec_without_returning(txn.conn()).await?;
    Ok(())
}

fn versions_of(txn: &TenantTxn, article: Uuid) -> Select<version::Entity> {
    version::Entity::find()
        .filter(version::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(version::Column::ArticleId.eq(article))
}

/// The saved versions of an article, the newest first.
pub(crate) async fn versions(
    txn: &TenantTxn,
    article: Uuid,
    page: Page,
) -> Result<Vec<version::Model>, DbErr> {
    let rows = versions_of(txn, article)
        .order_by_desc(version::Column::Revision)
        .limit(page.limit)
        .offset(page.offset);
    rows.all(txn.conn()).await
}

/// One saved version of an article.
pub(crate) async fn version(
    txn: &TenantTxn,
    article: Uuid,
    revision: i32,
) -> Result<Option<version::Model>, DbErr> {
    let found = versions_of(txn, article).filter(version::Column::Revision.eq(revision));
    found.one(txn.conn()).await
}

fn optional<T: serde::Serialize>(value: Option<&T>) -> Result<Option<Value>, DbErr> {
    value.map(stored).transpose()
}

/// Which rule of the table refused the row.
fn refused(error: DbErr) -> Result<NotSaved, DbErr> {
    let Some(SqlErr::UniqueConstraintViolation(sentence)) = error.sql_err() else {
        return Err(error);
    };
    if sentence.contains("content_articles_headline") {
        return Ok(NotSaved::SecondArticle);
    }
    Ok(NotSaved::SlugTaken)
}

/// The titles these articles have today, by article.
pub(crate) async fn titles(
    txn: &TenantTxn,
    articles: impl IntoIterator<Item = Uuid>,
) -> Result<BTreeMap<Uuid, String>, DbErr> {
    let wanted: BTreeSet<Uuid> = articles.into_iter().collect();
    if wanted.is_empty() {
        return Ok(BTreeMap::new());
    }
    let rows: Vec<(Uuid, String)> = article::Entity::find()
        .select_only()
        .column(article::Column::Id)
        .column(article::Column::Title)
        .filter(article::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(article::Column::Id.is_in(wanted))
        .into_tuple()
        .all(txn.conn())
        .await?;
    Ok(rows.into_iter().collect())
}
