// SPDX-License-Identifier: Apache-2.0
//! The tables of the module: crawls, the pages they read, the links between those pages, and the issues found.

use ever_pinler_core::name::TableName;
use ever_pinler_db::{DbErr, TableDecl, create_workspace_table};
use sea_orm::sea_query::{ConditionalStatement, Expr, ExprTrait, Index, Table};
use sea_orm_migration::schema::{
    big_integer_null, boolean, integer, integer_null, json_binary, json_binary_null, text,
    text_null, timestamp_with_time_zone, timestamp_with_time_zone_null, uuid, uuid_null,
};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};

pub(crate) const CRAWLS: TableName = TableName::from_static("audits_crawls");
pub(crate) const PAGES: TableName = TableName::from_static("audits_pages");
pub(crate) const LINKS: TableName = TableName::from_static("audits_links");
pub(crate) const ISSUES: TableName = TableName::from_static("audits_issues");
pub(crate) const IDEAS: TableName = TableName::from_static("audits_link_ideas");

/// One crawl of one site.
pub(crate) mod crawl {
    use sea_orm::entity::prelude::*;
    use serde::Serialize;
    use time::OffsetDateTime;

    /// How far a crawl is.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize)]
    #[sea_orm(rs_type = "String", db_type = "Text", rename_all = "snake_case")]
    #[serde(rename_all = "snake_case")]
    pub(crate) enum State {
        /// It reads pages, one round after the other.
        Running,
        /// A person paused it. It goes on where it stopped.
        Paused,
        /// A person stopped it. Its next round checks what was read and ends it.
        Stopping,
        /// It read every page it could, and its issues are found.
        Done,
        /// A person stopped it, and its issues are found for the pages it read.
        Stopped,
        /// It could not go on.
        Failed,
    }

    impl State {
        /// Whether the crawl is over.
        pub(crate) fn is_over(self) -> bool {
            matches!(self, Self::Done | Self::Stopped | Self::Failed)
        }
    }

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel, Serialize)]
    #[sea_orm(table_name = "audits_crawls")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) workspace_id: Uuid,
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) project_id: Option<Uuid>,
        /// The first address.
        pub(crate) start: String,
        pub(crate) state: State,
        /// The plan of the crawl: limits, speed, include and exclude rules.
        pub(crate) plan: Json,
        /// What is left to read, between two rounds. None: the crawl did not begin, or it is over.
        pub(crate) frontier: Option<Json>,
        /// Whether the site holds more than the limits let the crawl read.
        pub(crate) is_cut: bool,
        /// Addresses that wait to be read. What a crawl that is over left.
        pub(crate) waiting: i32,
        /// The rules for crawlers and the sitemaps of the site.
        pub(crate) site: Option<Json>,
        /// Addresses read so far.
        pub(crate) pages: i32,
        /// Rounds written so far. A round writes only when no other wrote before it.
        pub(crate) turn: i32,
        /// Issues by severity, once the crawl is over.
        pub(crate) errors: i32,
        pub(crate) warnings: i32,
        pub(crate) notices: i32,
        /// The health score from 0 to 100, once the crawl is over.
        pub(crate) health: Option<i32>,
        /// Why it failed, or what it left out.
        pub(crate) message: Option<String>,
        #[serde(with = "ever_pinler_core::moment")]
        pub(crate) created_at: OffsetDateTime,
        #[serde(with = "ever_pinler_core::moment::option")]
        pub(crate) ended_at: Option<OffsetDateTime>,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// One address a crawl read.
pub(crate) mod page {
    use sea_orm::entity::prelude::*;
    use serde::Serialize;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel, Serialize)]
    #[sea_orm(table_name = "audits_pages")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) workspace_id: Uuid,
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) crawl_id: Uuid,
        /// Its place in the crawl, from 0.
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) place: i32,
        pub(crate) asked: String,
        pub(crate) address: String,
        pub(crate) status: Option<i32>,
        pub(crate) outcome: String,
        pub(crate) depth: Option<i32>,
        pub(crate) title: Option<String>,
        pub(crate) words: i32,
        pub(crate) first_byte_ms: Option<i32>,
        pub(crate) bytes: Option<i64>,
        pub(crate) links_out: i32,
        pub(crate) links_in: i32,
        /// What the rules of the whole site compare: the page without its links.
        pub(crate) line: Json,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// One link of a page to an address of the site.
pub(crate) mod link {
    use sea_orm::entity::prelude::*;
    use serde::Serialize;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize)]
    #[sea_orm(table_name = "audits_links")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) workspace_id: Uuid,
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) crawl_id: Uuid,
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) from_place: i32,
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) to_address: String,
        /// Whether the address belongs to the site.
        pub(crate) inside: bool,
        pub(crate) anchor: String,
        /// The part of the page it stands in.
        pub(crate) place: String,
        pub(crate) nofollow: bool,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// One issue a rule found in a crawl.
pub(crate) mod issue {
    use sea_orm::entity::prelude::*;
    use serde::Serialize;

    /// An issue compared with the crawl before.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize)]
    #[sea_orm(rs_type = "String", db_type = "Text", rename_all = "snake_case")]
    #[serde(rename_all = "snake_case")]
    pub(crate) enum Change {
        /// The crawl before did not find it.
        New,
        /// The crawl before found it too.
        Open,
        /// The crawl before found it, and this one does not.
        Fixed,
    }

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel, Serialize)]
    #[sea_orm(table_name = "audits_issues")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) workspace_id: Uuid,
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) crawl_id: Uuid,
        /// Rule, page and part: the same issue has the same key in every crawl.
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) key: String,
        pub(crate) rule: String,
        pub(crate) severity: String,
        pub(crate) address: String,
        pub(crate) part: Option<String>,
        pub(crate) evidence: String,
        pub(crate) related: Json,
        pub(crate) change: Change,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// One idea for a link within the site, found when its crawl ended.
