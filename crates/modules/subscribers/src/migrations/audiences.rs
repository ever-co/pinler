// SPDX-License-Identifier: Apache-2.0
//! The audiences, the texts people agree to and who said yes to those.

use ever_pinler_db::{DbErr, create_workspace_table, reference_to_workspace};
use sea_orm::sea_query::{Index, Table};
use sea_orm_migration::schema::{
    boolean, integer, json_binary, text, text_null, timestamp_with_time_zone,
    timestamp_with_time_zone_null, uuid, uuid_null, uuid_uniq,
};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};

use super::limit;
use crate::tables::{audience, audience_route, consent_approval, consent_text};

pub(super) struct CreateAudiences;

impl MigrationName for CreateAudiences {
    fn name(&self) -> &'static str {
        "m0001_audiences"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateAudiences {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create_audiences(manager).await?;
        create_routes(manager).await?;
        create_texts(manager).await?;
        create_approvals(manager).await
    }
}

async fn create_audiences(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use audience::Column as C;
    let audiences = Table::create()
        .table(audience::Entity)
        .col(uuid(C::Id))
        .col(uuid(C::ProjectId))
        .col(text(C::PublicId))
        .col(text(C::Slug))
        .col(text(C::Name))
        .col(text_null(C::Product))
        .col(text(C::Purpose))
        .col(text(C::Environment))
        .col(text(C::Language))
        .col(text(C::OptIn))
        .col(json_binary(C::OptInBy))
        .col(timestamp_with_time_zone(C::OptInAt))
        .col(uuid_null(C::SenderId))
        .col(boolean(C::Welcome))
        .col(boolean(C::PublicCount))
        .col(timestamp_with_time_zone_null(C::ClosedAt))
        .col(integer(C::Revision))
        .col(json_binary(C::CreatedBy))
        .col(timestamp_with_time_zone(C::CreatedAt))
        .col(json_binary(C::ChangedBy))
        .col(timestamp_with_time_zone(C::ChangedAt))
        .check(limit(
            "subscribers_audiences_slug",
            "slug ~ '^[a-z0-9]+(-[a-z0-9]+)*$' AND char_length(slug) <= 80",
        ))
        .check(limit(
            "subscribers_audiences_name",
            "char_length(name) BETWEEN 1 AND 120",
        ))
        .check(limit(
            "subscribers_audiences_product",
            "char_length(product) BETWEEN 1 AND 80",
        ))
        .check(limit(
            "subscribers_audiences_purpose",
            "purpose IN ('newsletter', 'waitlist', 'demo', 'updates')",
        ))
        .check(limit(
            "subscribers_audiences_environment",
            "environment IN ('live', 'test')",
        ))
        .check(limit(
            "subscribers_audiences_opt_in",
            "opt_in IN ('double', 'single')",
        ))
        .check(limit("subscribers_audiences_revision", "revision >= 1"))
        .primary_key(Index::create().col(C::WorkspaceId).col(C::Id))
        .to_owned();
    create_workspace_table(manager, audiences).await?;
    let one_slug = Index::create()
        .name("subscribers_audiences_one_slug")
        .table(audience::Entity)
        .col(C::WorkspaceId)
        .col(C::ProjectId)
        .col(C::Slug)
        .unique()
        .to_owned();
    manager.create_index(one_slug).await
}

async fn create_routes(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use audience_route::Column as C;
    let routes = Table::create()
        .table(audience_route::Entity)
        .col(text(C::PublicId).primary_key())
        .col(uuid(C::WorkspaceId))
        .col(uuid_uniq(C::AudienceId))
        .foreign_key(&mut reference_to_workspace("subscribers_audience_routes"))
        .to_owned();
    manager.create_table(routes).await?;
    let of_workspace = Index::create()
        .name("subscribers_audience_routes_of_workspace")
        .table(audience_route::Entity)
        .col(C::WorkspaceId)
        .to_owned();
    manager.create_index(of_workspace).await
}

async fn create_texts(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use consent_text::Column as C;
    let texts = Table::create()
        .table(consent_text::Entity)
        .col(uuid(C::Id))
        .col(uuid(C::AudienceId))
        .col(text(C::Language))
        .col(integer(C::Number))
        .col(text(C::Text))
        .col(json_binary(C::CreatedBy))
        .col(timestamp_with_time_zone(C::CreatedAt))
        .check(limit("subscribers_consent_texts_number", "number >= 1"))
        .check(limit(
            "subscribers_consent_texts_text",
            "char_length(text) BETWEEN 1 AND 1000",
        ))
        .primary_key(Index::create().col(C::WorkspaceId).col(C::Id))
        .to_owned();
    create_workspace_table(manager, texts).await?;
    let one_number = Index::create()
        .name("subscribers_consent_texts_one_number")
        .table(consent_text::Entity)
        .col(C::WorkspaceId)
        .col(C::AudienceId)
        .col(C::Language)
        .col(C::Number)
        .unique()
        .to_owned();
    manager.create_index(one_number).await
}

async fn create_approvals(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use consent_approval::Column as C;
    let approvals = Table::create()
        .table(consent_approval::Entity)
        .col(uuid(C::Id))
        .col(uuid(C::TextId))
        .col(json_binary(C::By))
        .col(timestamp_with_time_zone(C::At))
        .col(uuid_null(C::Withdraws))
        .primary_key(Index::create().col(C::WorkspaceId).col(C::Id))
        .to_owned();
    create_workspace_table(manager, approvals).await?;
    let of_text = Index::create()
        .name("subscribers_consent_approvals_of_text")
        .table(consent_approval::Entity)
        .col(C::WorkspaceId)
        .col(C::TextId)
        .to_owned();
    manager.create_index(of_text).await?;
    let taken_back_once = Index::create()
        .name("subscribers_consent_approvals_taken_back_once")
        .table(consent_approval::Entity)
        .col(C::WorkspaceId)
        .col(C::Withdraws)
        .unique()
        .to_owned();
    manager.create_index(taken_back_once).await
}
