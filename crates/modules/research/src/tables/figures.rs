// SPDX-License-Identifier: Apache-2.0
//! The rows the figures count: one for each answer, link of an answer, rank and site reading of a completed run. They
//! are made from the findings of the run, which stay the source, and can be made again from them at any time.

use ever_pinler_core::name::TableName;
use ever_pinler_db::{DbErr, TableDecl, create_workspace_table};
use sea_orm::sea_query::{Index, IndexCreateStatement, Table};
use sea_orm_migration::schema::{
    big_integer_null, boolean, boolean_null, double_null, integer, integer_null, text, text_null,
    timestamp_with_time_zone, timestamp_with_time_zone_null, uuid,
};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};

use super::run;

const ANSWERS: TableName = TableName::from_static("research_answers");
const ANSWER_SOURCES: TableName = TableName::from_static("research_answer_sources");
const RANK_POINTS: TableName = TableName::from_static("research_rank_points");
const AUTHORITY_READINGS: TableName = TableName::from_static("research_authority_readings");

/// An answer of a run, or a check that recorded none.
pub(crate) mod answer {
    use sea_orm::entity::prelude::*;
    use serde::Serialize;
    use time::OffsetDateTime;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize)]
    #[sea_orm(table_name = "research_answers")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) workspace_id: Uuid,
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) run_id: Uuid,
        #[serde(with = "ever_pinler_core::moment")]
        pub(crate) run_created_at: OffsetDateTime,
        /// The place of the finding in the run.
        pub(crate) position: i32,
        pub(crate) provider_id: String,
        pub(crate) series: String,
        /// Whether there was an answer. False is a check that says there was none.
        pub(crate) returned: bool,
        pub(crate) prompt: Option<String>,
        pub(crate) engine: Option<String>,
        pub(crate) method: Option<String>,
        /// The model that answered, as the supplier names it.
        pub(crate) answered_by: Option<String>,
        pub(crate) market: Option<String>,
        pub(crate) language: Option<String>,
        /// When the supplier says it was captured.
        #[serde(with = "ever_pinler_core::moment::option")]
        pub(crate) captured_at: Option<OffsetDateTime>,
        /// When it was captured, or when its run was started.
        #[serde(with = "ever_pinler_core::moment")]
        pub(crate) measured_at: OffsetDateTime,
        pub(crate) mentioned: Option<bool>,
        pub(crate) cited: Option<bool>,
        /// The same for every reading of one capture.
        pub(crate) capture_key: String,
        /// The engine the question was asked of, as the supplier wrote it.
        pub(crate) question_engine: Option<String>,
        /// The same for every reading of one capture of an answer to the question. Nothing without a question.
        pub(crate) question_key: Option<String>,
        /// Where it falls by what its run says of the sources, as the reports write it.
        pub(crate) bucket: Option<String>,
        /// The place of the finding that counts own pages, when it belongs to this answer alone.
        pub(crate) coverage_position: Option<i32>,
        /// The place and the host of the first link of a competitor, when that is what the bucket says.
        pub(crate) competing_position: Option<i32>,
        pub(crate) competing_host: Option<String>,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// A link of an answer.
pub(crate) mod answer_source {
    use sea_orm::entity::prelude::*;
    use serde::Serialize;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize)]
    #[sea_orm(table_name = "research_answer_sources")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) workspace_id: Uuid,
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) run_id: Uuid,
        pub(crate) answer_id: Uuid,
        /// The host of its address, port included.
        pub(crate) host: String,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// A keyword a run looked for.
pub(crate) mod rank_point {
    use sea_orm::entity::prelude::*;
    use serde::Serialize;
    use time::OffsetDateTime;

