// SPDX-License-Identifier: Apache-2.0
//! The keys sites sign people up with, and the sign-ups that were taken under a name.

use ever_pinler_db::{DbErr, create_workspace_table, reference_to_workspace};
use sea_orm::sea_query::{ColumnType, Index, Table};
use sea_orm_migration::schema::{
    array, blob, boolean, json_binary, json_binary_null, text, text_null, timestamp_with_time_zone,
    timestamp_with_time_zone_null, uuid, uuid_uniq,
};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};

use super::limit;
use crate::tables::{key_route, request, signup_key, signup_key_audience};

pub(super) struct CreateKeys;

impl MigrationName for CreateKeys {
    fn name(&self) -> &'static str {
        "m0003_keys"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateKeys {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create_keys(manager).await?;
        create_key_audiences(manager).await?;
        create_routes(manager).await?;
        create_requests(manager).await
    }
}

async fn create_keys(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use signup_key::Column as C;
    let keys = Table::create()
        .table(signup_key::Entity)
        .col(uuid(C::Id))
        .col(uuid(C::ProjectId))
        .col(text(C::Name))
        .col(text(C::Prefix))
        .col(text(C::Environment))
        .col(boolean(C::OwnAddresses))
        .col(array(C::AllowedOrigins, ColumnType::Text))
        .col(array(C::DefaultTags, ColumnType::Text))
        .col(json_binary(C::Fields))
        .col(json_binary(C::CreatedBy))
        .col(timestamp_with_time_zone(C::CreatedAt))
        .col(timestamp_with_time_zone_null(C::EndsAt))
        .col(json_binary_null(C::RevokedBy))
        .col(timestamp_with_time_zone_null(C::RevokedAt))
        .col(timestamp_with_time_zone_null(C::LastUsedAt))
        .check(limit(
            "subscribers_signup_keys_name",
            "char_length(name) BETWEEN 1 AND 80",
        ))
        .check(limit(
            "subscribers_signup_keys_environment",
            "environment IN ('live', 'test')",
        ))
        .check(limit("subscribers_signup_keys_end", "ends_at > created_at"))
        .check(limit(
            "subscribers_signup_keys_revoked",
            "(revoked_by IS NULL) = (revoked_at IS NULL)",
        ))
        .primary_key(Index::create().col(C::WorkspaceId).col(C::Id))
        .to_owned();
    create_workspace_table(manager, keys).await?;
    let in_order = Index::create()
        .name("subscribers_signup_keys_in_order")
        .table(signup_key::Entity)
        .col(C::WorkspaceId)
        .col(C::ProjectId)
        .col(C::CreatedAt)
        .to_owned();
    manager.create_index(in_order).await
}

async fn create_key_audiences(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use signup_key_audience::Column as C;
    let reached = Table::create()
        .table(signup_key_audience::Entity)
        .col(uuid(C::KeyId))
        .col(uuid(C::AudienceId))
        .primary_key(
            Index::create()
                .col(C::WorkspaceId)
                .col(C::KeyId)
                .col(C::AudienceId),
        )
        .to_owned();
    create_workspace_table(manager, reached).await?;
    let of_audience = Index::create()
        .name("subscribers_signup_key_audiences_of_audience")
        .table(signup_key_audience::Entity)
        .col(C::WorkspaceId)
        .col(C::AudienceId)
        .to_owned();
    manager.create_index(of_audience).await
}

async fn create_routes(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use key_route::Column as C;
    let routes = Table::create()
        .table(key_route::Entity)
        .col(blob(C::Digest).primary_key())
        .col(uuid_uniq(C::KeyId))
        .col(uuid(C::WorkspaceId))
        .foreign_key(&mut reference_to_workspace("subscribers_key_routes"))
        .check(limit(
            "subscribers_key_routes_digest",
            "octet_length(digest) = 32",
        ))
        .to_owned();
    manager.create_table(routes).await?;
    let of_workspace = Index::create()
        .name("subscribers_key_routes_of_workspace")
        .table(key_route::Entity)
        .col(C::WorkspaceId)
        .to_owned();
    manager.create_index(of_workspace).await
}

async fn create_requests(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use request::Column as C;
    let requests = Table::create()
        .table(request::Entity)
        .col(uuid(C::CallerId))
        .col(text(C::Name))
        .col(blob(C::Content))
        .col(text_null(C::Outcome))
        .col(timestamp_with_time_zone(C::CreatedAt))
        .col(timestamp_with_time_zone(C::KeepUntil))
        .check(limit(
            "subscribers_requests_name",
            "char_length(name) BETWEEN 1 AND 200",
        ))
        .check(limit(
            "subscribers_requests_content",
            "octet_length(content) = 32",
        ))
        .primary_key(
            Index::create()
                .col(C::WorkspaceId)
                .col(C::CallerId)
                .col(C::Name),
        )
        .to_owned();
    create_workspace_table(manager, requests).await?;
    let ending = Index::create()
        .name("subscribers_requests_ending")
        .table(request::Entity)
        .col(C::WorkspaceId)
        .col(C::KeepUntil)
        .to_owned();
    manager.create_index(ending).await
}
