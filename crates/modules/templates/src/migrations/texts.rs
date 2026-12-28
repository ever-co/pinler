// SPDX-License-Identifier: Apache-2.0
//! The templates, their drafts, their versions and who said yes to them.

use ever_pinler_db::{DbErr, create_workspace_table};
use sea_orm::sea_query::{
    ColumnType, ConditionalStatement as _, Expr, ExprTrait as _, Index, Table,
};
use sea_orm_migration::schema::{
    array, date_null, integer, json_binary, json_binary_null, text, text_null,
    timestamp_with_time_zone, timestamp_with_time_zone_null, uuid, uuid_null,
};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};

use super::limit;
use crate::tables::{approval, item, text as draft, version, version_picture};

pub(super) struct CreateTexts;

impl MigrationName for CreateTexts {
    fn name(&self) -> &'static str {
        "m0001_texts"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateTexts {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create_items(manager).await?;
        create_drafts(manager).await?;
        create_versions(manager).await?;
        create_version_pictures(manager).await?;
        create_approvals(manager).await
    }
}

async fn create_items(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use item::Column as C;
    let items = Table::create()
        .table(item::Entity)
        .col(uuid(C::Id))
        .col(uuid(C::ProjectId))
        .col(text(C::Kind))
        .col(text(C::Name))
        .col(text(C::NameKey))
        .col(text(C::Description))
        .col(text_null(C::Goal))
        .col(text(C::Language))
        .col(text_null(C::OwnerKind))
        .col(uuid_null(C::OwnerId))
        .col(json_binary_null(C::Origin))
        .col(integer(C::Revision))
        .col(timestamp_with_time_zone_null(C::ArchivedAt))
        .col(json_binary(C::CreatedBy))
        .col(timestamp_with_time_zone(C::CreatedAt))
        .col(json_binary(C::ChangedBy))
        .col(timestamp_with_time_zone(C::ChangedAt))
        .check(limit(
            "templates_items_kind",
            "kind IN ('confirmation', 'welcome', 'e-mail', 'step', 'letter')",
        ))
        .check(limit(
            "templates_items_name",
            "char_length(name) <= 120 AND (owner_id IS NOT NULL OR name <> '')",
        ))
        .check(limit(
            "templates_items_description",
            "char_length(description) <= 500",
        ))
        .check(limit(
            "templates_items_owner",
            "(owner_kind IS NULL) = (owner_id IS NULL)",
        ))
        .check(limit("templates_items_revision", "revision >= 1"))
        .primary_key(Index::create().col(C::WorkspaceId).col(C::Id))
        .to_owned();
    create_workspace_table(manager, items).await?;
    let mut one_name = Index::create()
        .name("templates_items_one_name")
        .table(item::Entity)
        .col(C::WorkspaceId)
        .col(C::ProjectId)
        .col(C::NameKey)
        .unique()
        .to_owned();
    one_name
        .and_where(Expr::col(C::ArchivedAt).is_null())
        .and_where(Expr::col(C::OwnerId).is_null());
    manager.create_index(one_name).await?;
    let mut one_of_owner = Index::create()
        .name("templates_items_one_of_owner")
        .table(item::Entity)
        .col(C::WorkspaceId)
        .col(C::OwnerKind)
        .col(C::OwnerId)
        .col(C::Kind)
        .unique()
        .to_owned();
    one_of_owner.and_where(Expr::col(C::OwnerId).is_not_null());
    manager.create_index(one_of_owner).await?;
    let newest = Index::create()
        .name("templates_items_newest")
        .table(item::Entity)
        .col(C::WorkspaceId)
        .col(C::ProjectId)
        .col(C::ChangedAt)
        .col(C::Id)
        .to_owned();
    manager.create_index(newest).await
}

