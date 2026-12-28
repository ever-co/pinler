// SPDX-License-Identifier: Apache-2.0
//! The migrations of this module, the oldest first.

use ever_pinler_db::{DbErr, create_workspace_table};
use sea_orm::sea_query::{
    Check, ColumnType, ConditionalStatement as _, Expr, ExprTrait as _, ForeignKey,
    ForeignKeyAction, Index, IndexCreateStatement, Table,
};
use sea_orm_migration::schema::{
    array, big_integer_null, blob_null, boolean, double_null, integer, integer_null, json_binary,
    json_binary_null, pk_uuid, text, text_null, timestamp_with_time_zone,
    timestamp_with_time_zone_null, uuid, uuid_null,
};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};

use crate::tables::{
    article, delivery, headline, settings, site, tool_job, version, webhook, writing_job,
};

pub(crate) fn all() -> Vec<Box<dyn MigrationTrait>> {
    vec![
        Box::new(CreatePlan),
        Box::new(CreateArticles),
        Box::new(CreateWriting),
        Box::new(CreateToolWriting),
        Box::new(CreateSite),
        Box::new(CreateWebhooks),
    ]
}

struct CreatePlan;

impl MigrationName for CreatePlan {
    fn name(&self) -> &'static str {
        "m0001_plan"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreatePlan {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create_settings(manager).await?;
        create_headlines(manager).await
    }
}

async fn create_settings(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    let kept = Table::create()
        .table(settings::Entity)
        .col(pk_uuid(settings::Column::ProjectId))
        .col(integer(settings::Column::Revision))
        .col(text(settings::Column::Audience))
        .col(array(settings::Column::Cover, ColumnType::Text))
        .col(array(settings::Column::Avoid, ColumnType::Text))
        .col(array(
            settings::Column::ExcludedCompetitors,
            ColumnType::Text,
        ))
        .col(text_null(settings::Column::Language))
        .col(integer(settings::Column::PaceCount))
        .col(text(settings::Column::PacePeriod))
        .col(boolean(settings::Column::Autopilot))
        .col(boolean(settings::Column::NofollowExternalLinks))
        .col(array(settings::Column::FollowedDomains, ColumnType::Text))
        .col(integer(settings::Column::LinkRefreshDays))
        .col(timestamp_with_time_zone_null(
            settings::Column::LinkRefreshDueAt,
        ))
        .col(timestamp_with_time_zone(settings::Column::CreatedAt))
        .col(timestamp_with_time_zone(settings::Column::UpdatedAt))
        .check(limit("content_settings_revision", "revision >= 1"))
        .check(limit(
            "content_settings_pace",
            "pace_count BETWEEN 0 AND 100",
        ))
        .check(limit(
            "content_settings_period",
            "pace_period IN ('day', 'week', 'month')",
        ))
        .check(limit(
            "content_settings_refresh",
            "link_refresh_days IN (0, 7, 30)",
        ))
        .to_owned();
    create_workspace_table(manager, kept).await?;
    let by_workspace = Index::create()
        .name("content_settings_by_workspace")
        .table(settings::Entity)
        .col(settings::Column::WorkspaceId)
        .to_owned();
    manager.create_index(by_workspace).await?;
    let mut due = Index::create()
        .name("content_settings_due")
        .table(settings::Entity)
        .col(settings::Column::LinkRefreshDueAt)
        .to_owned();
    due.and_where(Expr::col(settings::Column::LinkRefreshDays).gt(0));
    manager.create_index(due).await
}

