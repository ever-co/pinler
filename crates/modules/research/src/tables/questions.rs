// SPDX-License-Identifier: Apache-2.0
//! What the answers to questions say of their sources: columns of the answers, and one row for each page an answer
//! cited. They are rows of the figures too, made again from the findings of a run when the rules change. A run also
//! keeps the place of its answers in the order they were stored, which never changes.

use ever_pinler_core::name::TableName;
use ever_pinler_db::{DbErr, TableDecl, create_workspace_table};
use sea_orm::sea_query::{Index, IndexCreateStatement, Table};
use sea_orm_migration::schema::{
    big_integer, big_integer_null, integer, integer_null, text, text_null, uuid,
};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};

use super::{answer, run};

const CITATIONS: TableName = TableName::from_static("research_citations");
const ANSWER_COUNTERS: TableName = TableName::from_static("research_answer_counters");

/// A page an answer to a question cited.
pub(crate) mod citation {
    use sea_orm::entity::prelude::*;
    use serde::Serialize;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize)]
    #[sea_orm(table_name = "research_citations")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) workspace_id: Uuid,
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) run_id: Uuid,
        pub(crate) answer_id: Uuid,
        /// The place of the link among the findings of the run.
        pub(crate) position: i32,
        /// The address without the part after `#`.
        pub(crate) page_url: String,
        /// The SHA-256 of that address, by which the page is asked for.
        pub(crate) page_key: String,
        pub(crate) title: Option<String>,
        /// Its host in lower case, without `www.`.
        pub(crate) site: String,
        /// Whose the supplier says it is, such as `project` or `competing`.
        pub(crate) relationship: Option<String>,
        /// The site of the competitor the supplier matched it with.
        pub(crate) matched_domain: Option<String>,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// How many runs with answers a project stored. Its row stays locked while a run is stored, so the places runs get are
/// in the order others can read them.
pub(crate) mod answer_counter {
    use sea_orm::entity::prelude::*;
    use serde::Serialize;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize)]
    #[sea_orm(table_name = "research_answer_counters")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) workspace_id: Uuid,
        /// The project.
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) runs: i64,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

pub(super) fn declared() -> Vec<TableDecl> {
    vec![
        TableDecl::workspace(CITATIONS).entity(citation::Entity),
        TableDecl::workspace(ANSWER_COUNTERS).entity(answer_counter::Entity),
    ]
}

pub(super) struct AddQuestions;

impl MigrationName for AddQuestions {
    fn name(&self) -> &'static str {
        "m0004_research_questions"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for AddQuestions {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        extend_answers(manager).await?;
        create_citations(manager).await?;
        order_runs(manager).await
    }
}

fn index(name: &str) -> IndexCreateStatement {
    Index::create().name(name).to_owned()
}

async fn extend_answers(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use answer::Column as A;
    let columns = Table::alter()
        .table(answer::Entity)
        .add_column(text_null(A::QuestionEngine))
        .add_column(text_null(A::QuestionKey))
        .add_column(text_null(A::Bucket))
        .add_column(integer_null(A::CoveragePosition))
        .add_column(integer_null(A::CompetingPosition))
        .add_column(text_null(A::CompetingHost))
        .to_owned();
    manager.alter_table(columns).await?;
    let captures = index("research_answers_question")
        .table(answer::Entity)
        .col(A::WorkspaceId)
        .col(A::ProjectId)
        .col(A::QuestionKey)
        .col(A::RunCreatedAt)
        .col(A::RunId)
        .to_owned();
    manager.create_index(captures).await
}

async fn create_citations(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use citation::Column as C;
    let citations = Table::create()
        .table(citation::Entity)
        .col(uuid(C::Id))
        .col(uuid(C::ProjectId))
        .col(uuid(C::RunId))
        .col(uuid(C::AnswerId))
        .col(integer(C::Position))
        .col(text(C::PageUrl))
        .col(text(C::PageKey))
        .col(text_null(C::Title))
        .col(text(C::Site))
        .col(text_null(C::Relationship))
        .col(text_null(C::MatchedDomain))
        .primary_key(Index::create().col(C::WorkspaceId).col(C::Id))
        .to_owned();
    create_workspace_table(manager, citations).await?;
    let indexes = [
        index("research_citations_page")
            .table(citation::Entity)
            .col(C::WorkspaceId)
            .col(C::ProjectId)
            .col(C::PageKey)
            .to_owned(),
        index("research_citations_answer")
            .table(citation::Entity)
            .col(C::WorkspaceId)
            .col(C::AnswerId)
            .to_owned(),
        index("research_citations_run")
            .table(citation::Entity)
            .col(C::WorkspaceId)
            .col(C::RunId)
            .to_owned(),
    ];
    for one in indexes {
        manager.create_index(one).await?;
    }
    Ok(())
}

async fn order_runs(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use answer_counter::Column as N;
    use run::Column as R;
    let place = Table::alter()
        .table(run::Entity)
        .add_column(big_integer_null(R::AnswersOrder))
        .to_owned();
    manager.alter_table(place).await?;
    let in_order = index("research_runs_answers_order")
        .table(run::Entity)
        .col(R::WorkspaceId)
        .col(R::ProjectId)
        .col(R::AnswersOrder)
        .unique()
        .to_owned();
    manager.create_index(in_order).await?;
    let counters = Table::create()
        .table(answer_counter::Entity)
        .col(uuid(N::Id))
        .col(big_integer(N::Runs))
        .primary_key(Index::create().col(N::WorkspaceId).col(N::Id))
        .to_owned();
    create_workspace_table(manager, counters).await
}