async fn create_drafts(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use draft::Column as C;
    let drafts = Table::create()
        .table(draft::Entity)
        .col(uuid(C::ItemId))
        .col(text(C::Language))
        .col(json_binary(C::Subject))
        .col(json_binary(C::Preview))
        .col(json_binary(C::Blocks))
        .col(integer(C::Revision))
        .col(uuid_null(C::ApprovedVersionId))
        .col(uuid_null(C::AskedVersionId))
        .col(uuid_null(C::MadeFromVersionId))
        .col(uuid_null(C::SuggestedBy))
        .col(json_binary(C::ChangedBy))
        .col(timestamp_with_time_zone(C::ChangedAt))
        .check(limit("templates_texts_revision", "revision >= 1"))
        .primary_key(
            Index::create()
                .col(C::WorkspaceId)
                .col(C::ItemId)
                .col(C::Language),
        )
        .to_owned();
    create_workspace_table(manager, drafts).await
}

async fn create_versions(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use version::Column as C;
    let versions = Table::create()
        .table(version::Entity)
        .col(uuid(C::Id))
        .col(uuid(C::ItemId))
        .col(text(C::Language))
        .col(integer(C::Number))
        .col(text(C::Purpose))
        .col(json_binary(C::Subject))
        .col(json_binary(C::Preview))
        .col(json_binary(C::Blocks))
        .col(uuid_null(C::BrandId))
        .col(json_binary(C::BrandOwn))
        .col(array(C::Fields, ColumnType::Text))
        .col(text(C::Mark))
        .col(json_binary_null(C::Findings))
        .col(date_null(C::RulesDated))
        .col(text_null(C::Key))
        .col(json_binary(C::CreatedBy))
        .col(timestamp_with_time_zone(C::CreatedAt))
        .check(limit("templates_versions_number", "number >= 1"))
        .check(limit(
            "templates_versions_purpose",
            "purpose IN ('service', 'marketing', 'outreach', 'reply')",
        ))
        .check(limit("templates_versions_mark", "mark ~ '^[0-9a-f]{64}$'"))
        .check(limit(
            "templates_versions_findings",
            "(findings IS NULL) = (rules_dated IS NULL)",
        ))
        .primary_key(Index::create().col(C::WorkspaceId).col(C::Id))
        .to_owned();
    create_workspace_table(manager, versions).await?;
    let one_number = Index::create()
        .name("templates_versions_one_number")
        .table(version::Entity)
        .col(C::WorkspaceId)
        .col(C::ItemId)
        .col(C::Language)
        .col(C::Number)
        .unique()
        .to_owned();
    manager.create_index(one_number).await?;
    let one_save = Index::create()
        .name("templates_versions_one_save")
        .table(version::Entity)
        .col(C::WorkspaceId)
        .col(C::Key)
        .unique()
        .to_owned();
    manager.create_index(one_save).await
}

async fn create_version_pictures(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use version_picture::Column as C;
    let pictures = Table::create()
        .table(version_picture::Entity)
        .col(uuid(C::VersionId))
        .col(uuid(C::PictureId))
        .primary_key(
            Index::create()
                .col(C::WorkspaceId)
                .col(C::VersionId)
                .col(C::PictureId),
        )
        .to_owned();
    create_workspace_table(manager, pictures).await
}

async fn create_approvals(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use approval::Column as C;
    let approvals = Table::create()
        .table(approval::Entity)
        .col(uuid(C::Id))
        .col(uuid(C::VersionId))
        .col(json_binary(C::Covers))
        .col(text(C::Fingerprint))
        .col(json_binary(C::By))
        .col(timestamp_with_time_zone(C::At))
        .col(json_binary_null(C::Source))
        .col(uuid_null(C::Withdraws))
        .check(limit(
            "templates_approvals_fingerprint",
            "fingerprint ~ '^[0-9a-f]{64}$'",
        ))
        .primary_key(Index::create().col(C::WorkspaceId).col(C::Id))
        .to_owned();
    create_workspace_table(manager, approvals).await?;
    let of_version = Index::create()
        .name("templates_approvals_of_version")
        .table(approval::Entity)
        .col(C::WorkspaceId)
        .col(C::VersionId)
        .col(C::At)
        .to_owned();
    manager.create_index(of_version).await
}