async fn create_headlines(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    let headlines = Table::create()
        .table(headline::Entity)
        .col(pk_uuid(headline::Column::Id))
        .col(uuid(headline::Column::ProjectId))
        .col(text(headline::Column::Headline))
        .col(text(headline::Column::Slug))
        .col(text(headline::Column::TextKey))
        .col(text_null(headline::Column::Brief))
        .col(text_null(headline::Column::Keyword))
        .col(text(headline::Column::Origin))
        .col(text(headline::Column::State))
        .col(boolean(headline::Column::Prioritized))
        .col(timestamp_with_time_zone_null(headline::Column::ScheduledAt))
        .col(timestamp_with_time_zone_null(headline::Column::DecidedAt))
        .col(uuid_null(headline::Column::EvidenceRunId))
        .col(text_null(headline::Column::EvidenceKind))
        .col(text_null(headline::Column::EvidenceKeyword))
        .col(double_null(headline::Column::Volume))
        .col(double_null(headline::Column::Difficulty))
        .col(text_null(headline::Column::Intent))
        .col(text_null(headline::Column::Competitor))
        .col(double_null(headline::Column::CompetitorPosition))
        .col(double_null(headline::Column::Score))
        .col(text_null(headline::Column::SourceKind))
        .col(text_null(headline::Column::SourceUrl))
        .col(text_null(headline::Column::SourceTitle))
        .col(text_null(headline::Column::SourcePublisher))
        .col(timestamp_with_time_zone_null(
            headline::Column::SourcePublishedAt,
        ))
        .col(uuid_null(headline::Column::SourceRunId))
        .col(timestamp_with_time_zone(headline::Column::CreatedAt))
        .col(timestamp_with_time_zone(headline::Column::UpdatedAt))
        .check(limit(
            "content_headlines_headline",
            "char_length(headline) BETWEEN 1 AND 160",
        ))
        .check(limit(
            "content_headlines_slug",
            "slug ~ '^[a-z0-9]+(-[a-z0-9]+)*$' AND char_length(slug) <= 100",
        ))
        .check(limit("content_headlines_text_key", "text_key <> ''"))
        .check(limit(
            "content_headlines_origin",
            "origin IN ('suggested', 'added')",
        ))
        .check(limit(
            "content_headlines_state",
            "state IN ('suggested', 'scheduled', 'declined', 'writing', 'written')",
        ))
        .check(limit(
            "content_headlines_evidence",
            "(evidence_run_id IS NULL) = (evidence_kind IS NULL) AND (evidence_run_id IS NULL) = (evidence_keyword IS NULL)",
        ))
        .check(limit(
            "content_headlines_source",
            "source_kind IN ('news', 'video') AND source_url IS NOT NULL AND source_title IS NOT NULL AND source_run_id IS NOT NULL OR source_kind IS NULL AND source_url IS NULL",
        ))
        .to_owned();
    create_workspace_table(manager, headlines).await?;
    for (name, column) in [
        ("content_headlines_open_slug", headline::Column::Slug),
        ("content_headlines_open_wording", headline::Column::TextKey),
        ("content_headlines_open_story", headline::Column::SourceUrl),
    ] {
        manager.create_index(one_open(name, column)).await?;
    }
    let in_queue = Index::create()
        .name("content_headlines_in_state")
        .table(headline::Entity)
        .col(headline::Column::WorkspaceId)
        .col(headline::Column::ProjectId)
        .col(headline::Column::State)
        .col(headline::Column::ScheduledAt)
        .col(headline::Column::Id)
        .to_owned();
    manager.create_index(in_queue).await?;
    let latest = Index::create()
        .name("content_headlines_latest")
        .table(headline::Entity)
        .col(headline::Column::ProjectId)
        .col(headline::Column::UpdatedAt)
        .col(headline::Column::Id)
        .to_owned();
    manager.create_index(latest).await
}

/// One open headline of a project per value. A declined headline gives its value free.
fn one_open(name: &str, column: headline::Column) -> IndexCreateStatement {
    let mut index = Index::create()
        .unique()
        .name(name)
        .table(headline::Entity)
        .col(headline::Column::ProjectId)
        .col(column)
        .to_owned();
    index.and_where(Expr::col(headline::Column::State).ne("declined"));
    index
}

fn limit(name: &'static str, rule: impl Into<String>) -> Check {
    Check::named(name, Expr::cust(rule.into()))
}

struct CreateArticles;

impl MigrationName for CreateArticles {
    fn name(&self) -> &'static str {
        "m0002_articles"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateArticles {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create_articles(manager).await?;
        create_versions(manager).await
    }
}

const HASH: &str = "~ '^[a-f0-9]{64}$'";

