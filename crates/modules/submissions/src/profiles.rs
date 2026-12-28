// SPDX-License-Identifier: Apache-2.0
//! The product profile of a project: read, saved with its revision, and shown without its keys.

use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_source_control_api::RepositoryFacts as ReadFacts;
use ever_pinler_submissions_api::{Pricing, ProductKind, ProductProfile, RepositoryFacts};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::OnConflict;
use time::OffsetDateTime;

use crate::tables::profile;

/// The ten values a destination shows. A change of one of them raises the revision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Content {
    pub(crate) name: String,
    pub(crate) kind: ProductKind,
    pub(crate) summary: String,
    pub(crate) description: String,
    pub(crate) website_url: Option<String>,
    /// Without its last slashes.
    pub(crate) repository_url: Option<String>,
    pub(crate) license: Option<String>,
    pub(crate) pricing: Pricing,
    pub(crate) open_source: bool,
    pub(crate) categories: Vec<String>,
}

impl Content {
    fn of(row: &profile::Model) -> Self {
        Self {
            name: row.name.clone(),
            kind: ProductKind::parse(&row.kind).unwrap_or(ProductKind::Other),
            summary: row.summary.clone(),
            description: row.description.clone(),
            website_url: row.website_url.clone(),
            repository_url: row.repository_url.clone(),
            license: row.license.clone(),
            pricing: Pricing::parse(&row.pricing).unwrap_or(Pricing::Free),
            open_source: row.open_source,
            categories: row.categories.clone(),
        }
    }

    fn write_into(self, row: &mut profile::ActiveModel) {
        row.name = Set(self.name);
        row.kind = Set(self.kind.as_str().to_owned());
        row.summary = Set(self.summary);
        row.description = Set(self.description);
        row.website_url = Set(self.website_url);
        row.repository_url = Set(self.repository_url);
        row.license = Set(self.license);
        row.pricing = Set(self.pricing.as_str().to_owned());
        row.open_source = Set(self.open_source);
        row.categories = Set(self.categories);
    }
}

/// The repository as the profile keeps it: without the slashes at its end.
pub(crate) fn kept_repository(written: &str) -> String {
    written.trim_end_matches('/').to_owned()
}

/// The profile of a project, if it has one.
pub(crate) async fn find(
    txn: &TenantTxn,
    project: ProjectId,
) -> Result<Option<ProductProfile>, DbErr> {
    let found = profile::Entity::find_by_id(project.uuid())
        .one(txn.conn())
        .await?;
    Ok(found.map(|row| view(&row)))
}

/// Saves the profile. Saving the same values again changes nothing; a new repository forgets the facts of the old one.
/// Two first saves may race: the second one then changes the row the first one made. Nothing when the profile changed
/// between its reading and its saving.
pub(crate) async fn save(
    txn: &TenantTxn,
    project: ProjectId,
    content: Content,
    now: OffsetDateTime,
) -> Result<Option<ProductProfile>, DbErr> {
    let read = || profile::Entity::find_by_id(project.uuid()).one(txn.conn());
    let mut current = read().await?;
    if current.is_none() {
        let first = first_row(txn, project, content.clone(), now);
        let keep_the_other = OnConflict::column(profile::Column::ProjectId)
            .do_nothing()
            .to_owned();
        let insert = profile::Entity::insert(first).on_conflict(keep_the_other);
        let inserted = insert.exec_without_returning(txn.conn()).await?;
        current = read().await?;
        if inserted == 1 {
            return Ok(current.map(|row| view(&row)));
        }
    }
    let Some(current) = current else {
        return Ok(None);
    };
    if Content::of(&current) == content {
        return Ok(Some(view(&current)));
    }
    let repository_changed = current.repository_url != content.repository_url;
    let revision = current.revision;
    let mut row = profile::ActiveModel {
        revision: Set(revision.saturating_add(1)),
        updated_at: Set(now),
        ..Default::default()
    };
    content.write_into(&mut row);
    if repository_changed {
        forget_facts(&mut row);
    }
    let update = profile::Entity::update_many().set(row);
    let of_project = update.filter(profile::Column::ProjectId.eq(project.uuid()));
    let unchanged = of_project.filter(profile::Column::Revision.eq(revision));
    let saved = unchanged.exec(txn.conn()).await?;
    if saved.rows_affected == 0 {
        return Ok(None);
    }
    let found = read().await?;
    Ok(found.map(|row| view(&row)))
}

