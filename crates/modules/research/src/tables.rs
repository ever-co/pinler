// SPDX-License-Identifier: Apache-2.0
//! The tables of the module: runs with what each one found and advises, the actions made of that advice, briefs,
//! estimates, the schedules that repeat a run and the watchlist of checks a project keeps, and the rows its figures
//! count. A run keeps its observations, recommendations and cost in the JSON form the old app stored, member for
//! member, so a saved result reads back exactly as the supplier gave it.

mod figures;
mod held_results;
mod questions;

use ever_pinler_core::name::TableName;
use ever_pinler_db::{DbErr, TableDecl, create_workspace_table};
use sea_orm::sea_query::{Index, IndexCreateStatement, Table};
use sea_orm_migration::schema::{
    boolean, integer, integer_null, json_binary, json_binary_null, text, text_null,
    timestamp_with_time_zone, timestamp_with_time_zone_null, uuid, uuid_null,
};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};

pub(crate) use figures::{answer, answer_source, authority_reading, rank_point};
pub(crate) use held_results::held;
pub(crate) use questions::{answer_counter, citation};

pub(crate) const RUNS: TableName = TableName::from_static("research_runs");
pub(crate) const ACTIONS: TableName = TableName::from_static("research_actions");
pub(crate) const BRIEFS: TableName = TableName::from_static("research_briefs");
pub(crate) const ESTIMATES: TableName = TableName::from_static("research_estimates");
pub(crate) const SCHEDULES: TableName = TableName::from_static("research_schedules");
pub(crate) const WATCHLIST: TableName = TableName::from_static("research_watchlist");

/// One run of one operation of a supplier for a project.
pub(crate) mod run {
    use sea_orm::entity::prelude::*;
    use serde::Serialize;
    use time::OffsetDateTime;

    /// Where a run stands.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize)]
    #[sea_orm(rs_type = "String", db_type = "Text", rename_all = "snake_case")]
    #[serde(rename_all = "snake_case")]
    pub(crate) enum Status {
        /// Stored, waiting for its turn.
        Queued,
        /// The supplier is being asked.
        Running,
        /// Its findings are stored.
        Completed,
        /// It ended without findings, with a sentence.
        Failed,
    }

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel, Serialize)]
    #[sea_orm(table_name = "research_runs")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) workspace_id: Uuid,
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) project_id: Uuid,
        /// The schedule that started it.
        pub(crate) schedule_id: Option<Uuid>,
        /// The key a repeated request is known by, unique in the project.
        pub(crate) request_key: Option<String>,
        /// The supplier, by the id its plugin is kept under.
        pub(crate) provider_id: String,
        pub(crate) capability: String,
        /// The values of the supplier's form.
        pub(crate) input: Json,
        /// SHA-256 over what makes two runs comparable.
        pub(crate) series: String,
        pub(crate) status: Status,
        /// The sentence of a failed run.
        pub(crate) error: Option<String>,
        pub(crate) observations: Json,
        pub(crate) recommendations: Json,
        pub(crate) cost: Option<Json>,
        #[serde(with = "ever_pinler_core::moment")]
        pub(crate) created_at: OffsetDateTime,
        #[serde(with = "ever_pinler_core::moment::option")]
        pub(crate) started_at: Option<OffsetDateTime>,
        #[serde(with = "ever_pinler_core::moment::option")]
        pub(crate) completed_at: Option<OffsetDateTime>,
        /// The version of the rules its rows of figures were made with. Zero when it has none.
        pub(crate) figures: i32,
        /// The place of its answers among those of the project, in the order runs were completed. Given once, so a
        /// reader that copied them up to a place never meets them again.
        pub(crate) answers_order: Option<i64>,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// A recommendation of a completed run, as work of the project.
