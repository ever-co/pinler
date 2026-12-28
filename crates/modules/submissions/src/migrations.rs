// SPDX-License-Identifier: Apache-2.0
//! The migrations of this module, the oldest first.

use ever_pinler_db::{DbErr, create_workspace_table, reference_to_workspace};
use sea_orm::sea_query::{Check, ConditionalStatement, Expr, ForeignKey, ForeignKeyAction, Index};
use sea_orm::{ColumnType, sea_query::Table};
use sea_orm_migration::schema::{
    array, big_integer, big_integer_null, boolean, boolean_null, date_null, integer, json_binary,
    json_binary_null, pk_uuid, text, text_null, timestamp_with_time_zone,
    timestamp_with_time_zone_null, uuid,
};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};

use crate::tables::{
    business, campaign, entry, event, found, link, local_listing, look, pickup, profile, proposal,
    release, target,
};

pub(crate) fn all() -> Vec<Box<dyn MigrationTrait>> {
    vec![
        Box::new(CreateEntries),
        Box::new(CreateLinks),
        Box::new(CreateCampaigns),
        Box::new(CreatePressReleases),
        Box::new(AddEntryDescriptions),
        Box::new(CreateFound),
        Box::new(CreateLocalListings),
        Box::new(CreatePressPickups),
        Box::new(CreateProposals),
        Box::new(AddEntryPlans),
    ]
}

struct CreateEntries;

impl MigrationName for CreateEntries {
    fn name(&self) -> &'static str {
        "m0001_entries"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateEntries {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create_profiles(manager).await?;
        create_entries(manager).await?;
        create_events(manager).await
    }
}

struct CreateLinks;

impl MigrationName for CreateLinks {
    fn name(&self) -> &'static str {
        "m0002_links"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateLinks {
    /// A link is read before anyone knows the workspace, so the table has no row policy. It goes with the profile.
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let mut of_workspace = reference_to_workspace("submissions_links");
        let mut of_profile = ForeignKey::create()
            .name("submissions_links_profile")
            .from(link::Entity, link::Column::ProjectId)
            .to(profile::Entity, profile::Column::ProjectId)
            .on_delete(ForeignKeyAction::Cascade)
            .to_owned();
        let links = Table::create()
            .table(link::Entity)
            .col(pk_uuid(link::Column::Id))
            .col(uuid(link::Column::WorkspaceId))
            .col(uuid(link::Column::ProjectId))
            .col(text(link::Column::Kind))
            .col(text(link::Column::Secret))
            .col(timestamp_with_time_zone_null(link::Column::ExpiresAt))
            .col(timestamp_with_time_zone(link::Column::CreatedAt))
            .foreign_key(&mut of_workspace)
            .foreign_key(&mut of_profile)
            .check(limit(
                "submissions_links_kind",
                "kind IN ('report', 'badge')",
            ))
            .check(limit(
                "submissions_links_expiry",
                "(kind = 'report') = (expires_at IS NOT NULL)",
            ))
            .to_owned();
        manager.create_table(links).await?;
        let one_of_each = Index::create()
            .name("submissions_links_one_of_each")
            .table(link::Entity)
            .col(link::Column::ProjectId)
            .col(link::Column::Kind)
            .unique()
            .to_owned();
        manager.create_index(one_of_each).await?;
        let by_secret = Index::create()
            .name("submissions_links_by_secret")
            .table(link::Entity)
            .col(link::Column::Kind)
            .col(link::Column::Secret)
            .unique()
            .to_owned();
        manager.create_index(by_secret).await?;
        let by_workspace = Index::create()
            .name("submissions_links_by_workspace")
            .table(link::Entity)
            .col(link::Column::WorkspaceId)
            .to_owned();
        manager.create_index(by_workspace).await
    }
}

struct CreateCampaigns;

impl MigrationName for CreateCampaigns {
    fn name(&self) -> &'static str {
        "m0003_campaigns"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateCampaigns {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create_campaigns(manager).await?;
        create_targets(manager).await
    }
}

