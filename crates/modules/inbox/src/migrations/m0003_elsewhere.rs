// SPDX-License-Identifier: Apache-2.0
//! Which records of other parts show in the inbox.

use ever_pinler_db::{DbErr, create_workspace_table};
use sea_orm::sea_query::{ConditionalStatement as _, Expr, ExprTrait as _, Index, Table};
use sea_orm_migration::schema::{boolean, text, timestamp_with_time_zone, uuid, uuid_null};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};

use crate::tables::elsewhere;

pub(super) struct CreateElsewhere;

impl MigrationName for CreateElsewhere {
    fn name(&self) -> &'static str {
        "m0003_elsewhere"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateElsewhere {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        use elsewhere::Column as C;
        let records = Table::create()
            .table(elsewhere::Entity)
            .col(uuid(C::ProjectId))
            .col(text(C::Module))
            .col(text(C::Kind))
            .col(uuid(C::RecordId))
            .col(uuid_null(C::ContactId))
            .col(boolean(C::Waits))
            .col(timestamp_with_time_zone(C::ChangedAt))
            .primary_key(
                Index::create()
                    .col(C::WorkspaceId)
                    .col(C::ProjectId)
                    .col(C::Module)
                    .col(C::Kind)
                    .col(C::RecordId),
            )
            .to_owned();
        create_workspace_table(manager, records).await?;
        let by_change = Index::create()
            .name("inbox_elsewhere_by_change")
            .table(elsewhere::Entity)
            .col(C::WorkspaceId)
            .col(C::ProjectId)
            .col(C::Waits)
            .col(C::ChangedAt)
            .to_owned();
        manager.create_index(by_change).await?;
        let of_a_contact = Index::create()
            .name("inbox_elsewhere_of_a_contact")
            .table(elsewhere::Entity)
            .col(C::WorkspaceId)
            .col(C::ContactId)
            .and_where(Expr::col(C::ContactId).is_not_null())
            .to_owned();
        manager.create_index(of_a_contact).await
    }
}
