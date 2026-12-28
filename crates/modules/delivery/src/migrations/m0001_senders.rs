// SPDX-License-Identifier: Apache-2.0
//! The domains, the senders with what pauses them, and the settings of a project.

use ever_pinler_db::{DbErr, create_workspace_table};
use sea_orm::sea_query::{
    ConditionalStatement as _, Expr, ExprTrait as _, ForeignKey, ForeignKeyAction, Index, Table,
};
use sea_orm_migration::schema::{
    boolean, integer, integer_null, json_binary, small_integer, text, text_null,
    timestamp_with_time_zone, timestamp_with_time_zone_null, uuid, uuid_null,
};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};

use super::limit;
use crate::tables::{domain, sender, sender_pause, settings};

pub(super) struct CreateSenders;

impl MigrationName for CreateSenders {
    fn name(&self) -> &'static str {
        "m0001_senders"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateSenders {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create_domains(manager).await?;
        create_senders(manager).await?;
        create_pauses(manager).await?;
        create_settings(manager).await
    }
}

async fn create_domains(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use domain::Column as C;
    let domains = Table::create()
        .table(domain::Entity)
        .col(uuid(C::Id))
        .col(uuid(C::ProjectId))
        .col(text(C::Name))
        .col(text(C::Plugin))
        .col(uuid(C::AccountId))
        .col(text(C::State))
        .col(json_binary(C::Records))
        .col(text_null(C::DkimSelector))
        .col(timestamp_with_time_zone_null(C::MissedSince))
        .col(timestamp_with_time_zone_null(C::CheckedAt))
        .col(timestamp_with_time_zone_null(C::NextCheckAt))
        .col(timestamp_with_time_zone_null(C::ProvenAt))
        .col(small_integer(C::Reminded))
        .col(json_binary(C::AddedBy))
        .col(timestamp_with_time_zone(C::CreatedAt))
        .col(integer(C::Turn))
        .primary_key(Index::create().col(C::WorkspaceId).col(C::Id))
        .check(limit(
            "delivery_domains_name",
            "length(name) BETWEEN 3 AND 253",
        ))
        .check(limit(
            "delivery_domains_state",
            "state IN ('waiting', 'proven', 'broken') AND (state = 'waiting') = (proven_at IS NULL)",
        ))
        .check(limit(
            "delivery_domains_records",
            "jsonb_typeof(records) = 'array'",
        ))
        .check(limit("delivery_domains_reminded", "reminded >= 0"))
        .to_owned();
    create_workspace_table(manager, domains).await?;
    let one_an_account = Index::create()
        .name("delivery_domains_one_an_account")
        .table(domain::Entity)
        .col(C::WorkspaceId)
        .col(C::ProjectId)
        .col(C::Name)
        .col(C::AccountId)
        .unique()
        .to_owned();
    manager.create_index(one_an_account).await?;
    // What a sender names of its domain, so that it is one of its own project and of its own connection.
    let of_a_sender = Index::create()
        .name("delivery_domains_of_a_sender")
        .table(domain::Entity)
        .col(C::WorkspaceId)
        .col(C::ProjectId)
        .col(C::AccountId)
        .col(C::Id)
        .unique()
        .to_owned();
    manager.create_index(of_a_sender).await
}