async fn create_campaigns(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    let mut of_profile = ForeignKey::create()
        .name("submissions_campaigns_profile")
        .from(campaign::Entity, campaign::Column::ProjectId)
        .to(profile::Entity, profile::Column::ProjectId)
        .on_delete(ForeignKeyAction::Restrict)
        .to_owned();
    let campaigns = Table::create()
        .table(campaign::Entity)
        .col(pk_uuid(campaign::Column::ProjectId))
        .col(text(campaign::Column::Goal))
        .col(integer(campaign::Column::Size))
        .col(integer(campaign::Column::PaceCount))
        .col(text(campaign::Column::PacePer))
        .col(boolean(campaign::Column::Paused))
        .col(timestamp_with_time_zone(campaign::Column::CreatedAt))
        .col(timestamp_with_time_zone(campaign::Column::UpdatedAt))
        .foreign_key(&mut of_profile)
        .check(limit(
            "submissions_campaigns_goal",
            "goal IN ('fit', 'authority', 'reach')",
        ))
        .check(limit(
            "submissions_campaigns_size",
            "size BETWEEN 1 AND 200",
        ))
        .check(limit(
            "submissions_campaigns_pace",
            "pace_count BETWEEN 1 AND 100 AND pace_per IN ('day', 'week')",
        ))
        .to_owned();
    create_workspace_table(manager, campaigns).await?;
    let by_workspace = Index::create()
        .name("submissions_campaigns_by_workspace")
        .table(campaign::Entity)
        .col(campaign::Column::WorkspaceId)
        .to_owned();
    manager.create_index(by_workspace).await
}

async fn create_targets(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    let mut of_campaign = ForeignKey::create()
        .name("submissions_campaign_targets_campaign")
        .from(target::Entity, target::Column::ProjectId)
        .to(campaign::Entity, campaign::Column::ProjectId)
        .on_delete(ForeignKeyAction::Restrict)
        .to_owned();
    let targets = Table::create()
        .table(target::Entity)
        .col(pk_uuid(target::Column::Id))
        .col(uuid(target::Column::ProjectId))
        .col(text(target::Column::DestinationId))
        .col(text(target::Column::State))
        .col(integer(target::Column::Position))
        .col(timestamp_with_time_zone_null(target::Column::DecidedAt))
        .col(timestamp_with_time_zone(target::Column::CreatedAt))
        .foreign_key(&mut of_campaign)
        .check(limit(
            "submissions_campaign_targets_state",
            "state IN ('proposed', 'approved', 'dropped')",
        ))
        .to_owned();
    create_workspace_table(manager, targets).await?;
    let one_each = Index::create()
        .name("submissions_campaign_targets_one_each")
        .table(target::Entity)
        .col(target::Column::ProjectId)
        .col(target::Column::DestinationId)
        .unique()
        .to_owned();
    manager.create_index(one_each).await?;
    let in_order = Index::create()
        .name("submissions_campaign_targets_in_order")
        .table(target::Entity)
        .col(target::Column::ProjectId)
        .col(target::Column::Position)
        .col(target::Column::DestinationId)
        .to_owned();
    manager.create_index(in_order).await?;
    let by_workspace = Index::create()
        .name("submissions_campaign_targets_by_workspace")
        .table(target::Entity)
        .col(target::Column::WorkspaceId)
        .to_owned();
    manager.create_index(by_workspace).await
}

struct AddEntryDescriptions;

impl MigrationName for AddEntryDescriptions {
    fn name(&self) -> &'static str {
        "m0005_entry_descriptions"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for AddEntryDescriptions {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let descriptions = Table::alter()
            .table(entry::Entity)
            .add_column(text_null(entry::Column::DescriptionOverride))
            .to_owned();
        manager.alter_table(descriptions).await
    }
}

struct AddEntryPlans;

impl MigrationName for AddEntryPlans {
    fn name(&self) -> &'static str {
        "m0010_entry_plans"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for AddEntryPlans {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let plans = Table::alter()
            .table(entry::Entity)
            .add_column(text_null(entry::Column::Plan))
            .to_owned();
        manager.alter_table(plans).await
    }
}

struct CreateFound;

impl MigrationName for CreateFound {
    fn name(&self) -> &'static str {
        "m0006_found_destinations"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateFound {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create_found(manager).await?;
        create_looks(manager).await
    }
}

