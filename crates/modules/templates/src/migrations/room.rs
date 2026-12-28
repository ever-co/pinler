// SPDX-License-Identifier: Apache-2.0
//! What each draft and each saved version takes, and the reference that keeps an approved version.

use ever_pinler_db::DbErr;
use sea_orm::ConnectionTrait as _;
use sea_orm::sea_query::{
    ColumnDef, ForeignKey, ForeignKeyAction, Index, IntoTableRef, Table, TableAlterStatement,
};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};

use crate::tables::{approval, text, version, version_picture};

pub(super) struct AddRoom;

impl MigrationName for AddRoom {
    fn name(&self) -> &'static str {
        "m0003_room"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for AddRoom {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        use version::Column as C;
        manager.alter_table(with_size(text::Entity)).await?;
        manager.alter_table(with_size(version::Entity)).await?;
        let database = manager.get_connection();
        database.execute_unprepared(SIZES_OF_DRAFTS).await?;
        database.execute_unprepared(SIZES_OF_VERSIONS).await?;
        let of_workspace = Index::create()
            .name("templates_versions_room")
            .table(version::Entity)
            .col(C::WorkspaceId)
            .col(C::Size)
            .to_owned();
        manager.create_index(of_workspace).await?;
        let one_id = Index::create()
            .name("templates_versions_one_id")
            .table(version::Entity)
            .col(C::Id)
            .unique()
            .to_owned();
        manager.create_index(one_id).await?;
        // By the id alone, so a workspace that moves does not break them half way. It refuses as any reference does:
        // `RESTRICT` answers with an error of its own, which `sql_err` does not know.
        let approved = ForeignKey::create()
            .name("templates_approvals_version")
            .from(approval::Entity, approval::Column::VersionId)
            .to(version::Entity, C::Id)
            .on_delete(ForeignKeyAction::NoAction)
            .to_owned();
        manager.create_foreign_key(approved).await?;
        let shows = ForeignKey::create()
            .name("templates_version_pictures_version")
            .from(version_picture::Entity, version_picture::Column::VersionId)
            .to(version::Entity, C::Id)
            .on_delete(ForeignKeyAction::Cascade)
            .to_owned();
        manager.create_foreign_key(shows).await
    }
}

fn with_size(table: impl IntoTableRef) -> TableAlterStatement {
    let mut size = ColumnDef::new(version::Column::Size);
    size.integer().not_null().default(0);
    Table::alter().table(table).add_column(size).to_owned()
}

/// What the rows take that are there already, nearly as the module counts it.
const SIZES_OF_DRAFTS: &str = "UPDATE templates_texts SET size = 500 + octet_length(subject::text) + octet_length(preview::text) \
     + octet_length(blocks::text)";
const SIZES_OF_VERSIONS: &str = "UPDATE templates_versions SET size = 500 + octet_length(subject::text) + octet_length(preview::text) \
     + octet_length(blocks::text) + coalesce(octet_length(findings::text), 0)";