async fn create_senders(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use domain::Column as D;
    use sender::Column as C;
    // A sender whose workspace moves goes along with its domain, and no domain goes while a sender writes from it.
    let mut writes_from = ForeignKey::create()
        .name("delivery_senders_domain")
        .from_tbl(sender::Entity)
        .from_col(C::WorkspaceId)
        .from_col(C::ProjectId)
        .from_col(C::AccountId)
        .from_col(C::DomainId)
        .to_tbl(domain::Entity)
        .to_col(D::WorkspaceId)
        .to_col(D::ProjectId)
        .to_col(D::AccountId)
        .to_col(D::Id)
        .on_update(ForeignKeyAction::Cascade)
        .to_owned();
    let senders = Table::create()
        .table(sender::Entity)
        .col(uuid(C::Id))
        .col(uuid(C::ProjectId))
        .col(text(C::Name))
        .col(text(C::Address))
        .col(text_null(C::ReplyTo))
        .col(text_null(C::Company))
        .col(text_null(C::PostalAddress))
        .col(text_null(C::PrivacyPage))
        .col(text_null(C::Plugin))
        .col(uuid_null(C::AccountId))
        .col(uuid_null(C::DomainId))
        .col(json_binary(C::Uses))
        .col(json_binary(C::Hours))
        .col(text_null(C::TimeZone))
        .col(integer_null(C::MostADay))
        .col(boolean(C::CountClicks))
        .col(text(C::State))
        .col(text(C::Mark))
        .col(boolean(C::IsDefault))
        .col(timestamp_with_time_zone(C::CreatedAt))
        .col(timestamp_with_time_zone(C::UpdatedAt))
        .col(timestamp_with_time_zone_null(C::DeletedAt))
        .col(integer(C::Turn))
        .primary_key(Index::create().col(C::WorkspaceId).col(C::Id))
        .foreign_key(&mut writes_from)
        .check(limit(
            "delivery_senders_name",
            "length(name) BETWEEN 1 AND 80",
        ))
        .check(limit(
            "delivery_senders_address",
            "length(address) <= 254 AND length(reply_to) <= 254",
        ))
        .check(limit(
            "delivery_senders_one_form",
            "address = lower(address) AND reply_to = lower(reply_to)",
        ))
        .check(limit(
            "delivery_senders_account",
            "(plugin IS NULL) = (account_id IS NULL) AND (domain_id IS NULL OR account_id IS NOT NULL)",
        ))
        .check(limit(
            "delivery_senders_uses",
            "jsonb_typeof(uses) = 'array' AND uses <> '[]'",
        ))
        .check(limit("delivery_senders_most_a_day", "most_a_day > 0"))
        .check(limit(
            "delivery_senders_hours",
            "jsonb_typeof(hours) = 'object' AND hours -> 'service' IS NULL",
        ))
        .check(limit(
            "delivery_senders_state",
            "state IN ('testing', 'open')",
        ))
        .check(limit("delivery_senders_mark", "mark ~ '^[0-9a-f]{64}$'"))
        .check(limit(
            "delivery_senders_deleted",
            "deleted_at IS NULL OR (NOT is_default AND domain_id IS NULL)",
        ))
        .to_owned();
    create_workspace_table(manager, senders).await?;
    index_senders(manager).await
}

async fn index_senders(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use sender::Column as C;
    let one_an_address = Index::create()
        .name("delivery_senders_one_an_address")
        .table(sender::Entity)
        .col(C::WorkspaceId)
        .col(C::ProjectId)
        .col(C::Address)
        .and_where(Expr::col(C::DeletedAt).is_null())
        .unique()
        .to_owned();
    manager.create_index(one_an_address).await?;
    let one_default = Index::create()
        .name("delivery_senders_one_default")
        .table(sender::Entity)
        .col(C::WorkspaceId)
        .col(C::ProjectId)
        .and_where(Expr::col(C::IsDefault).eq(true))
        .unique()
        .to_owned();
    manager.create_index(one_default).await?;
    let by_domain = Index::create()
        .name("delivery_senders_by_domain")
        .table(sender::Entity)
        .col(C::WorkspaceId)
        .col(C::DomainId)
        .and_where(Expr::col(C::DomainId).is_not_null())
        .to_owned();
    manager.create_index(by_domain).await
}

async fn create_pauses(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use sender_pause::Column as C;
    let mut of_a_sender = ForeignKey::create()
        .name("delivery_sender_pauses_sender")
        .from(sender_pause::Entity, (C::WorkspaceId, C::SenderId))
        .to(
            sender::Entity,
            (sender::Column::WorkspaceId, sender::Column::Id),
        )
        .on_update(ForeignKeyAction::Cascade)
        .to_owned();
    let pauses = Table::create()
        .table(sender_pause::Entity)
        .col(uuid(C::Id))
        .col(uuid(C::SenderId))
        .col(text(C::Because))
        .col(text_null(C::Note))
        .col(json_binary(C::PausedBy))
        .col(timestamp_with_time_zone(C::PausedAt))
        .primary_key(Index::create().col(C::WorkspaceId).col(C::Id))
        .foreign_key(&mut of_a_sender)
        .check(limit(
            "delivery_sender_pauses_because",
            "because IN ('by-hand', 'bounces', 'complaints', 'domain', 'login')",
        ))
        .to_owned();
    create_workspace_table(manager, pauses).await?;
    let one_a_reason = Index::create()
        .name("delivery_sender_pauses_one_a_reason")
        .table(sender_pause::Entity)
        .col(C::WorkspaceId)
        .col(C::SenderId)
        .col(C::Because)
        .unique()
        .to_owned();
    manager.create_index(one_a_reason).await
}

async fn create_settings(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use settings::Column as C;
    let settings = Table::create()
        .table(settings::Entity)
        .col(uuid(C::ProjectId))
        .col(boolean(C::LeaveOutShared))
        .col(json_binary(C::Hours))
        .col(json_binary(C::ChangedBy))
        .col(timestamp_with_time_zone(C::ChangedAt))
        .primary_key(Index::create().col(C::WorkspaceId).col(C::ProjectId))
        .check(limit(
            "delivery_settings_hours",
            "jsonb_typeof(hours) = 'object' AND hours -> 'service' IS NULL",
        ))
        .to_owned();
    create_workspace_table(manager, settings).await
}