async fn create_articles(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    let mut of_headline = ForeignKey::create()
        .name("content_articles_of_headline")
        .from(article::Entity, article::Column::HeadlineId)
        .to(headline::Entity, headline::Column::Id)
        .on_delete(ForeignKeyAction::Restrict)
        .to_owned();
    let articles = Table::create()
        .table(article::Entity)
        .col(pk_uuid(article::Column::Id))
        .col(uuid(article::Column::ProjectId))
        .col(uuid(article::Column::HeadlineId))
        .col(text(article::Column::Title))
        .col(text(article::Column::Slug))
        .col(text(article::Column::MetaDescription))
        .col(text(article::Column::Markdown))
        .col(array(article::Column::Sources, ColumnType::Text))
        .col(json_binary_null(article::Column::Cover))
        .col(json_binary_null(article::Column::Tool))
        .col(text(article::Column::Language))
        .col(json_binary(article::Column::Checks))
        .col(text(article::Column::State))
        .col(text(article::Column::Origin))
        .col(integer(article::Column::Revision))
        .col(text(article::Column::ContentHash))
        .col(text_null(article::Column::ApprovedHash))
        .col(timestamp_with_time_zone_null(article::Column::ApprovedAt))
        .col(integer_null(article::Column::PublishedRevision))
        .col(timestamp_with_time_zone_null(article::Column::PublishedAt))
        .col(timestamp_with_time_zone(article::Column::CreatedAt))
        .col(timestamp_with_time_zone(article::Column::UpdatedAt))
        .foreign_key(&mut of_headline)
        .check(limit("content_articles_title", "title <> ''"))
        .check(limit(
            "content_articles_slug",
            "slug ~ '^[a-z0-9]+(-[a-z0-9]+)*$' AND char_length(slug) <= 100",
        ))
        .check(limit("content_articles_markdown", "markdown <> ''"))
        .check(limit(
            "content_articles_state",
            "state = 'draft' AND approved_hash IS NULL AND approved_at IS NULL OR state = 'approved' AND approved_hash = content_hash AND approved_at IS NOT NULL",
        ))
        .check(limit("content_articles_origin", ORIGINS))
        .check(limit("content_articles_revision", "revision >= 1"))
        .check(limit("content_articles_hash", format!("content_hash {HASH}")))
        .check(limit(
            "content_articles_published",
            "published_revision IS NULL AND published_at IS NULL OR published_revision BETWEEN 1 AND revision AND published_at IS NOT NULL",
        ))
        .to_owned();
    create_workspace_table(manager, articles).await?;
    let one_per_headline = Index::create()
        .unique()
        .name("content_articles_headline")
        .table(article::Entity)
        .col(article::Column::HeadlineId)
        .to_owned();
    manager.create_index(one_per_headline).await?;
    let one_per_slug = Index::create()
        .unique()
        .name("content_articles_project_slug")
        .table(article::Entity)
        .col(article::Column::ProjectId)
        .col(article::Column::Slug)
        .to_owned();
    manager.create_index(one_per_slug).await?;
    let latest = Index::create()
        .name("content_articles_latest")
        .table(article::Entity)
        .col(article::Column::WorkspaceId)
        .col(article::Column::ProjectId)
        .col(article::Column::UpdatedAt)
        .col(article::Column::Id)
        .to_owned();
    manager.create_index(latest).await?;
    let published = Index::create()
        .name("content_articles_published")
        .table(article::Entity)
        .col(article::Column::ProjectId)
        .col(article::Column::PublishedAt)
        .col(article::Column::Id)
        .to_owned();
    manager.create_index(published).await
}

const ORIGINS: &str = "origin IN ('agent', 'manual', 'pinler', 'template')";

async fn create_versions(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    let mut of_article = ForeignKey::create()
        .name("content_article_versions_of_article")
        .from(version::Entity, version::Column::ArticleId)
        .to(article::Entity, article::Column::Id)
        .on_delete(ForeignKeyAction::Restrict)
        .to_owned();
    let versions = Table::create()
        .table(version::Entity)
        .col(pk_uuid(version::Column::Id))
        .col(uuid(version::Column::ArticleId))
        .col(integer(version::Column::Revision))
        .col(text(version::Column::Title))
        .col(text(version::Column::Slug))
        .col(text(version::Column::MetaDescription))
        .col(text(version::Column::Markdown))
        .col(array(version::Column::Sources, ColumnType::Text))
        .col(json_binary_null(version::Column::Cover))
        .col(json_binary_null(version::Column::Tool))
        .col(text(version::Column::Origin))
        .col(text(version::Column::ContentHash))
        .col(timestamp_with_time_zone(version::Column::CreatedAt))
        .foreign_key(&mut of_article)
        .check(limit("content_article_versions_origin", ORIGINS))
        .check(limit("content_article_versions_revision", "revision >= 1"))
        .check(limit(
            "content_article_versions_hash",
            format!("content_hash {HASH}"),
        ))
        .to_owned();
    create_workspace_table(manager, versions).await?;
    let one_per_revision = Index::create()
        .unique()
        .name("content_article_versions_revision")
        .table(version::Entity)
        .col(version::Column::ArticleId)
        .col(version::Column::Revision)
        .to_owned();
    manager.create_index(one_per_revision).await?;
    let by_workspace = Index::create()
        .name("content_article_versions_by_workspace")
        .table(version::Entity)
        .col(version::Column::WorkspaceId)
        .to_owned();
    manager.create_index(by_workspace).await
}