async fn create_found(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    let mut of_profile = ForeignKey::create()
        .name("submissions_found_profile")
        .from(found::Entity, found::Column::ProjectId)
        .to(profile::Entity, profile::Column::ProjectId)
        .on_delete(ForeignKeyAction::Restrict)
        .to_owned();
    let found_table = Table::create()
        .table(found::Entity)
        .col(pk_uuid(found::Column::Id))
        .col(uuid(found::Column::ProjectId))
        .col(text(found::Column::Kind))
        .col(text(found::Column::Key))
        .col(text(found::Column::Url))
        .col(big_integer(found::Column::Mentions))
        .col(timestamp_with_time_zone(found::Column::FirstSeenAt))
        .col(timestamp_with_time_zone(found::Column::LastSeenAt))
        .foreign_key(&mut of_profile)
        .check(limit("submissions_found_kind", "kind IN ('site', 'list')"))
        .to_owned();
    create_workspace_table(manager, found_table).await?;
    let one_each = Index::create()
        .name("submissions_found_one_each")
        .table(found::Entity)
        .col(found::Column::ProjectId)
        .col(found::Column::Kind)
        .col(found::Column::Key)
        .unique()
        .to_owned();
    manager.create_index(one_each).await?;
    let by_workspace = Index::create()
        .name("submissions_found_by_workspace")
        .table(found::Entity)
        .col(found::Column::WorkspaceId)
        .to_owned();
    manager.create_index(by_workspace).await
}

async fn create_looks(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    let mut of_profile = ForeignKey::create()
        .name("submissions_looks_profile")
        .from(look::Entity, look::Column::ProjectId)
        .to(profile::Entity, profile::Column::ProjectId)
        .on_delete(ForeignKeyAction::Restrict)
        .to_owned();
    let looks = Table::create()
        .table(look::Entity)
        .col(pk_uuid(look::Column::ProjectId))
        .col(timestamp_with_time_zone(look::Column::FirstLookedAt))
        .col(timestamp_with_time_zone(look::Column::LookedAt))
        .col(timestamp_with_time_zone(look::Column::NextAt))
        .foreign_key(&mut of_profile)
        .to_owned();
    create_workspace_table(manager, looks).await?;
    let by_workspace = Index::create()
        .name("submissions_looks_by_workspace")
        .table(look::Entity)
        .col(look::Column::WorkspaceId)
        .to_owned();
    manager.create_index(by_workspace).await
}

struct CreateLocalListings;

impl MigrationName for CreateLocalListings {
    fn name(&self) -> &'static str {
        "m0007_local_listings"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateLocalListings {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create_businesses(manager).await?;
        create_local_listings(manager).await
    }
}

async fn create_businesses(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    let businesses = Table::create()
        .table(business::Entity)
        .col(pk_uuid(business::Column::ProjectId))
        .col(text(business::Column::Name))
        .col(text(business::Column::Street))
        .col(text(business::Column::City))
        .col(text_null(business::Column::Region))
        .col(text_null(business::Column::PostalCode))
        .col(text_null(business::Column::Country))
        .col(text(business::Column::Phone))
        .col(timestamp_with_time_zone(business::Column::UpdatedAt))
        .to_owned();
    create_workspace_table(manager, businesses).await?;
    let by_workspace = Index::create()
        .name("submissions_businesses_by_workspace")
        .table(business::Entity)
        .col(business::Column::WorkspaceId)
        .to_owned();
    manager.create_index(by_workspace).await
}

async fn create_local_listings(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    let mut of_business = ForeignKey::create()
        .name("submissions_local_listings_business")
        .from(local_listing::Entity, local_listing::Column::ProjectId)
        .to(business::Entity, business::Column::ProjectId)
        .on_delete(ForeignKeyAction::Restrict)
        .to_owned();
    let states = "state IN ('unchecked', 'matches', 'differs', 'gone', 'unreadable')";
    let listings = Table::create()
        .table(local_listing::Entity)
        .col(pk_uuid(local_listing::Column::Id))
        .col(uuid(local_listing::Column::ProjectId))
        .col(text(local_listing::Column::Site))
        .col(text(local_listing::Column::Url))
        .col(text(local_listing::Column::State))
        .col(boolean_null(local_listing::Column::NameSeen))
        .col(boolean_null(local_listing::Column::AddressSeen))
        .col(boolean_null(local_listing::Column::PhoneSeen))
        .col(timestamp_with_time_zone_null(
            local_listing::Column::CheckedAt,
        ))
        .col(timestamp_with_time_zone(local_listing::Column::AddedAt))
        .foreign_key(&mut of_business)
        .check(limit("submissions_local_listings_state", states))
        .to_owned();
    create_workspace_table(manager, listings).await?;
    let one_a_site = Index::create()
        .name("submissions_local_listings_one_a_site")
        .table(local_listing::Entity)
        .col(local_listing::Column::ProjectId)
        .col(local_listing::Column::Site)
        .unique()
        .to_owned();
    manager.create_index(one_a_site).await?;
    let by_workspace = Index::create()
        .name("submissions_local_listings_by_workspace")
        .table(local_listing::Entity)
        .col(local_listing::Column::WorkspaceId)
        .to_owned();
    manager.create_index(by_workspace).await
}