pub(crate) mod action {
    use sea_orm::entity::prelude::*;
    use serde::Serialize;
    use time::OffsetDateTime;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize)]
    #[sea_orm(table_name = "research_actions")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) workspace_id: Uuid,
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) run_id: Uuid,
        /// The place of its recommendation in the run.
        pub(crate) ordinal: i32,
        pub(crate) title: String,
        pub(crate) reason: String,
        /// The places of the observations that show it.
        pub(crate) evidence: Json,
        pub(crate) priority: String,
        pub(crate) status: String,
        pub(crate) owner: Option<String>,
        pub(crate) external_ref: Option<String>,
        pub(crate) verification_run_id: Option<Uuid>,
        #[serde(with = "ever_pinler_core::moment")]
        pub(crate) created_at: OffsetDateTime,
        #[serde(with = "ever_pinler_core::moment")]
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// A brief of one completed run.
pub(crate) mod brief {
    use sea_orm::entity::prelude::*;
    use serde::Serialize;
    use time::OffsetDateTime;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize)]
    #[sea_orm(table_name = "research_briefs")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) workspace_id: Uuid,
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) run_id: Uuid,
        pub(crate) title: String,
        #[serde(with = "ever_pinler_core::moment")]
        pub(crate) created_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// What a run would use of the supplier, and what runs of its series cost before.
pub(crate) mod estimate {
    use sea_orm::entity::prelude::*;
    use serde::Serialize;
    use time::OffsetDateTime;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel, Serialize)]
    #[sea_orm(table_name = "research_estimates")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) workspace_id: Uuid,
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) provider_id: String,
        pub(crate) capability: String,
        pub(crate) series: String,
        /// 1 when a run counts against the month, else 0.
        pub(crate) metered_runs: i32,
        /// The calls a run plans, for an offer counted per call.
        pub(crate) planned_calls: Option<i32>,
        /// What runs of the series cost, when every one of them names one currency.
        pub(crate) cost: Option<Json>,
        #[serde(with = "ever_pinler_core::moment")]
        pub(crate) created_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// A run a project repeats on a clock.
pub(crate) mod schedule {
    use sea_orm::entity::prelude::*;
    use serde::Serialize;
    use time::OffsetDateTime;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize)]
    #[sea_orm(table_name = "research_schedules")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) workspace_id: Uuid,
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) provider_id: String,
        pub(crate) capability: String,
        pub(crate) input: Json,
        /// How many minutes lie between two runs.
        pub(crate) interval_minutes: i32,
        /// The minute of the day somebody chose, on the clock of the project.
        pub(crate) at_minute: Option<i32>,
        /// The day of the week somebody chose, 1 for Monday to 7 for Sunday.
        pub(crate) on_weekday: Option<i32>,
        /// When the next run is due.
        #[serde(with = "ever_pinler_core::moment")]
        pub(crate) next_run_at: OffsetDateTime,
        /// Whether it runs. A paused schedule keeps its next time.
        pub(crate) enabled: bool,
        #[serde(with = "ever_pinler_core::moment")]
        pub(crate) created_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// A check a project keeps to run or schedule again: a keyword, a buyer question, a page, a domain or anything else.
pub(crate) mod watch {
    use sea_orm::entity::prelude::*;
    use serde::Serialize;
    use time::OffsetDateTime;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize)]
    #[sea_orm(table_name = "research_watchlist")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) workspace_id: Uuid,
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) name: String,
        /// keyword, prompt, page, domain or custom.
        pub(crate) kind: String,
        pub(crate) provider_id: String,
        pub(crate) capability: String,
        pub(crate) input: Json,
        /// The run whose finding it was saved from.
        pub(crate) source_run_id: Option<Uuid>,
        /// The place of that finding in the run.
        pub(crate) source_observation: Option<i32>,
        #[serde(with = "ever_pinler_core::moment")]
        pub(crate) created_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// The tables, in the order they are made.
pub(crate) fn declared() -> Vec<TableDecl> {
    let mut tables = vec![
        TableDecl::workspace(RUNS).entity(run::Entity),
        TableDecl::workspace(ACTIONS).entity(action::Entity),
        TableDecl::workspace(BRIEFS).entity(brief::Entity),
        TableDecl::workspace(ESTIMATES).entity(estimate::Entity),
        TableDecl::workspace(SCHEDULES).entity(schedule::Entity),
        TableDecl::workspace(WATCHLIST).entity(watch::Entity),
    ];
    tables.extend(figures::declared());
    tables.extend(questions::declared());
    tables.push(held_results::declared());
    tables
}

