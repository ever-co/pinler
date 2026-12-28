// SPDX-License-Identifier: Apache-2.0
//! The migrations of this module, the oldest first.

use ever_pinler_db::{DbErr, create_workspace_table};
use sea_orm::ColumnType;
use sea_orm::sea_query::{
    Check, ConditionalStatement as _, Expr, ForeignKey, ForeignKeyAction,
    ForeignKeyCreateStatement, Index, IntoIden, IntoTableRef, Table,
};
use sea_orm_migration::schema::{
    array, boolean, integer, json_binary, json_binary_null, pk_uuid, text, text_null,
    timestamp_with_time_zone, timestamp_with_time_zone_null, uuid, uuid_null,
};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};

use crate::tables::{page_check, pitch, prospect, question_set, reply, settings, thread};

pub(crate) fn all() -> Vec<Box<dyn MigrationTrait>> {
    vec![
        Box::new(CreateQuestions),
        Box::new(CreateProspects),
        Box::new(CreatePitches),
        Box::new(AddPitchWriting),
        Box::new(AddOutreach),
    ]
}

fn limit(name: &'static str, rule: &'static str) -> Check {
    Check::named(name, Expr::cust(rule))
}

/// The index every table of workspaces has: its rows are looked for, exported and erased by workspace.
async fn index_by_workspace(
    manager: &SchemaManager<'_>,
    name: &'static str,
    table: impl IntoTableRef,
    column: impl IntoIden,
) -> Result<(), DbErr> {
    let index = Index::create()
        .name(name)
        .table(table)
        .col(column.into_iden())
        .to_owned();
    manager.create_index(index).await
}

struct CreateQuestions;

impl MigrationName for CreateQuestions {
    fn name(&self) -> &'static str {
        "m0001_questions"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateQuestions {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create_question_sets(manager).await?;
        create_page_checks(manager).await
    }
}

async fn create_question_sets(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    let sets = Table::create()
        .table(question_set::Entity)
        .col(pk_uuid(question_set::Column::ProjectId))
        .col(integer(question_set::Column::Revision))
        .col(array(question_set::Column::Questions, ColumnType::Text))
        .col(array(question_set::Column::Competitors, ColumnType::Text))
        .col(timestamp_with_time_zone(question_set::Column::CreatedAt))
        .col(timestamp_with_time_zone(question_set::Column::UpdatedAt))
        .check(limit("mentions_question_sets_revision", "revision >= 1"))
        .check(limit(
            "mentions_question_sets_questions",
            "cardinality(questions) <= 50",
        ))
        .check(limit(
            "mentions_question_sets_competitors",
            "cardinality(competitors) <= 10",
        ))
        .to_owned();
    create_workspace_table(manager, sets).await?;
    index_by_workspace(
        manager,
        "mentions_question_sets_by_workspace",
        question_set::Entity,
        question_set::Column::WorkspaceId,
    )
    .await
}

async fn create_page_checks(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    let checks = Table::create()
        .table(page_check::Entity)
        .col(pk_uuid(page_check::Column::Id))
        .col(uuid(page_check::Column::ProjectId))
        .col(text(page_check::Column::PageId))
        .col(text(page_check::Column::Url))
        .col(text(page_check::Column::State))
        .col(boolean(page_check::Column::LinksProduct))
        .col(boolean(page_check::Column::MentionsProduct))
        .col(array(
            page_check::Column::CompetitorsLinked,
            ColumnType::Text,
        ))
        .col(array(
            page_check::Column::CompetitorsMentioned,
            ColumnType::Text,
        ))
        .col(timestamp_with_time_zone(page_check::Column::CheckedAt))
        .check(limit(
            "mentions_page_checks_page_id",
            "page_id ~ '^[0-9a-f]{64}$'",
        ))
        .check(limit(
            "mentions_page_checks_state",
            "state IN ('found', 'gone', 'unreadable')",
        ))
        .to_owned();
    create_workspace_table(manager, checks).await?;
    let one_a_page = Index::create()
        .name("mentions_page_checks_one_a_page")
        .table(page_check::Entity)
        .col(page_check::Column::ProjectId)
        .col(page_check::Column::PageId)
        .unique()
        .to_owned();
    manager.create_index(one_a_page).await?;
    index_by_workspace(
        manager,
        "mentions_page_checks_by_workspace",
        page_check::Entity,
        page_check::Column::WorkspaceId,
    )
    .await
}

struct CreateProspects;

impl MigrationName for CreateProspects {
    fn name(&self) -> &'static str {
        "m0002_prospects"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateProspects {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create_settings(manager).await?;
        create_prospects(manager).await
    }
}