    /// What a run says of a keyword.
    #[derive(
        Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize, utoipa::ToSchema,
    )]
    #[sea_orm(rs_type = "String", db_type = "Text", rename_all = "kebab-case")]
    #[serde(rename_all = "kebab-case")]
    #[schema(as = RankStatus)]
    pub(crate) enum Standing {
        /// It has a position.
        Ranked,
        /// The site was found, and the supplier gave no position.
        FoundWithoutPosition,
        /// The site is not among the results the supplier returned.
        OutsideObserved,
        /// There were no results.
        EmptyResults,
        /// Only a part of the results was returned.
        PartialResults,
        Unknown,
    }

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize)]
    #[sea_orm(table_name = "research_rank_points")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) workspace_id: Uuid,
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) run_id: Uuid,
        #[serde(with = "ever_pinler_core::moment")]
        pub(crate) run_created_at: OffsetDateTime,
        /// The place of the finding in the run.
        pub(crate) position: i32,
        pub(crate) provider_id: String,
        pub(crate) series: String,
        pub(crate) keyword: String,
        /// The position in the results, from 1.
        pub(crate) rank: Option<i32>,
        pub(crate) standing: Standing,
        /// How many results the supplier returned.
        pub(crate) returned: Option<i64>,
        /// When the supplier says it was captured.
        #[serde(with = "ever_pinler_core::moment::option")]
        pub(crate) captured_at: Option<OffsetDateTime>,
        /// When it was captured, or when its run was started.
        #[serde(with = "ever_pinler_core::moment")]
        pub(crate) measured_at: OffsetDateTime,
        /// The same for every reading of one capture.
        pub(crate) capture_key: String,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// What a run read of one site in the index of a supplier.
pub(crate) mod authority_reading {
    use sea_orm::entity::prelude::*;
    use serde::Serialize;
    use time::OffsetDateTime;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel, Serialize)]
    #[sea_orm(table_name = "research_authority_readings")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) workspace_id: Uuid,
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) run_id: Uuid,
        pub(crate) provider_id: String,
        /// The host of the site, without `www.`.
        pub(crate) site: String,
        /// When its run completed.
        #[serde(with = "ever_pinler_core::moment")]
        pub(crate) measured_at: OffsetDateTime,
        pub(crate) rank: Option<f64>,
        pub(crate) scale_low: Option<f64>,
        pub(crate) scale_high: Option<f64>,
        pub(crate) referring_domains: Option<f64>,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

pub(super) fn declared() -> Vec<TableDecl> {
    vec![
        TableDecl::workspace(ANSWERS).entity(answer::Entity),
        TableDecl::workspace(ANSWER_SOURCES).entity(answer_source::Entity),
        TableDecl::workspace(RANK_POINTS).entity(rank_point::Entity),
        TableDecl::workspace(AUTHORITY_READINGS).entity(authority_reading::Entity),
    ]
}

pub(super) struct CreateFigures;

impl MigrationName for CreateFigures {
    fn name(&self) -> &'static str {
        "m0003_research_figures"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateFigures {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        mark_runs(manager).await?;
        create_answers(manager).await?;
        create_rank_points(manager).await?;
        create_authority_readings(manager).await
    }
}

fn index(name: &str) -> IndexCreateStatement {
    Index::create().name(name).to_owned()
}

/// A run keeps the version of the rules its rows were made with. A run of before has none, so its rows are made when a
/// figure first asks for them.
async fn mark_runs(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use run::Column as R;
    let mark = Table::alter()
        .table(run::Entity)
        .add_column(integer(R::Figures).default(0))
        .to_owned();
    manager.alter_table(mark).await?;
    let waiting = index("research_runs_figures")
        .table(run::Entity)
        .col(R::WorkspaceId)
        .col(R::ProjectId)
        .col(R::Figures)
        .to_owned();
    manager.create_index(waiting).await
}

