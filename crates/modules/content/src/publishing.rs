// SPDX-License-Identifier: Apache-2.0
//! What the site of a project shows: the version of an article somebody published, also while a newer draft waits.

use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_projects_api::ProjectId;
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Expr, ExprTrait as _, Query};
use sea_orm::{Condition, QueryOrder as _, QuerySelect as _, QueryTrait as _};
use time::OffsetDateTime;

use crate::articles::{NotSaved, find, version};
use crate::headlines::Page;
use crate::tables::kinds::{ArticleState, SourceKind};
use crate::tables::{article, headline, version as version_table};

/// What an article is about: a news story, a video, or neither.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum About {
    Nothing,
    A(SourceKind),
}

/// An article as sites read it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Published {
    pub(crate) article: article::Model,
    /// The version that was published.
    pub(crate) version: version_table::Model,
    pub(crate) headline: headline::Model,
}

/// Which published articles are wanted.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Wanted<'a> {
    pub(crate) slug: Option<&'a str>,
    pub(crate) about: Option<About>,
}

/// Publishes the version that was read. It applies only while that version stands and is approved.
pub(crate) async fn publish(
    txn: &TenantTxn,
    read: &article::Model,
    now: OffsetDateTime,
) -> Result<Result<article::Model, NotSaved>, DbErr> {
    let values = article::ActiveModel {
        published_revision: Set(Some(read.revision)),
        published_at: Set(Some(now)),
        updated_at: Set(now),
        ..Default::default()
    };
    let still = Condition::all()
        .add(article::Column::ContentHash.eq(read.content_hash.as_str()))
        .add(article::Column::State.eq(ArticleState::Approved))
        .add(is_published_at(read.published_revision));
    change(txn, read, values, still).await
}

/// Takes the published version off the site. The article and its versions stay.
pub(crate) async fn take_down(
    txn: &TenantTxn,
    read: &article::Model,
    now: OffsetDateTime,
) -> Result<Result<article::Model, NotSaved>, DbErr> {
    let values = article::ActiveModel {
        published_revision: Set(None),
        published_at: Set(None),
        updated_at: Set(now),
        ..Default::default()
    };
    let still = Condition::all().add(is_published_at(read.published_revision));
    change(txn, read, values, still).await
}

fn is_published_at(revision: Option<i32>) -> sea_orm::sea_query::SimpleExpr {
    let column = article::Column::PublishedRevision;
    revision.map_or_else(|| column.is_null(), |revision| column.eq(revision))
}

async fn change(
    txn: &TenantTxn,
    read: &article::Model,
    values: article::ActiveModel,
    still: Condition,
) -> Result<Result<article::Model, NotSaved>, DbErr> {
    let update = article::Entity::update_many()
        .set(values)
        .filter(article::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(article::Column::Id.eq(read.id))
        .filter(still);
    if update.exec(txn.conn()).await?.rows_affected == 0 {
        return Ok(Err(NotSaved::ChangedMeanwhile));
    }
    let saved = find(txn, ProjectId::from(read.project_id), read.id).await?;
    Ok(saved.ok_or(NotSaved::ChangedMeanwhile))
}

/// The slug sites know an article by: the one of its published version.
pub(crate) async fn published_slug(
    txn: &TenantTxn,
    article: &article::Model,
) -> Result<Option<String>, DbErr> {
    let Some(revision) = article.published_revision else {
        return Ok(None);
    };
    let found = version(txn, article.id, revision).await?;
    Ok(found.map(|version| version.slug))
}

/// The published articles of a project, the latest published first, each with the version sites show.
pub(crate) async fn published(
    txn: &TenantTxn,
    project: ProjectId,
    wanted: Wanted<'_>,
    page: Page,
) -> Result<Vec<Published>, DbErr> {
    let workspace = txn.scope().workspace().uuid();
    let mut rows = article::Entity::find()
        .filter(article::Column::WorkspaceId.eq(workspace))
        .filter(article::Column::ProjectId.eq(project.uuid()))
        .filter(article::Column::PublishedRevision.is_not_null());
    if let Some(slug) = wanted.slug {
        rows = rows.filter(shows_as(slug));
    }
    if let Some(about) = wanted.about {
        let source = headline::Column::SourceKind;
        let of_kind = headline::Entity::find()
            .select_only()
            .column(headline::Column::Id)
            .filter(headline::Column::WorkspaceId.eq(workspace))
            .filter(match about {
                About::Nothing => source.is_null(),
                About::A(kind) => source.eq(kind),
            });
        rows = rows.filter(article::Column::HeadlineId.in_subquery(of_kind.into_query()));
    }
    let rows = rows
        .order_by_desc(article::Column::PublishedAt)
        .order_by_desc(article::Column::Id)
        .limit(page.limit)
        .offset(page.offset);
    let rows = rows.all(txn.conn()).await?;
    with_versions(txn, rows).await
}

/// Whether the published version of an article has this slug. The article itself may have another one by now.
fn shows_as(slug: &str) -> sea_orm::sea_query::SimpleExpr {
    use version_table::Column;
    let of = |column: Column| Expr::col((version_table::Entity, column));
    let version = Query::select()
        .expr(Expr::value(1))
        .from(version_table::Entity)
        .and_where(of(Column::ArticleId).equals((article::Entity, article::Column::Id)))
        .and_where(
            of(Column::Revision).equals((article::Entity, article::Column::PublishedRevision)),
        )
        .and_where(of(Column::Slug).eq(slug))
        .to_owned();
    Expr::exists(version)
}

async fn with_versions(
    txn: &TenantTxn,
    rows: Vec<article::Model>,
) -> Result<Vec<Published>, DbErr> {
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let workspace = txn.scope().workspace().uuid();
    let one = |row: &article::Model| {
        Condition::all()
            .add(version_table::Column::ArticleId.eq(row.id))
            .add(version_table::Column::Revision.eq(row.published_revision))
    };
    let shown = rows
        .iter()
        .fold(Condition::any(), |all, row| all.add(one(row)));
    let mut versions = version_table::Entity::find()
        .filter(version_table::Column::WorkspaceId.eq(workspace))
        .filter(shown)
        .all(txn.conn())
        .await?;
    let headlines = headline::Entity::find()
        .filter(headline::Column::WorkspaceId.eq(workspace))
        .filter(headline::Column::Id.is_in(rows.iter().map(|row| row.headline_id)))
        .all(txn.conn())
        .await?;
    let mut published = Vec::with_capacity(rows.len());
    for article in rows {
        let version = versions
            .iter()
            .position(|version| version.article_id == article.id);
        let headline = headlines
            .iter()
            .find(|headline| headline.id == article.headline_id);
        if let Some((version, headline)) = version.zip(headline) {
            published.push(Published {
                version: versions.swap_remove(version),
                headline: headline.clone(),
                article,
            });
        }
    }
    Ok(published)
}