async fn create_settings(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use settings::Column as C;
    let settings = Table::create()
        .table(settings::Entity)
        .col(pk_uuid(C::ProjectId))
        .col(integer(C::TargetingRevision))
        .col(array(C::SkipReasons, ColumnType::Text))
        .col(array(C::Languages, ColumnType::Text))
        .col(array(C::BlockedSites, ColumnType::Text))
        .col(timestamp_with_time_zone_null(C::ChangedAt))
        .col(timestamp_with_time_zone(C::CreatedAt))
        .check(limit(
            "mentions_settings_revision",
            "targeting_revision >= 0",
        ))
        .check(limit(
            "mentions_settings_languages",
            "cardinality(languages) <= 20",
        ))
        .check(limit(
            "mentions_settings_blocked_sites",
            "cardinality(blocked_sites) <= 500",
        ))
        .to_owned();
    create_workspace_table(manager, settings).await?;
    index_by_workspace(
        manager,
        "mentions_settings_by_workspace",
        settings::Entity,
        C::WorkspaceId,
    )
    .await
}

async fn create_prospects(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use prospect::Column as C;
    let prospects = Table::create()
        .table(prospect::Entity)
        .col(pk_uuid(C::Id))
        .col(uuid(C::ProjectId))
        .col(text(C::Address))
        .col(text(C::AddressKey))
        .col(text(C::Host))
        .col(text_null(C::Title))
        .col(text(C::State))
        .col(text_null(C::SkipReason))
        .col(json_binary(C::Reasons))
        .col(array(C::ReasonKinds, ColumnType::Text))
        .col(integer(C::ReasonCount))
        .col(json_binary_null(C::Reading))
        .col(timestamp_with_time_zone(C::CreatedAt))
        .col(timestamp_with_time_zone(C::UpdatedAt))
        .check(limit(
            "mentions_prospects_state",
            "state IN ('open', 'shortlisted', 'skipped')",
        ))
        .check(limit(
            "mentions_prospects_skip_reason",
            "(state = 'skipped') = (skip_reason IS NOT NULL)",
        ))
        .check(limit(
            "mentions_prospects_reason_count",
            "reason_count = cardinality(reason_kinds)",
        ))
        .to_owned();
    create_workspace_table(manager, prospects).await?;
    index_by_workspace(
        manager,
        "mentions_prospects_by_workspace",
        prospect::Entity,
        C::WorkspaceId,
    )
    .await?;
    let one_an_address = Index::create()
        .name("mentions_prospects_one_an_address")
        .table(prospect::Entity)
        .col(C::ProjectId)
        .col(C::AddressKey)
        .unique()
        .to_owned();
    manager.create_index(one_an_address).await?;
    let by_site = Index::create()
        .name("mentions_prospects_by_site")
        .table(prospect::Entity)
        .col(C::ProjectId)
        .col(C::Host)
        .to_owned();
    manager.create_index(by_site).await?;
    let in_order = Index::create()
        .name("mentions_prospects_in_order")
        .table(prospect::Entity)
        .col(C::ProjectId)
        .col(C::State)
        .col(C::ReasonCount)
        .col(C::UpdatedAt)
        .to_owned();
    manager.create_index(in_order).await
}

struct CreatePitches;

impl MigrationName for CreatePitches {
    fn name(&self) -> &'static str {
        "m0003_pitches"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreatePitches {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let sender = Table::alter()
            .table(settings::Entity)
            .add_column(json_binary_null(settings::Column::Sender))
            .to_owned();
        manager.alter_table(sender).await?;
        let contacts = Table::alter()
            .table(prospect::Entity)
            .add_column(json_binary_null(prospect::Column::Contacts))
            .add_column(text_null(prospect::Column::ContactsState))
            .add_column(timestamp_with_time_zone_null(
                prospect::Column::ContactsCheckedAt,
            ))
            .to_owned();
        manager.alter_table(contacts).await?;
        create_threads(manager).await?;
        create_pitches(manager).await
    }
}

/// A row of these tables stays as long as the prospect it is about.
fn of_prospect(
    name: &'static str,
    table: impl IntoTableRef,
    column: impl IntoIden,
) -> ForeignKeyCreateStatement {
    ForeignKey::create()
        .name(name)
        .from(table, column)
        .to(prospect::Entity, prospect::Column::Id)
        .on_delete(ForeignKeyAction::Restrict)
        .to_owned()
}