struct CreateWriting;

impl MigrationName for CreateWriting {
    fn name(&self) -> &'static str {
        "m0003_writing"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateWriting {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create_writing_jobs(manager).await
    }
}

async fn create_writing_jobs(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    let mut of_headline = ForeignKey::create()
        .name("content_writing_jobs_of_headline")
        .from(writing_job::Entity, writing_job::Column::HeadlineId)
        .to(headline::Entity, headline::Column::Id)
        .on_delete(ForeignKeyAction::Restrict)
        .to_owned();
    let mut of_article = ForeignKey::create()
        .name("content_writing_jobs_of_article")
        .from(writing_job::Entity, writing_job::Column::ArticleId)
        .to(article::Entity, article::Column::Id)
        .on_delete(ForeignKeyAction::Restrict)
        .to_owned();
    let jobs = Table::create()
        .table(writing_job::Entity)
        .col(pk_uuid(writing_job::Column::Id))
        .col(uuid(writing_job::Column::ProjectId))
        .col(uuid(writing_job::Column::HeadlineId))
        .col(text_null(writing_job::Column::RequestKey))
        .col(text(writing_job::Column::WriterId))
        .col(text(writing_job::Column::State))
        .col(text_null(writing_job::Column::Error))
        .col(uuid_null(writing_job::Column::ArticleId))
        .col(text_null(writing_job::Column::Model))
        .col(big_integer_null(writing_job::Column::InputTokens))
        .col(big_integer_null(writing_job::Column::OutputTokens))
        .col(timestamp_with_time_zone(writing_job::Column::RequestedAt))
        .col(timestamp_with_time_zone_null(writing_job::Column::StartedAt))
        .col(timestamp_with_time_zone_null(writing_job::Column::FinishedAt))
        .foreign_key(&mut of_headline)
        .foreign_key(&mut of_article)
        .check(limit(
            "content_writing_jobs_state",
            "state IN ('queued', 'running') AND finished_at IS NULL OR state = 'done' AND finished_at IS NOT NULL AND article_id IS NOT NULL AND error IS NULL OR state = 'failed' AND finished_at IS NOT NULL AND error IS NOT NULL",
        ))
        .to_owned();
    create_workspace_table(manager, jobs).await?;
    let mut one_at_work = Index::create()
        .unique()
        .name("content_writing_jobs_at_work")
        .table(writing_job::Entity)
        .col(writing_job::Column::HeadlineId)
        .to_owned();
    one_at_work.and_where(Expr::col(writing_job::Column::State).is_in(["queued", "running"]));
    manager.create_index(one_at_work).await?;
    let one_per_request = Index::create()
        .unique()
        .name("content_writing_jobs_request")
        .table(writing_job::Entity)
        .col(writing_job::Column::HeadlineId)
        .col(writing_job::Column::RequestKey)
        .to_owned();
    manager.create_index(one_per_request).await?;
    let latest = Index::create()
        .name("content_writing_jobs_latest")
        .table(writing_job::Entity)
        .col(writing_job::Column::HeadlineId)
        .col(writing_job::Column::RequestedAt)
        .col(writing_job::Column::Id)
        .to_owned();
    manager.create_index(latest).await?;
    let by_workspace = Index::create()
        .name("content_writing_jobs_by_workspace")
        .table(writing_job::Entity)
        .col(writing_job::Column::WorkspaceId)
        .to_owned();
    manager.create_index(by_workspace).await
}

struct CreateToolWriting;

impl MigrationName for CreateToolWriting {
    fn name(&self) -> &'static str {
        "m0004_tool_writing"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateToolWriting {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let approvals = Table::alter()
            .table(version::Entity)
            .add_column(timestamp_with_time_zone_null(version::Column::ApprovedAt))
            .to_owned();
        manager.alter_table(approvals).await?;
        create_tool_jobs(manager).await
    }
}