struct CreatePressPickups;

impl MigrationName for CreatePressPickups {
    fn name(&self) -> &'static str {
        "m0008_press_pickups"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreatePressPickups {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let mut of_release = ForeignKey::create()
            .name("submissions_press_pickups_release")
            .from(pickup::Entity, pickup::Column::ReleaseId)
            .to(release::Entity, release::Column::Id)
            .on_delete(ForeignKeyAction::Restrict)
            .to_owned();
        let states = "state IN ('live', 'missing', 'gone', 'unreadable')";
        let pickups = Table::create()
            .table(pickup::Entity)
            .col(pk_uuid(pickup::Column::Id))
            .col(uuid(pickup::Column::ProjectId))
            .col(uuid(pickup::Column::ReleaseId))
            .col(text(pickup::Column::Site))
            .col(text(pickup::Column::Url))
            .col(text(pickup::Column::State))
            .col(text_null(pickup::Column::LinkHref))
            .col(text_null(pickup::Column::LinkRel))
            .col(boolean_null(pickup::Column::Indexable))
            .col(timestamp_with_time_zone(pickup::Column::CheckedAt))
            .col(timestamp_with_time_zone(pickup::Column::AddedAt))
            .foreign_key(&mut of_release)
            .check(limit("submissions_press_pickups_state", states))
            .to_owned();
        create_workspace_table(manager, pickups).await?;
        let one_a_page = Index::create()
            .name("submissions_press_pickups_one_a_page")
            .table(pickup::Entity)
            .col(pickup::Column::ReleaseId)
            .col(pickup::Column::Url)
            .unique()
            .to_owned();
        manager.create_index(one_a_page).await?;
        let by_workspace = Index::create()
            .name("submissions_press_pickups_by_workspace")
            .table(pickup::Entity)
            .col(pickup::Column::WorkspaceId)
            .to_owned();
        manager.create_index(by_workspace).await
    }
}

struct CreateProposals;

impl MigrationName for CreateProposals {
    fn name(&self) -> &'static str {
        "m0009_proposals"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateProposals {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let proposals = Table::create()
            .table(proposal::Entity)
            .col(pk_uuid(proposal::Column::Id))
            .col(text(proposal::Column::Kind))
            .col(text(proposal::Column::Key))
            .col(text(proposal::Column::Url))
            .col(text_null(proposal::Column::Takes))
            .col(text_null(proposal::Column::RulesUrl))
            .col(timestamp_with_time_zone(proposal::Column::ProposedAt))
            .check(limit(
                "submissions_proposals_kind",
                "kind IN ('site', 'list')",
            ))
            .to_owned();
        create_workspace_table(manager, proposals).await?;
        let once = Index::create()
            .name("submissions_proposals_once")
            .table(proposal::Entity)
            .col(proposal::Column::WorkspaceId)
            .col(proposal::Column::Kind)
            .col(proposal::Column::Key)
            .unique()
            .to_owned();
        manager.create_index(once).await
    }
}

struct CreatePressReleases;