async fn create_threads(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use thread::Column as C;
    let mut prospect = of_prospect("mentions_threads_prospect", thread::Entity, C::ProspectId);
    let threads = Table::create()
        .table(thread::Entity)
        .col(pk_uuid(C::Id))
        .col(uuid(C::ProjectId))
        .col(uuid(C::ProspectId))
        .col(text_null(C::Recipient))
        .col(text_null(C::RecipientName))
        .col(text(C::State))
        .col(integer(C::FollowUpsSent))
        .col(timestamp_with_time_zone_null(C::LastOutgoingAt))
        .col(integer(C::Revision))
        .col(timestamp_with_time_zone(C::CreatedAt))
        .col(timestamp_with_time_zone(C::UpdatedAt))
        .foreign_key(&mut prospect)
        .check(limit(
            "mentions_threads_state",
            "state IN ('sent', 'replied', 'needs-you', 'agreed', 'live', 'removed', 'declined', 'no-answer', 'redirected')",
        ))
        .check(limit("mentions_threads_follow_ups", "follow_ups_sent >= 0"))
        .check(limit("mentions_threads_revision", "revision >= 1"))
        .to_owned();
    create_workspace_table(manager, threads).await?;
    index_by_workspace(
        manager,
        "mentions_threads_by_workspace",
        thread::Entity,
        C::WorkspaceId,
    )
    .await?;
    let by_prospect = Index::create()
        .name("mentions_threads_by_prospect")
        .table(thread::Entity)
        .col(C::ProspectId)
        .to_owned();
    manager.create_index(by_prospect).await
}

async fn create_pitches(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use pitch::Column as C;
    let mut prospect = of_prospect("mentions_pitches_prospect", pitch::Entity, C::ProspectId);
    let mut thread = ForeignKey::create()
        .name("mentions_pitches_thread")
        .from(pitch::Entity, C::ThreadId)
        .to(thread::Entity, thread::Column::Id)
        .on_delete(ForeignKeyAction::Restrict)
        .to_owned();
    let pitches = Table::create()
        .table(pitch::Entity)
        .col(pk_uuid(C::Id))
        .col(uuid(C::ProjectId))
        .col(uuid(C::ProspectId))
        .col(uuid_null(C::ThreadId))
        .col(text(C::Kind))
        .col(text(C::Purpose))
        .col(text(C::State))
        .col(text_null(C::Recipient))
        .col(text_null(C::RecipientName))
        .col(text(C::TargetUrl))
        .col(text(C::Subject))
        .col(text(C::Body))
        .col(text(C::Footer))
        .col(text_null(C::PageText))
        .col(text_null(C::ConsentRegion))
        .col(json_binary(C::Checks))
        .col(text(C::ContentHash))
        .col(text_null(C::ApprovedHash))
        .col(timestamp_with_time_zone_null(C::ApprovedAt))
        .col(integer(C::Revision))
        .col(text(C::Origin))
        .col(timestamp_with_time_zone_null(C::SentAt))
        .col(text_null(C::SentVia))
        .col(text_null(C::SentNote))
        .col(text_null(C::SkipReason))
        .col(timestamp_with_time_zone(C::CreatedAt))
        .col(timestamp_with_time_zone(C::UpdatedAt))
        .foreign_key(&mut prospect)
        .foreign_key(&mut thread)
        .check(limit(
            "mentions_pitches_state",
            "state IN ('draft', 'approved', 'sent', 'skipped')",
        ))
        .check(limit(
            "mentions_pitches_purpose",
            "purpose IN ('pitch', 'follow-up', 'answer')",
        ))
        .check(limit(
            "mentions_pitches_approval",
            "state NOT IN ('approved', 'sent') OR approved_hash IS NOT DISTINCT FROM content_hash",
        ))
        .check(limit(
            "mentions_pitches_draft",
            "state <> 'draft' OR approved_hash IS NULL",
        ))
        .check(limit(
            "mentions_pitches_approved_at",
            "(approved_hash IS NULL) = (approved_at IS NULL)",
        ))
        .check(limit(
            "mentions_pitches_sent",
            "(state = 'sent') = (sent_at IS NOT NULL) AND (sent_at IS NULL) = (sent_via IS NULL)",
        ))
        .check(limit(
            "mentions_pitches_skip_reason",
            "(state = 'skipped') = (skip_reason IS NOT NULL)",
        ))
        .check(limit("mentions_pitches_revision", "revision >= 1"))
        .to_owned();
    create_workspace_table(manager, pitches).await?;
    index_pitches(manager).await
}