pub(crate) fn migrations() -> Vec<Box<dyn MigrationTrait>> {
    vec![
        Box::new(CreateTables),
        Box::new(CreateSchedules),
        Box::new(figures::CreateFigures),
        Box::new(questions::AddQuestions),
        Box::new(held_results::HoldResults),
        Box::new(ChooseTimes),
    ]
}

struct CreateTables;

impl MigrationName for CreateTables {
    fn name(&self) -> &'static str {
        "m0001_research"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateTables {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create_runs(manager).await?;
        create_actions(manager).await?;
        create_briefs_and_estimates(manager).await
    }
}

fn index(name: &str) -> IndexCreateStatement {
    Index::create().name(name).to_owned()
}

async fn create_runs(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use run::Column as R;
    let runs = Table::create()
        .table(run::Entity)
        .col(uuid(R::Id))
        .col(uuid(R::ProjectId))
        .col(uuid_null(R::ScheduleId))
        .col(text_null(R::RequestKey))
        .col(text(R::ProviderId))
        .col(text(R::Capability))
        .col(json_binary(R::Input))
        .col(text(R::Series))
        .col(text(R::Status))
        .col(text_null(R::Error))
        .col(json_binary(R::Observations))
        .col(json_binary(R::Recommendations))
        .col(json_binary_null(R::Cost))
        .col(timestamp_with_time_zone(R::CreatedAt))
        .col(timestamp_with_time_zone_null(R::StartedAt))
        .col(timestamp_with_time_zone_null(R::CompletedAt))
        .primary_key(Index::create().col(R::WorkspaceId).col(R::Id))
        .to_owned();
    create_workspace_table(manager, runs).await?;
    let indexes = [
        index("research_runs_request_key")
            .table(run::Entity)
            .col(R::WorkspaceId)
            .col(R::ProjectId)
            .col(R::RequestKey)
            .unique()
            .to_owned(),
        index("research_runs_newest")
            .table(run::Entity)
            .col(R::WorkspaceId)
            .col(R::ProjectId)
            .col(R::CreatedAt)
            .col(R::Id)
            .to_owned(),
        index("research_runs_series")
            .table(run::Entity)
            .col(R::WorkspaceId)
            .col(R::ProjectId)
            .col(R::Series)
            .col(R::CompletedAt)
            .to_owned(),
    ];
    for one in indexes {
        manager.create_index(one).await?;
    }
    Ok(())
}

async fn create_actions(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use action::Column as A;
    let actions = Table::create()
        .table(action::Entity)
        .col(uuid(A::Id))
        .col(uuid(A::ProjectId))
        .col(uuid(A::RunId))
        .col(integer(A::Ordinal))
        .col(text(A::Title))
        .col(text(A::Reason))
        .col(json_binary(A::Evidence))
        .col(text(A::Priority))
        .col(text(A::Status))
        .col(text_null(A::Owner))
        .col(text_null(A::ExternalRef))
        .col(uuid_null(A::VerificationRunId))
        .col(timestamp_with_time_zone(A::CreatedAt))
        .col(timestamp_with_time_zone(A::UpdatedAt))
        .primary_key(Index::create().col(A::WorkspaceId).col(A::Id))
        .to_owned();
    create_workspace_table(manager, actions).await?;
    let indexes = [
        index("research_actions_recommendation")
            .table(action::Entity)
            .col(A::WorkspaceId)
            .col(A::RunId)
            .col(A::Ordinal)
            .unique()
            .to_owned(),
        index("research_actions_open")
            .table(action::Entity)
            .col(A::WorkspaceId)
            .col(A::ProjectId)
            .col(A::Status)
            .col(A::CreatedAt)
            .to_owned(),
    ];
    for one in indexes {
        manager.create_index(one).await?;
    }
    Ok(())
}