impl MigrationName for CreatePressReleases {
    fn name(&self) -> &'static str {
        "m0004_press_releases"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreatePressReleases {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let releases = Table::create()
            .table(release::Entity)
            .col(pk_uuid(release::Column::Id))
            .col(uuid(release::Column::ProjectId))
            .col(text(release::Column::State))
            .col(text(release::Column::Kind))
            .col(text(release::Column::Headline))
            .col(text_null(release::Column::Subheading))
            .col(text(release::Column::City))
            .col(date_null(release::Column::ReleaseDate))
            .col(text(release::Column::Body))
            .col(json_binary(release::Column::Quotes))
            .col(json_binary(release::Column::Evidence))
            .col(text(release::Column::About))
            .col(text(release::Column::ContactName))
            .col(text_null(release::Column::ContactEmail))
            .col(text(release::Column::ContentHash))
            .col(text_null(release::Column::ApprovedHash))
            .col(timestamp_with_time_zone_null(release::Column::ApprovedAt))
            .col(integer(release::Column::Revision))
            .col(timestamp_with_time_zone(release::Column::CreatedAt))
            .col(timestamp_with_time_zone(release::Column::UpdatedAt))
            .check(limit(
                "submissions_press_releases_state",
                "state IN ('draft', 'approved', 'archived')",
            ))
            .check(limit(
                "submissions_press_releases_kind",
                "kind IN ('launch', 'version', 'milestone', 'partnership', 'funding', 'event', 'other')",
            ))
            .check(limit("submissions_press_releases_revision", "revision >= 1"))
            .to_owned();
        create_workspace_table(manager, releases).await?;
        // The list of a project, by state and the latest changed first.
        let in_order = Index::create()
            .name("submissions_press_releases_in_order")
            .table(release::Entity)
            .col(release::Column::ProjectId)
            .col(release::Column::State)
            .col(release::Column::UpdatedAt)
            .to_owned();
        manager.create_index(in_order).await?;
        let by_workspace = Index::create()
            .name("submissions_press_releases_by_workspace")
            .table(release::Entity)
            .col(release::Column::WorkspaceId)
            .to_owned();
        manager.create_index(by_workspace).await
    }
}

/// The states that hold a destination: every one but the five that free it.
const HOLDS_THE_DESTINATION: &str =
    "state NOT IN ('declined', 'failed', 'skipped', 'withdrawn', 'removed')";

async fn create_profiles(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    let profiles = Table::create()
        .table(profile::Entity)
        .col(pk_uuid(profile::Column::ProjectId))
        .col(integer(profile::Column::Revision))
        .col(text(profile::Column::Name))
        .col(text(profile::Column::Kind))
        .col(text(profile::Column::Summary))
        .col(text(profile::Column::Description))
        .col(text_null(profile::Column::WebsiteUrl))
        .col(text_null(profile::Column::RepositoryUrl))
        .col(text_null(profile::Column::License))
        .col(text(profile::Column::Pricing))
        .col(boolean(profile::Column::OpenSource))
        .col(array(profile::Column::Categories, ColumnType::Text))
        .col(big_integer_null(profile::Column::Stars))
        .col(big_integer_null(profile::Column::Forks))
        .col(text_null(profile::Column::FactLicense))
        .col(text_null(profile::Column::RepositoryCreatedAt))
        .col(boolean_null(profile::Column::Archived))
        .col(big_integer_null(profile::Column::Releases))
        .col(text_null(profile::Column::FirstReleaseAt))
        .col(text_null(profile::Column::LastPushAt))
        .col(timestamp_with_time_zone_null(profile::Column::FactsReadAt))
        .col(timestamp_with_time_zone(profile::Column::CreatedAt))
        .col(timestamp_with_time_zone(profile::Column::UpdatedAt))
        .check(limit("submissions_profiles_revision", "revision >= 1"))
        .check(limit(
            "submissions_profiles_name",
            "char_length(name) BETWEEN 1 AND 160",
        ))
        .to_owned();
    create_workspace_table(manager, profiles).await?;
    let by_workspace = Index::create()
        .name("submissions_profiles_by_workspace")
        .table(profile::Entity)
        .col(profile::Column::WorkspaceId)
        .to_owned();
    manager.create_index(by_workspace).await
}