async fn create_tool_jobs(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    let mut of_article = ForeignKey::create()
        .name("content_tool_jobs_of_article")
        .from(tool_job::Entity, tool_job::Column::ArticleId)
        .to(article::Entity, article::Column::Id)
        .on_delete(ForeignKeyAction::Restrict)
        .to_owned();
    let jobs = Table::create()
        .table(tool_job::Entity)
        .col(pk_uuid(tool_job::Column::Id))
        .col(uuid(tool_job::Column::ProjectId))
        .col(uuid(tool_job::Column::ArticleId))
        .col(text_null(tool_job::Column::RequestKey))
        .col(text(tool_job::Column::WriterId))
        .col(text(tool_job::Column::Description))
        .col(integer_null(tool_job::Column::Height))
        .col(integer(tool_job::Column::Revision))
        .col(text(tool_job::Column::State))
        .col(text_null(tool_job::Column::Error))
        .col(json_binary(tool_job::Column::Checks))
        .col(integer_null(tool_job::Column::SavedRevision))
        .col(text_null(tool_job::Column::Model))
        .col(big_integer_null(tool_job::Column::InputTokens))
        .col(big_integer_null(tool_job::Column::OutputTokens))
        .col(timestamp_with_time_zone(tool_job::Column::RequestedAt))
        .col(timestamp_with_time_zone_null(tool_job::Column::StartedAt))
        .col(timestamp_with_time_zone_null(tool_job::Column::FinishedAt))
        .foreign_key(&mut of_article)
        .check(limit(
            "content_tool_jobs_state",
            "state IN ('queued', 'running') AND finished_at IS NULL OR state = 'done' AND finished_at IS NOT NULL AND saved_revision IS NOT NULL AND error IS NULL OR state = 'failed' AND finished_at IS NOT NULL AND error IS NOT NULL",
        ))
        .check(limit("content_tool_jobs_height", "height BETWEEN 120 AND 2000"))
        .check(limit("content_tool_jobs_revision", "revision >= 1"))
        .to_owned();
    create_workspace_table(manager, jobs).await?;
    let mut one_at_work = Index::create()
        .unique()
        .name("content_tool_jobs_at_work")
        .table(tool_job::Entity)
        .col(tool_job::Column::ArticleId)
        .to_owned();
    one_at_work.and_where(Expr::col(tool_job::Column::State).is_in(["queued", "running"]));
    manager.create_index(one_at_work).await?;
    let one_per_request = Index::create()
        .unique()
        .name("content_tool_jobs_request")
        .table(tool_job::Entity)
        .col(tool_job::Column::ArticleId)
        .col(tool_job::Column::RequestKey)
        .to_owned();
    manager.create_index(one_per_request).await?;
    let latest = Index::create()
        .name("content_tool_jobs_latest")
        .table(tool_job::Entity)
        .col(tool_job::Column::ArticleId)
        .col(tool_job::Column::RequestedAt)
        .col(tool_job::Column::Id)
        .to_owned();
    manager.create_index(latest).await?;
    let by_workspace = Index::create()
        .name("content_tool_jobs_by_workspace")
        .table(tool_job::Entity)
        .col(tool_job::Column::WorkspaceId)
        .to_owned();
    manager.create_index(by_workspace).await
}

struct CreateSite;

impl MigrationName for CreateSite {
    fn name(&self) -> &'static str {
        "m0005_site"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateSite {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let sites = Table::create()
            .table(site::Entity)
            .col(pk_uuid(site::Column::ProjectId))
            .col(integer(site::Column::Revision))
            .col(text_null(site::Column::ArticleAddress))
            .col(boolean(site::Column::IndexNow))
            .col(text_null(site::Column::IndexNowKey))
            .col(timestamp_with_time_zone(site::Column::CreatedAt))
            .col(timestamp_with_time_zone(site::Column::UpdatedAt))
            .check(limit("content_sites_revision", "revision >= 1"))
            .check(limit(
                "content_sites_address",
                "article_address LIKE '%{slug}%'",
            ))
            .check(limit(
                "content_sites_index_now",
                "NOT index_now OR article_address IS NOT NULL AND index_now_key IS NOT NULL",
            ))
            .to_owned();
        create_workspace_table(manager, sites).await?;
        let by_workspace = Index::create()
            .name("content_sites_by_workspace")
            .table(site::Entity)
            .col(site::Column::WorkspaceId)
            .to_owned();
        manager.create_index(by_workspace).await
    }
}

struct CreateWebhooks;

impl MigrationName for CreateWebhooks {
    fn name(&self) -> &'static str {
        "m0006_webhooks"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateWebhooks {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create_webhooks(manager).await?;
        create_deliveries(manager).await
    }
}