async fn create_answers(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use answer::Column as A;
    use answer_source::Column as S;
    let answers = Table::create()
        .table(answer::Entity)
        .col(uuid(A::Id))
        .col(uuid(A::ProjectId))
        .col(uuid(A::RunId))
        .col(timestamp_with_time_zone(A::RunCreatedAt))
        .col(integer(A::Position))
        .col(text(A::ProviderId))
        .col(text(A::Series))
        .col(boolean(A::Returned))
        .col(text_null(A::Prompt))
        .col(text_null(A::Engine))
        .col(text_null(A::Method))
        .col(text_null(A::AnsweredBy))
        .col(text_null(A::Market))
        .col(text_null(A::Language))
        .col(timestamp_with_time_zone_null(A::CapturedAt))
        .col(timestamp_with_time_zone(A::MeasuredAt))
        .col(boolean_null(A::Mentioned))
        .col(boolean_null(A::Cited))
        .col(text(A::CaptureKey))
        .primary_key(Index::create().col(A::WorkspaceId).col(A::Id))
        .to_owned();
    create_workspace_table(manager, answers).await?;
    let sources = Table::create()
        .table(answer_source::Entity)
        .col(uuid(S::Id))
        .col(uuid(S::ProjectId))
        .col(uuid(S::RunId))
        .col(uuid(S::AnswerId))
        .col(text(S::Host))
        .primary_key(Index::create().col(S::WorkspaceId).col(S::Id))
        .to_owned();
    create_workspace_table(manager, sources).await?;
    let indexes = [
        index("research_answers_place")
            .table(answer::Entity)
            .col(A::WorkspaceId)
            .col(A::RunId)
            .col(A::Position)
            .unique()
            .to_owned(),
        index("research_answers_capture")
            .table(answer::Entity)
            .col(A::WorkspaceId)
            .col(A::ProjectId)
            .col(A::CaptureKey)
            .col(A::RunCreatedAt)
            .col(A::RunId)
            .to_owned(),
        index("research_answers_measured")
            .table(answer::Entity)
            .col(A::WorkspaceId)
            .col(A::ProjectId)
            .col(A::MeasuredAt)
            .to_owned(),
        index("research_answer_sources_answer")
            .table(answer_source::Entity)
            .col(S::WorkspaceId)
            .col(S::AnswerId)
            .to_owned(),
        index("research_answer_sources_run")
            .table(answer_source::Entity)
            .col(S::WorkspaceId)
            .col(S::RunId)
            .to_owned(),
    ];
    for one in indexes {
        manager.create_index(one).await?;
    }
    Ok(())
}

async fn create_rank_points(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use rank_point::Column as P;
    let points = Table::create()
        .table(rank_point::Entity)
        .col(uuid(P::Id))
        .col(uuid(P::ProjectId))
        .col(uuid(P::RunId))
        .col(timestamp_with_time_zone(P::RunCreatedAt))
        .col(integer(P::Position))
        .col(text(P::ProviderId))
        .col(text(P::Series))
        .col(text(P::Keyword))
        .col(integer_null(P::Rank))
        .col(text(P::Standing))
        .col(big_integer_null(P::Returned))
        .col(timestamp_with_time_zone_null(P::CapturedAt))
        .col(timestamp_with_time_zone(P::MeasuredAt))
        .col(text(P::CaptureKey))
        .primary_key(Index::create().col(P::WorkspaceId).col(P::Id))
        .to_owned();
    create_workspace_table(manager, points).await?;
    let indexes = [
        index("research_rank_points_place")
            .table(rank_point::Entity)
            .col(P::WorkspaceId)
            .col(P::RunId)
            .col(P::Position)
            .unique()
            .to_owned(),
        index("research_rank_points_capture")
            .table(rank_point::Entity)
            .col(P::WorkspaceId)
            .col(P::ProjectId)
            .col(P::CaptureKey)
            .col(P::RunCreatedAt)
            .col(P::RunId)
            .to_owned(),
        index("research_rank_points_measured")
            .table(rank_point::Entity)
            .col(P::WorkspaceId)
            .col(P::ProjectId)
            .col(P::MeasuredAt)
            .to_owned(),
    ];
    for one in indexes {
        manager.create_index(one).await?;
    }
    Ok(())
}

async fn create_authority_readings(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use authority_reading::Column as R;
    let readings = Table::create()
        .table(authority_reading::Entity)
        .col(uuid(R::Id))
        .col(uuid(R::ProjectId))
        .col(uuid(R::RunId))
        .col(text(R::ProviderId))
        .col(text(R::Site))
        .col(timestamp_with_time_zone(R::MeasuredAt))
        .col(double_null(R::Rank))
        .col(double_null(R::ScaleLow))
        .col(double_null(R::ScaleHigh))
        .col(double_null(R::ReferringDomains))
        .primary_key(Index::create().col(R::WorkspaceId).col(R::Id))
        .to_owned();
    create_workspace_table(manager, readings).await?;
    let indexes = [
        index("research_authority_readings_run")
            .table(authority_reading::Entity)
            .col(R::WorkspaceId)
            .col(R::RunId)
            .to_owned(),
        index("research_authority_readings_newest")
            .table(authority_reading::Entity)
            .col(R::WorkspaceId)
            .col(R::ProjectId)
            .col(R::MeasuredAt)
            .to_owned(),
    ];
    for one in indexes {
        manager.create_index(one).await?;
    }
    Ok(())
}