async fn create_entries(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    let mut of_profile = ForeignKey::create()
        .name("submissions_entries_profile")
        .from(entry::Entity, entry::Column::ProjectId)
        .to(profile::Entity, profile::Column::ProjectId)
        .on_delete(ForeignKeyAction::Restrict)
        .to_owned();
    let entries = Table::create()
        .table(entry::Entity)
        .col(pk_uuid(entry::Column::Id))
        .col(uuid(entry::Column::ProjectId))
        .col(text(entry::Column::DestinationId))
        .col(integer(entry::Column::DestinationRevision))
        .col(integer(entry::Column::ProfileRevision))
        .col(text(entry::Column::State))
        .col(text_null(entry::Column::Route))
        .col(text_null(entry::Column::Section))
        .col(text_null(entry::Column::EntryOverride))
        .col(json_binary(entry::Column::Change))
        .col(text(entry::Column::ContentHash))
        .col(json_binary(entry::Column::Problems))
        .col(array(entry::Column::Sections, ColumnType::Text))
        .col(text_null(entry::Column::RequestKey))
        .col(text_null(entry::Column::ApprovedHash))
        .col(timestamp_with_time_zone_null(entry::Column::ApprovedAt))
        .col(text_null(entry::Column::ReceiptKind))
        .col(text_null(entry::Column::ReceiptUrl))
        .col(big_integer_null(entry::Column::ReceiptNumber))
        .col(text_null(entry::Column::Error))
        .col(timestamp_with_time_zone_null(entry::Column::LastCheckedAt))
        .col(timestamp_with_time_zone(entry::Column::CreatedAt))
        .col(timestamp_with_time_zone(entry::Column::UpdatedAt))
        .foreign_key(&mut of_profile)
        .check(limit(
            "submissions_entries_state",
            "state IN ('draft', 'approved', 'sending', 'uncertain', 'needs_you', 'sent', 'accepted', 'listed', 'declined', 'failed', 'skipped', 'withdrawn', 'removed')",
        ))
        .check(limit(
            "submissions_entries_route",
            "route IN ('agent', 'manual', 'connection')",
        ))
        .check(limit(
            "submissions_entries_hash",
            "content_hash ~ '^[a-f0-9]{64}$'",
        ))
        .check(limit(
            "submissions_entries_receipt",
            "(receipt_kind IS NULL) = (receipt_url IS NULL)",
        ))
        .to_owned();
    create_workspace_table(manager, entries).await?;
    let request_once = Index::create()
        .name("submissions_entries_request_key")
        .table(entry::Entity)
        .col(entry::Column::ProjectId)
        .col(entry::Column::RequestKey)
        .unique()
        .to_owned();
    manager.create_index(request_once).await?;
    let mut one_open = Index::create()
        .name("submissions_entries_open_destination")
        .table(entry::Entity)
        .col(entry::Column::ProjectId)
        .col(entry::Column::DestinationId)
        .unique()
        .to_owned();
    one_open.and_where(Expr::cust(HOLDS_THE_DESTINATION));
    manager.create_index(one_open).await?;
    let in_order = Index::create()
        .name("submissions_entries_in_order")
        .table(entry::Entity)
        .col(entry::Column::ProjectId)
        .col(entry::Column::UpdatedAt)
        .col(entry::Column::Id)
        .to_owned();
    manager.create_index(in_order).await?;
    let by_workspace = Index::create()
        .name("submissions_entries_by_workspace")
        .table(entry::Entity)
        .col(entry::Column::WorkspaceId)
        .to_owned();
    manager.create_index(by_workspace).await
}

async fn create_events(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    let mut of_entry = ForeignKey::create()
        .name("submissions_events_entry")
        .from(event::Entity, event::Column::SubmissionId)
        .to(entry::Entity, entry::Column::Id)
        .on_delete(ForeignKeyAction::Cascade)
        .to_owned();
    let events = Table::create()
        .table(event::Entity)
        .col(pk_uuid(event::Column::Id))
        .col(uuid(event::Column::ProjectId))
        .col(uuid(event::Column::SubmissionId))
        .col(text(event::Column::Kind))
        .col(text(event::Column::State))
        .col(text_null(event::Column::FromState))
        .col(text_null(event::Column::Reason))
        .col(text_null(event::Column::Url))
        .col(json_binary_null(event::Column::Link))
        .col(boolean(event::Column::LinkRead))
        .col(boolean_null(event::Column::Indexable))
        .col(
            array(event::Column::LinkedLists, ColumnType::Text)
                .null()
                .to_owned(),
        )
        .col(json_binary(event::Column::Detail))
        .col(timestamp_with_time_zone(event::Column::CreatedAt))
        .foreign_key(&mut of_entry)
        .to_owned();
    create_workspace_table(manager, events).await?;
    let of_one = Index::create()
        .name("submissions_events_of_entry")
        .table(event::Entity)
        .col(event::Column::SubmissionId)
        .col(event::Column::CreatedAt)
        .col(event::Column::Id)
        .to_owned();
    manager.create_index(of_one).await?;
    let of_project = Index::create()
        .name("submissions_events_of_project")
        .table(event::Entity)
        .col(event::Column::ProjectId)
        .col(event::Column::CreatedAt)
        .to_owned();
    manager.create_index(of_project).await?;
    let by_workspace = Index::create()
        .name("submissions_events_by_workspace")
        .table(event::Entity)
        .col(event::Column::WorkspaceId)
        .to_owned();
    manager.create_index(by_workspace).await
}

/// A rule of the database, in its own words.
fn limit(name: &'static str, rule: &'static str) -> Check {
    Check::named(name, Expr::cust(rule))
}