async fn create_webhooks(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    let webhooks = Table::create()
        .table(webhook::Entity)
        .col(pk_uuid(webhook::Column::Id))
        .col(uuid(webhook::Column::ProjectId))
        .col(integer_null(webhook::Column::Slot))
        .col(text(webhook::Column::Url))
        .col(blob_null(webhook::Column::SealedSecret))
        .col(boolean(webhook::Column::Enabled))
        .col(timestamp_with_time_zone_null(webhook::Column::RemovedAt))
        .col(timestamp_with_time_zone(webhook::Column::CreatedAt))
        .col(timestamp_with_time_zone(webhook::Column::UpdatedAt))
        .check(limit("content_webhooks_slot", "slot BETWEEN 1 AND 10"))
        .check(limit(
            "content_webhooks_removed",
            "removed_at IS NULL AND slot IS NOT NULL AND sealed_secret IS NOT NULL OR removed_at IS NOT NULL AND slot IS NULL AND sealed_secret IS NULL AND NOT enabled",
        ))
        .to_owned();
    create_workspace_table(manager, webhooks).await?;
    let one_per_slot = Index::create()
        .unique()
        .name("content_webhooks_slots")
        .table(webhook::Entity)
        .col(webhook::Column::ProjectId)
        .col(webhook::Column::Slot)
        .to_owned();
    manager.create_index(one_per_slot).await?;
    let oldest = Index::create()
        .name("content_webhooks_oldest")
        .table(webhook::Entity)
        .col(webhook::Column::ProjectId)
        .col(webhook::Column::CreatedAt)
        .col(webhook::Column::Id)
        .to_owned();
    manager.create_index(oldest).await?;
    let by_workspace = Index::create()
        .name("content_webhooks_by_workspace")
        .table(webhook::Entity)
        .col(webhook::Column::WorkspaceId)
        .to_owned();
    manager.create_index(by_workspace).await
}

async fn create_deliveries(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    let mut to_webhook = ForeignKey::create()
        .name("content_deliveries_to_webhook")
        .from(delivery::Entity, delivery::Column::WebhookId)
        .to(webhook::Entity, webhook::Column::Id)
        .on_delete(ForeignKeyAction::Restrict)
        .to_owned();
    let mut of_article = ForeignKey::create()
        .name("content_deliveries_of_article")
        .from(delivery::Entity, delivery::Column::ArticleId)
        .to(article::Entity, article::Column::Id)
        .on_delete(ForeignKeyAction::Restrict)
        .to_owned();
    let deliveries = Table::create()
        .table(delivery::Entity)
        .col(pk_uuid(delivery::Column::Id))
        .col(uuid(delivery::Column::ProjectId))
        .col(uuid(delivery::Column::WebhookId))
        .col(uuid(delivery::Column::ArticleId))
        .col(text(delivery::Column::Event))
        .col(integer(delivery::Column::Revision))
        .col(text(delivery::Column::State))
        .col(integer(delivery::Column::Attempts))
        .col(timestamp_with_time_zone(delivery::Column::AvailableAt))
        .col(integer_null(delivery::Column::ResponseStatus))
        .col(text_null(delivery::Column::Error))
        .col(timestamp_with_time_zone_null(delivery::Column::DeliveredAt))
        .col(timestamp_with_time_zone(delivery::Column::CreatedAt))
        .col(timestamp_with_time_zone(delivery::Column::UpdatedAt))
        .foreign_key(&mut to_webhook)
        .foreign_key(&mut of_article)
        .check(limit(
            "content_deliveries_event",
            "event IN ('article.published', 'article.unpublished')",
        ))
        .check(limit(
            "content_deliveries_state",
            "state IN ('queued', 'sending') AND delivered_at IS NULL OR state = 'delivered' AND delivered_at IS NOT NULL AND error IS NULL OR state = 'failed' AND delivered_at IS NULL AND error IS NOT NULL",
        ))
        .check(limit("content_deliveries_revision", "revision >= 1"))
        .check(limit("content_deliveries_attempts", "attempts >= 0"))
        .to_owned();
    create_workspace_table(manager, deliveries).await?;
    let latest = Index::create()
        .name("content_deliveries_latest")
        .table(delivery::Entity)
        .col(delivery::Column::WebhookId)
        .col(delivery::Column::CreatedAt)
        .col(delivery::Column::Id)
        .to_owned();
    manager.create_index(latest).await?;
    let of_article = Index::create()
        .name("content_deliveries_by_article")
        .table(delivery::Entity)
        .col(delivery::Column::ArticleId)
        .to_owned();
    manager.create_index(of_article).await?;
    let by_workspace = Index::create()
        .name("content_deliveries_by_workspace")
        .table(delivery::Entity)
        .col(delivery::Column::WorkspaceId)
        .to_owned();
    manager.create_index(by_workspace).await
}