async fn index_pitches(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use pitch::Column as C;
    index_by_workspace(
        manager,
        "mentions_pitches_by_workspace",
        pitch::Entity,
        C::WorkspaceId,
    )
    .await?;
    let one_open = Index::create()
        .name("mentions_pitches_one_open")
        .table(pitch::Entity)
        .col(C::ProspectId)
        .unique()
        .and_where(Expr::cust("state IN ('draft', 'approved')"))
        .to_owned();
    manager.create_index(one_open).await?;
    let one_opening = Index::create()
        .name("mentions_pitches_one_opening")
        .table(pitch::Entity)
        .col(C::ThreadId)
        .unique()
        .and_where(Expr::cust("purpose = 'pitch'"))
        .to_owned();
    manager.create_index(one_opening).await?;
    let in_order = Index::create()
        .name("mentions_pitches_in_order")
        .table(pitch::Entity)
        .col(C::ProjectId)
        .col(C::UpdatedAt)
        .col(C::Id)
        .to_owned();
    manager.create_index(in_order).await?;
    let of_thread = Index::create()
        .name("mentions_pitches_by_thread")
        .table(pitch::Entity)
        .col(C::ThreadId)
        .col(C::CreatedAt)
        .to_owned();
    manager.create_index(of_thread).await
}

/// Where the write of a pitch by a model stands.
struct AddPitchWriting;

impl MigrationName for AddPitchWriting {
    fn name(&self) -> &'static str {
        "m0004_pitch_writing"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for AddPitchWriting {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let writing = Table::alter()
            .table(pitch::Entity)
            .add_column(json_binary_null(pitch::Column::Writing))
            .to_owned();
        manager.alter_table(writing).await
    }
}

/// What comes back after a pitch: the replies, the page that carries the mention, and when to write again.
struct AddOutreach;

impl MigrationName for AddOutreach {
    fn name(&self) -> &'static str {
        "m0005_outreach"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for AddOutreach {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        use thread::Column as C;
        let mut days = integer(settings::Column::FollowUpDays);
        let days = days.default(5).check(limit(
            "mentions_settings_follow_up_days",
            "follow_up_days BETWEEN 2 AND 30",
        ));
        let mut most = integer(settings::Column::FollowUpLimit);
        let most = most.default(2).check(limit(
            "mentions_settings_follow_up_limit",
            "follow_up_limit BETWEEN 0 AND 2",
        ));
        let follow_ups = Table::alter()
            .table(settings::Entity)
            .add_column(days)
            .add_column(most)
            .to_owned();
        manager.alter_table(follow_ups).await?;
        let threads = Table::alter()
            .table(thread::Entity)
            .add_column(json_binary(C::Reasons).default(Expr::cust("'[]'::jsonb")))
            .add_column(timestamp_with_time_zone_null(C::LastIncomingAt))
            .add_column(text_null(C::Note))
            .add_column(text_null(C::PlacementUrl))
            .add_column(timestamp_with_time_zone_null(C::PlacementCheckedAt))
            .add_column(text_null(C::PlacementProblem))
            .add_column(timestamp_with_time_zone_null(C::PlacementRoundAt))
            .to_owned();
        manager.alter_table(threads).await?;
        let in_order = Index::create()
            .name("mentions_threads_in_order")
            .table(thread::Entity)
            .col(C::ProjectId)
            .col(C::State)
            .col(C::UpdatedAt)
            .to_owned();
        manager.create_index(in_order).await?;
        create_replies(manager).await
    }
}

async fn create_replies(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use reply::Column as C;
    let mut thread = ForeignKey::create()
        .name("mentions_replies_thread")
        .from(reply::Entity, C::ThreadId)
        .to(thread::Entity, thread::Column::Id)
        .on_delete(ForeignKeyAction::Restrict)
        .to_owned();
    let replies = Table::create()
        .table(reply::Entity)
        .col(pk_uuid(C::Id))
        .col(uuid(C::ProjectId))
        .col(uuid(C::ThreadId))
        .col(text(C::Text))
        .col(timestamp_with_time_zone(C::ReceivedAt))
        .col(text(C::Origin))
        .col(json_binary(C::Requests))
        .col(timestamp_with_time_zone(C::CreatedAt))
        .foreign_key(&mut thread)
        .check(limit(
            "mentions_replies_origin",
            "origin IN ('person', 'agent')",
        ))
        .to_owned();
    create_workspace_table(manager, replies).await?;
    index_by_workspace(
        manager,
        "mentions_replies_by_workspace",
        reply::Entity,
        C::WorkspaceId,
    )
    .await?;
    let in_order = Index::create()
        .name("mentions_replies_in_order")
        .table(reply::Entity)
        .col(C::ThreadId)
        .col(C::ReceivedAt)
        .col(C::CreatedAt)
        .to_owned();
    manager.create_index(in_order).await
}