async fn create_briefs_and_estimates(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use brief::Column as B;
    use estimate::Column as E;
    let briefs = Table::create()
        .table(brief::Entity)
        .col(uuid(B::Id))
        .col(uuid(B::ProjectId))
        .col(uuid(B::RunId))
        .col(text(B::Title))
        .col(timestamp_with_time_zone(B::CreatedAt))
        .primary_key(Index::create().col(B::WorkspaceId).col(B::Id))
        .to_owned();
    create_workspace_table(manager, briefs).await?;
    let estimates = Table::create()
        .table(estimate::Entity)
        .col(uuid(E::Id))
        .col(uuid(E::ProjectId))
        .col(text(E::ProviderId))
        .col(text(E::Capability))
        .col(text(E::Series))
        .col(integer(E::MeteredRuns))
        .col(integer_null(E::PlannedCalls))
        .col(json_binary_null(E::Cost))
        .col(timestamp_with_time_zone(E::CreatedAt))
        .primary_key(Index::create().col(E::WorkspaceId).col(E::Id))
        .to_owned();
    create_workspace_table(manager, estimates).await?;
    let indexes = [
        index("research_briefs_run")
            .table(brief::Entity)
            .col(B::WorkspaceId)
            .col(B::RunId)
            .unique()
            .to_owned(),
        index("research_briefs_newest")
            .table(brief::Entity)
            .col(B::WorkspaceId)
            .col(B::ProjectId)
            .col(B::CreatedAt)
            .col(B::Id)
            .to_owned(),
        index("research_estimates_newest")
            .table(estimate::Entity)
            .col(E::WorkspaceId)
            .col(E::ProjectId)
            .col(E::CreatedAt)
            .col(E::Id)
            .to_owned(),
    ];
    for one in indexes {
        manager.create_index(one).await?;
    }
    Ok(())
}

struct CreateSchedules;

impl MigrationName for CreateSchedules {
    fn name(&self) -> &'static str {
        "m0002_research_schedules"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateSchedules {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create_schedules(manager).await?;
        create_watchlist(manager).await
    }
}

async fn create_schedules(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use schedule::Column as S;
    let schedules = Table::create()
        .table(schedule::Entity)
        .col(uuid(S::Id))
        .col(uuid(S::ProjectId))
        .col(text(S::ProviderId))
        .col(text(S::Capability))
        .col(json_binary(S::Input))
        .col(integer(S::IntervalMinutes))
        .col(timestamp_with_time_zone(S::NextRunAt))
        .col(boolean(S::Enabled))
        .col(timestamp_with_time_zone(S::CreatedAt))
        .primary_key(Index::create().col(S::WorkspaceId).col(S::Id))
        .to_owned();
    create_workspace_table(manager, schedules).await?;
    let newest = index("research_schedules_newest")
        .table(schedule::Entity)
        .col(S::WorkspaceId)
        .col(S::ProjectId)
        .col(S::CreatedAt)
        .col(S::Id)
        .to_owned();
    manager.create_index(newest).await
}

/// The hour and the day of the week somebody may choose for a schedule.
struct ChooseTimes;

impl MigrationName for ChooseTimes {
    fn name(&self) -> &'static str {
        "m0006_research_schedule_times"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for ChooseTimes {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let times = Table::alter()
            .table(schedule::Entity)
            .add_column(integer_null(schedule::Column::AtMinute))
            .add_column(integer_null(schedule::Column::OnWeekday))
            .to_owned();
        manager.alter_table(times).await
    }
}

async fn create_watchlist(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use watch::Column as W;
    let watchlist = Table::create()
        .table(watch::Entity)
        .col(uuid(W::Id))
        .col(uuid(W::ProjectId))
        .col(text(W::Name))
        .col(text(W::Kind))
        .col(text(W::ProviderId))
        .col(text(W::Capability))
        .col(json_binary(W::Input))
        .col(uuid_null(W::SourceRunId))
        .col(integer_null(W::SourceObservation))
        .col(timestamp_with_time_zone(W::CreatedAt))
        .primary_key(Index::create().col(W::WorkspaceId).col(W::Id))
        .to_owned();
    create_workspace_table(manager, watchlist).await?;
    let newest = index("research_watchlist_newest")
        .table(watch::Entity)
        .col(W::WorkspaceId)
        .col(W::ProjectId)
        .col(W::CreatedAt)
        .col(W::Id)
        .to_owned();
    manager.create_index(newest).await
}