pub(crate) mod idea {
    use sea_orm::entity::prelude::*;
    use serde::Serialize;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel, Serialize)]
    #[sea_orm(table_name = "audits_link_ideas")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) workspace_id: Uuid,
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) crawl_id: Uuid,
        /// Its place among the ideas of the crawl, from 0.
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) place: i32,
        /// The page that could link.
        pub(crate) from_address: String,
        /// The page it could link to.
        pub(crate) to_address: String,
        /// The words their titles share.
        pub(crate) shared: Json,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// The tables, as the host checks them against their entities.
pub(crate) fn declared() -> Vec<TableDecl> {
    vec![
        TableDecl::workspace(CRAWLS).entity(crawl::Entity),
        TableDecl::workspace(PAGES).entity(page::Entity),
        TableDecl::workspace(LINKS).entity(link::Entity),
        TableDecl::workspace(ISSUES).entity(issue::Entity),
        TableDecl::workspace(IDEAS).entity(idea::Entity),
    ]
}

pub(crate) fn migrations() -> Vec<Box<dyn MigrationTrait>> {
    vec![Box::new(CreateTables)]
}

struct CreateTables;

impl MigrationName for CreateTables {
    fn name(&self) -> &'static str {
        "m0001_audits"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateTables {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create_crawls(manager).await?;
        create_records(manager).await
    }
}

/// The table of crawls, with its rule of one crawl at a time per workspace.
async fn create_crawls(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use crawl::Column as C;
    let crawls = Table::create()
        .table(crawl::Entity)
        .col(uuid(C::Id))
        .col(uuid_null(C::ProjectId))
        .col(text(C::Start))
        .col(text(C::State))
        .col(json_binary(C::Plan))
        .col(json_binary_null(C::Frontier))
        .col(boolean(C::IsCut))
        .col(integer(C::Waiting))
        .col(json_binary_null(C::Site))
        .col(integer(C::Pages))
        .col(integer(C::Turn))
        .col(integer(C::Errors))
        .col(integer(C::Warnings))
        .col(integer(C::Notices))
        .col(integer_null(C::Health))
        .col(text_null(C::Message))
        .col(timestamp_with_time_zone(C::CreatedAt))
        .col(timestamp_with_time_zone_null(C::EndedAt))
        .primary_key(Index::create().col(C::WorkspaceId).col(C::Id))
        .to_owned();
    create_workspace_table(manager, crawls).await?;
    let one_at_a_time = Index::create()
        .name("audits_crawls_one_at_a_time")
        .table(crawl::Entity)
        .col(C::WorkspaceId)
        .unique()
        .and_where(Expr::col(C::State).is_in(["running", "stopping", "paused"]))
        .to_owned();
    manager.create_index(one_at_a_time).await?;
    Ok(())
}

/// The tables of what crawls read and found.
async fn create_records(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use idea::Column as D;
    use issue::Column as I;
    use link::Column as L;
    use page::Column as P;
    let pages = Table::create()
        .table(page::Entity)
        .col(uuid(P::CrawlId))
        .col(integer(P::Place))
        .col(text(P::Asked))
        .col(text(P::Address))
        .col(integer_null(P::Status))
        .col(text(P::Outcome))
        .col(integer_null(P::Depth))
        .col(text_null(P::Title))
        .col(integer(P::Words))
        .col(integer_null(P::FirstByteMs))
        .col(big_integer_null(P::Bytes))
        .col(integer(P::LinksOut))
        .col(integer(P::LinksIn))
        .col(json_binary(P::Line))
        .primary_key(
            Index::create()
                .col(P::WorkspaceId)
                .col(P::CrawlId)
                .col(P::Place),
        )
        .to_owned();
    create_workspace_table(manager, pages).await?;
    let links = Table::create()
        .table(link::Entity)
        .col(uuid(L::CrawlId))
        .col(integer(L::FromPlace))
        .col(text(L::ToAddress))
        .col(boolean(L::Inside))
        .col(text(L::Anchor))
        .col(text(L::Place))
        .col(boolean(L::Nofollow))
        .primary_key(
            Index::create()
                .col(L::WorkspaceId)
                .col(L::CrawlId)
                .col(L::FromPlace)
                .col(L::ToAddress),
        )
        .to_owned();
    create_workspace_table(manager, links).await?;
    let issues = Table::create()
        .table(issue::Entity)
        .col(uuid(I::CrawlId))
        .col(text(I::Key))
        .col(text(I::Rule))
        .col(text(I::Severity))
        .col(text(I::Address))
        .col(text_null(I::Part))
        .col(text(I::Evidence))
        .col(json_binary(I::Related))
        .col(text(I::Change))
        .primary_key(
            Index::create()
                .col(I::WorkspaceId)
                .col(I::CrawlId)
                .col(I::Key),
        )
        .to_owned();
    create_workspace_table(manager, issues).await?;
    let ideas = Table::create()
        .table(idea::Entity)
        .col(uuid(D::CrawlId))
        .col(integer(D::Place))
        .col(text(D::FromAddress))
        .col(text(D::ToAddress))
        .col(json_binary(D::Shared))
        .primary_key(
            Index::create()
                .col(D::WorkspaceId)
                .col(D::CrawlId)
                .col(D::Place),
        )
        .to_owned();
    create_workspace_table(manager, ideas).await
}
