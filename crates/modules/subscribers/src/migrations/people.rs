// SPDX-License-Identifier: Apache-2.0
//! Who is in an audience, the record of what they agreed to and the links they confirm with.

use ever_pinler_db::{DbErr, create_workspace_table, reference_to_workspace};
use sea_orm::sea_query::{
    ColumnType, ConditionalStatement as _, Expr, ExprTrait as _, Index, Table,
};
use sea_orm_migration::schema::{
    array, blob, boolean, boolean_null, integer_null, json_binary, text, text_null,
    timestamp_with_time_zone, timestamp_with_time_zone_null, uuid, uuid_null, uuid_uniq,
};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};

use super::limit;
use crate::tables::{confirm_route, consent_detail, consent_event, membership};

pub(super) struct CreatePeople;

impl MigrationName for CreatePeople {
    fn name(&self) -> &'static str {
        "m0002_people"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreatePeople {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create_memberships(manager).await?;
        create_events(manager).await?;
        create_details(manager).await?;
        create_confirm_routes(manager).await
    }
}

async fn create_memberships(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use membership::Column as C;
    let memberships = Table::create()
        .table(membership::Entity)
        .col(uuid(C::Id))
        .col(uuid(C::ProjectId))
        .col(uuid(C::AudienceId))
        .col(uuid(C::ContactId))
        .col(text_null(C::ListAddress))
        .col(text_null(C::ListName))
        .col(boolean(C::Test))
        .col(text(C::State))
        .col(text_null(C::StateBefore))
        .col(timestamp_with_time_zone(C::Since))
        .col(text_null(C::Language))
        .col(array(C::Tags, ColumnType::Text))
        .col(text_null(C::Intent))
        .col(text_null(C::Edition))
        .col(text_null(C::SourceSite))
        .col(text_null(C::SourceForm))
        .col(timestamp_with_time_zone_null(C::FirstSubscribedAt))
        .col(timestamp_with_time_zone_null(C::ConfirmedAt))
        .col(timestamp_with_time_zone_null(C::UnsubscribedAt))
        .col(text_null(C::UnsubscribeReason))
        .col(timestamp_with_time_zone_null(C::WelcomeAt))
        .col(text_null(C::ExternalRef))
        .col(timestamp_with_time_zone(C::CreatedAt))
        .col(timestamp_with_time_zone(C::ChangedAt))
        .check(limit(
            "subscribers_memberships_state",
            "state IN ('pending', 'subscribed', 'unsubscribed', 'bounced', 'complained', 'archived', 'ineligible')",
        ))
        .check(limit(
            "subscribers_memberships_state_before",
            "state_before <> state",
        ))
        .check(limit(
            "subscribers_memberships_subscribed",
            "state <> 'subscribed' OR first_subscribed_at IS NOT NULL",
        ))
        .check(limit(
            "subscribers_memberships_left",
            "state <> 'unsubscribed' OR unsubscribed_at IS NOT NULL",
        ))
        .check(limit(
            "subscribers_memberships_reason",
            "char_length(unsubscribe_reason) <= 1000",
        ))
        .primary_key(Index::create().col(C::WorkspaceId).col(C::Id))
        .to_owned();
    create_workspace_table(manager, memberships).await?;
    let one_each = Index::create()
        .name("subscribers_memberships_one_each")
        .table(membership::Entity)
        .col(C::WorkspaceId)
        .col(C::AudienceId)
        .col(C::ContactId)
        .unique()
        .to_owned();
    manager.create_index(one_each).await?;
    let of_person = Index::create()
        .name("subscribers_memberships_of_person")
        .table(membership::Entity)
        .col(C::WorkspaceId)
        .col(C::ContactId)
        .to_owned();
    manager.create_index(of_person).await?;
    let by_state = Index::create()
        .name("subscribers_memberships_by_state")
        .table(membership::Entity)
        .col(C::WorkspaceId)
        .col(C::AudienceId)
        .col(C::State)
        .col(C::Id)
        .to_owned();
    manager.create_index(by_state).await?;
    let newest = Index::create()
        .name("subscribers_memberships_newest")
        .table(membership::Entity)
        .col(C::WorkspaceId)
        .col(C::ProjectId)
        .col(C::CreatedAt)
        .col(C::Id)
        .to_owned();
    manager.create_index(newest).await
}

