// SPDX-License-Identifier: Apache-2.0
//! What answered at the addresses that texts lead to, and how many were tried in an hour.

use ever_pinler_db::{DbErr, create_workspace_table};
use sea_orm::sea_query::{Index, Table};
use sea_orm_migration::schema::{
    integer, integer_null, text, text_null, timestamp_with_time_zone,
    timestamp_with_time_zone_null, uuid,
};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};

use super::limit;
use crate::tables::{link, link_count};

pub(super) struct CreateLinks;

impl MigrationName for CreateLinks {
    fn name(&self) -> &'static str {
        "m0002_links"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateLinks {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        use link::Column as C;
        use link_count::Column as N;
        let links = Table::create()
            .table(link::Entity)
            .col(uuid(C::ProjectId))
            .col(text(C::AddressKey))
            .col(text(C::Address))
            .col(timestamp_with_time_zone(C::AskedAt))
            .col(uuid(C::TryId))
            .col(timestamp_with_time_zone_null(C::LaterAt))
            .col(text_null(C::State))
            .col(integer_null(C::Status))
            .col(text_null(C::WhyNot))
            .col(text_null(C::LedTo))
            .col(timestamp_with_time_zone_null(C::TriedAt))
            .check(limit(
                "templates_links_state",
                "state IN ('works', 'gone', 'unclear', 'not-reached', 'not-opened')",
            ))
            .check(limit(
                "templates_links_why_not",
                "(why_not IS NULL) = (state IS DISTINCT FROM 'not-reached') AND (led_to IS NULL OR why_not IS NOT NULL)",
            ))
            .check(limit(
                "templates_links_tried",
                "(state IS NULL) = (tried_at IS NULL) AND (status IS NULL OR state IS NOT NULL)",
            ))
            .primary_key(
                Index::create()
                    .col(C::WorkspaceId)
                    .col(C::ProjectId)
                    .col(C::AddressKey),
            )
            .to_owned();
        create_workspace_table(manager, links).await?;
        let of_a_try = Index::create()
            .name("templates_links_of_a_try")
            .table(link::Entity)
            .col(C::WorkspaceId)
            .col(C::TryId)
            .to_owned();
        manager.create_index(of_a_try).await?;

        let counts = Table::create()
            .table(link_count::Entity)
            .col(uuid(N::ProjectId))
            .col(text(N::Host))
            .col(timestamp_with_time_zone(N::Since))
            .col(integer(N::Tries))
            .check(limit("templates_link_counts_tries", "tries >= 0"))
            .primary_key(
                Index::create()
                    .col(N::WorkspaceId)
                    .col(N::ProjectId)
                    .col(N::Host),
            )
            .to_owned();
        create_workspace_table(manager, counts).await
    }
}