/// Keeps the facts of a repository while the profile still names it. Nothing when the profile names another one now:
/// facts are kept only for the repository they describe. The revision stays, as the old server kept it.
pub(crate) async fn keep_facts(
    txn: &TenantTxn,
    project: ProjectId,
    repository: &str,
    facts: ReadFacts,
    now: OffsetDateTime,
) -> Result<Option<ProductProfile>, DbErr> {
    let count = |value: Option<u64>| value.and_then(|value| i64::try_from(value).ok());
    let row = profile::ActiveModel {
        stars: Set(count(facts.stars)),
        forks: Set(count(facts.forks)),
        fact_license: Set(facts.license),
        repository_created_at: Set(facts.created_at),
        archived: Set(facts.archived),
        releases: Set(count(facts.release_count)),
        first_release_at: Set(facts.first_release_at),
        last_push_at: Set(facts.pushed_at),
        facts_read_at: Set(Some(now)),
        ..Default::default()
    };
    let update = profile::Entity::update_many().set(row);
    let of_project = update.filter(profile::Column::ProjectId.eq(project.uuid()));
    let same_repository = of_project.filter(profile::Column::RepositoryUrl.eq(repository));
    let saved = same_repository.exec(txn.conn()).await?;
    if saved.rows_affected == 0 {
        return Ok(None);
    }
    let found = profile::Entity::find_by_id(project.uuid())
        .one(txn.conn())
        .await?;
    Ok(found.map(|row| view(&row)))
}

fn first_row(
    txn: &TenantTxn,
    project: ProjectId,
    content: Content,
    now: OffsetDateTime,
) -> profile::ActiveModel {
    let mut row = profile::ActiveModel {
        project_id: Set(project.uuid()),
        workspace_id: Set(txn.scope().workspace().uuid()),
        revision: Set(1),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    };
    content.write_into(&mut row);
    forget_facts(&mut row);
    row
}

fn forget_facts(row: &mut profile::ActiveModel) {
    row.stars = Set(None);
    row.forks = Set(None);
    row.fact_license = Set(None);
    row.repository_created_at = Set(None);
    row.archived = Set(None);
    row.releases = Set(None);
    row.first_release_at = Set(None);
    row.last_push_at = Set(None);
    row.facts_read_at = Set(None);
}

/// The profile as a client reads it.
pub(crate) fn view(row: &profile::Model) -> ProductProfile {
    let content = Content::of(row);
    let count = |value: Option<i64>| value.and_then(|value| u64::try_from(value).ok());
    let facts = row.facts_read_at.map(|_| RepositoryFacts {
        created_at: row.repository_created_at.clone(),
        stars: count(row.stars),
        forks: count(row.forks),
        license: row.fact_license.clone(),
        archived: row.archived,
        release_count: count(row.releases),
        first_release_at: row.first_release_at.clone(),
        pushed_at: row.last_push_at.clone(),
    });
    ProductProfile {
        project_id: ProjectId::from(row.project_id),
        revision: u32::try_from(row.revision).unwrap_or(1),
        name: content.name,
        kind: content.kind,
        summary: content.summary,
        description: content.description,
        website_url: content.website_url,
        repository_url: content.repository_url,
        license: content.license,
        pricing: content.pricing,
        open_source: content.open_source,
        categories: content.categories,
        facts,
        facts_read_at: row.facts_read_at,
        created_at: row.created_at,
        updated_at: row.updated_at,
    }
}