async fn create_events(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use consent_event::Column as C;
    let events = Table::create()
        .table(consent_event::Entity)
        .col(uuid(C::Id))
        .col(uuid(C::ProjectId))
        .col(uuid_null(C::AudienceId))
        .col(uuid_null(C::MembershipId))
        .col(uuid(C::Person))
        .col(text(C::Kind))
        .col(timestamp_with_time_zone(C::At))
        .col(timestamp_with_time_zone(C::NotedAt))
        .col(text_null(C::State))
        .col(text_null(C::Outcome))
        .col(text_null(C::Method))
        .col(uuid_null(C::TextId))
        .col(boolean_null(C::SetAtStart))
        .col(text_null(C::RecordKind))
        .col(uuid_null(C::RecordId))
        .col(integer_null(C::RecordVersion))
        .col(uuid_null(C::KeyId))
        .col(uuid_null(C::SignupEventId))
        .col(json_binary(C::Actor))
        .check(limit(
            "subscribers_consent_events_kind",
            "kind IN ('signup', 'confirmation', 'unsubscribe', 'import', 'operator', 'suppression', 'erasure')",
        ))
        .check(limit(
            "subscribers_consent_events_outcome",
            "(kind = 'signup') = (outcome IS NOT NULL)",
        ))
        .check(limit(
            "subscribers_consent_events_confirmation",
            "kind <> 'confirmation' OR (audience_id IS NOT NULL AND membership_id IS NOT NULL AND state = 'subscribed')",
        ))
        .check(limit(
            "subscribers_consent_events_record",
            "(record_kind IS NULL) = (record_id IS NULL)",
        ))
        .primary_key(Index::create().col(C::WorkspaceId).col(C::Id))
        .to_owned();
    create_workspace_table(manager, events).await?;
    let of_person = Index::create()
        .name("subscribers_consent_events_of_person")
        .table(consent_event::Entity)
        .col(C::WorkspaceId)
        .col(C::Person)
        .col(C::At)
        .to_owned();
    manager.create_index(of_person).await?;
    let mut confirmed_once = Index::create()
        .name("subscribers_consent_events_confirmed_once")
        .table(consent_event::Entity)
        .col(C::WorkspaceId)
        .col(C::SignupEventId)
        .unique()
        .to_owned();
    confirmed_once.and_where(Expr::col(C::Kind).eq("confirmation"));
    manager.create_index(confirmed_once).await
}

async fn create_details(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use consent_detail::Column as C;
    let details = Table::create()
        .table(consent_detail::Entity)
        .col(uuid(C::EventId))
        .col(uuid(C::ContactId))
        .col(text_null(C::Ip))
        .col(text_null(C::UserAgent))
        .col(text_null(C::PageHost))
        .col(text_null(C::PagePath))
        .col(text_null(C::CameFrom))
        .col(json_binary(C::Marks))
        .col(text_null(C::Country))
        .col(json_binary(C::Submitted))
        .col(text_null(C::Reason))
        .check(limit(
            "subscribers_consent_details_agent",
            "char_length(user_agent) <= 512",
        ))
        .check(limit(
            "subscribers_consent_details_page",
            "page_path !~ '[?#]' AND char_length(page_path) <= 500",
        ))
        .check(limit(
            "subscribers_consent_details_country",
            "country ~ '^[A-Z]{2}$'",
        ))
        .check(limit(
            "subscribers_consent_details_reason",
            "char_length(reason) <= 1000",
        ))
        .primary_key(Index::create().col(C::WorkspaceId).col(C::EventId))
        .to_owned();
    create_workspace_table(manager, details).await?;
    let of_person = Index::create()
        .name("subscribers_consent_details_of_person")
        .table(consent_detail::Entity)
        .col(C::WorkspaceId)
        .col(C::ContactId)
        .to_owned();
    manager.create_index(of_person).await
}

async fn create_confirm_routes(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use confirm_route::Column as C;
    let routes = Table::create()
        .table(confirm_route::Entity)
        .col(blob(C::Digest).primary_key())
        .col(uuid_uniq(C::Id))
        .col(uuid(C::WorkspaceId))
        .col(uuid(C::MembershipId))
        .col(uuid(C::SignupEventId))
        .col(timestamp_with_time_zone(C::CreatedAt))
        .col(timestamp_with_time_zone(C::EndsAt))
        .col(timestamp_with_time_zone_null(C::UsedAt))
        .foreign_key(&mut reference_to_workspace("subscribers_confirm_routes"))
        .check(limit(
            "subscribers_confirm_routes_digest",
            "octet_length(digest) = 32",
        ))
        .check(limit(
            "subscribers_confirm_routes_end",
            "ends_at > created_at",
        ))
        .to_owned();
    manager.create_table(routes).await?;
    let newest = Index::create()
        .name("subscribers_confirm_routes_newest")
        .table(confirm_route::Entity)
        .col(C::WorkspaceId)
        .col(C::MembershipId)
        .col(C::CreatedAt)
        .to_owned();
    manager.create_index(newest).await?;
    let ending = Index::create()
        .name("subscribers_confirm_routes_ending")
        .table(confirm_route::Entity)
        .col(C::EndsAt)
        .to_owned();
    manager.create_index(ending).await
}
