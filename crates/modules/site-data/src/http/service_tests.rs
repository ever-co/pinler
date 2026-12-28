// SPDX-License-Identifier: Apache-2.0
//! The service other modules read: the suite of the contract against the tables, and what it reads beyond the suite.
//!
//! Two pages have clicks in the 28 days up to 2026-03-01, one page also before them, and the shoes page was found in
//! the index the day before.

use std::sync::Arc;

use axum::http::StatusCode;
use ever_pinler_core::async_trait;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_site_data_api::figures::{
    DayRange, PageClicksAsked, SearchFilter, SearchGroup, SearchRowsAsked, SiteDataFigures,
};
use ever_pinler_site_data_api::testing::conformance::{self, Bench, Seeded};
use ever_pinler_test_utils::{TEST_NOW, call_in, two_workspaces};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use time::macros::date;
use time::{Date, Duration};

use super::service::SiteDataService;
use super::tests::{COVERING, SOURCE, Server, sample_server};
use crate::SiteDataModule;
use crate::tables::days::{day_state, search_day, search_total, visit_day};
use crate::tables::kinds::{AskedBy, Channel, Data, DayState, IndexState};
use crate::tables::tests::{Row, a_search_day, a_visit_day};
use crate::tables::work::index_state;

const SITE: &str = "https://example.com/";
const SHOES: &str = "https://example.com/shoes";
const BOOTS: &str = "https://example.com/boots";

/// Day, query, page, clicks, impressions and position.
const SEARCHED: [(Date, &str, &str, i64, i64, f64); 3] = [
    (date!(2026 - 02 - 23), "example shoes", SHOES, 10, 100, 2.0),
    (date!(2026 - 03 - 01), "red boots", BOOTS, 5, 300, 6.0),
    (date!(2026 - 01 - 20), "example shoes", SHOES, 4, 80, 3.0),
];

/// Landing page, channel and sessions, all on 2026-02-24.
const VISITED: [(&str, Channel, i64); 3] = [
    ("/shoes", Channel::OrganicSearch, 12),
    ("/shoes", Channel::Direct, 3),
    ("/boots", Channel::OrganicSearch, 2),
];

struct ModuleBench {
    server: Server,
}

impl ModuleBench {
    async fn new() -> Self {
        Self {
            server: sample_server().await,
        }
    }

    fn figures(&self) -> SiteDataService {
        SiteDataService(self.server.host.context(&SiteDataModule))
    }
}

/// The rows of the fixed set, under the connection of the made-up source.
async fn seed_rows(server: &Server, connection: Uuid) {
    let scope = TenantScope::for_workspace(two_workspaces()[0].id);
    let app = server.database.app().await;
    let txn = app.tenant_txn(&scope).await.expect("a transaction");
    let conn = txn.conn();
    let row = || Row::of(&txn, server.project, connection);
    for (day, query, page, clicks, impressions, position) in SEARCHED {
        #[expect(clippy::cast_precision_loss, reason = "small made-up counts")]
        let position_sum = position * impressions as f64;
        let searched = search_day::ActiveModel {
            day: Set(day),
            query: Set(query.to_owned()),
            page: Set(page.to_owned()),
            device: Set("desktop".to_owned()),
            clicks: Set(clicks),
            impressions: Set(impressions),
            position_sum: Set(position_sum),
            ..a_search_day(&row())
        };
        searched.insert(conn).await.expect("a row");
        let total = row();
        search_total::ActiveModel {
            id: Set(total.id),
            workspace_id: Set(total.workspace),
            project_id: Set(server.project),
            connection_id: Set(connection),
            day: Set(day),
            search_type: Set("web".to_owned()),
            country: Set("USA".to_owned()),
            device: Set("desktop".to_owned()),
            clicks: Set(clicks),
            impressions: Set(impressions),
            position_sum: Set(position_sum),
            created_at: Set(TEST_NOW),
            updated_at: Set(TEST_NOW),
        }
        .insert(conn)
        .await
        .expect("a total");
        let read = row();
        day_state::ActiveModel {
            id: Set(read.id),
            workspace_id: Set(read.workspace),
            connection_id: Set(connection),
            data: Set(Data::Search),
            day: Set(day),
            state: Set(DayState::Read),
            settled: Set(true),
            row_count: Set(1),
            attempts: Set(1),
            read_at: Set(Some(TEST_NOW)),
            reason: Set(None),
            created_at: Set(TEST_NOW),
            updated_at: Set(TEST_NOW),
        }
        .insert(conn)
        .await
        .expect("a day");
    }
    for (page, channel, sessions) in VISITED {
        let visited = visit_day::ActiveModel {
            day: Set(date!(2026 - 02 - 24)),
            page: Set(page.to_owned()),
            channel: Set(channel),
            source: Set(None),
            sessions: Set(Some(sessions)),
            ..a_visit_day(&row())
        };
        visited.insert(conn).await.expect("a visit");
    }
    let checked = row();
    index_state::ActiveModel {
        id: Set(checked.id),
        workspace_id: Set(checked.workspace),
        project_id: Set(server.project),
        connection_id: Set(connection),
        page: Set(SHOES.to_owned()),
        state: Set(IndexState::Indexed),
        verdict: Set(Some("PASS".to_owned())),
        coverage: Set(Some("Submitted and indexed".to_owned())),
        last_crawl_at: Set(Some(TEST_NOW - Duration::days(2))),
        report_link: Set(None),
        checked_at: Set(Some(TEST_NOW - Duration::days(1))),
        next_check_at: Set(None),
        asked_by: Set(AskedBy::Person),
        reason: Set(None),
        attempts: Set(1),
        created_at: Set(TEST_NOW),
        updated_at: Set(TEST_NOW),
    }
    .insert(conn)
    .await
    .expect("a check");
    txn.commit().await.expect("kept");
}

#[async_trait]
impl Bench for ModuleBench {
    fn service(&self) -> Arc<dyn SiteDataFigures> {
        Arc::new(self.figures())
    }

    async fn seed(&self, workspace: &Workspace) -> Seeded {
        assert_eq!(
            workspace.id,
            two_workspaces()[0].id,
            "the project is the first workspace's"
        );
        let (status, made) = self.server.connect(SOURCE, COVERING).await;
        assert_eq!(status, StatusCode::OK, "{made}");
        let connection: Option<Uuid> = made["id"].as_str().and_then(|id| id.parse().ok());
        seed_rows(&self.server, connection.expect("an id")).await;
        Seeded {
            project: ProjectId::from(self.server.project),
            site: SITE.to_owned(),
            page: SHOES.to_owned(),
            not_read: date!(2026 - 02 - 24),
        }
    }
}

#[tokio::test]
async fn the_module_keeps_the_rules_of_the_contract() {
    conformance::service(&ModuleBench::new().await).await;
}

#[tokio::test]
async fn the_service_reads_the_numbers_of_the_api_and_says_when_pages_are_cut() {
    let bench = ModuleBench::new().await;
    let [acme, _] = two_workspaces();
    let seeded = bench.seed(&acme).await;
    let figures = bench.figures();
    let call = call_in(&acme);
    let asked = SearchRowsAsked {
        project: seeded.project,
        range: Some(DayRange::new(date!(2026 - 02 - 23), date!(2026 - 03 - 01))),
        filter: SearchFilter {
            query: Some("shoes".to_owned()),
            ..SearchFilter::default()
        },
        group: SearchGroup::Query,
        limit: 5,
    };
    let rows = figures.search_rows(&call, asked).await.expect("an answer");
    let rows = rows.expect("rows");
    let shoes: Vec<(&str, i64, i64, Option<f64>)> = rows
        .rows
        .iter()
        .map(|row| {
            let measures = row.measures;
            (
                row.key.as_str(),
                measures.clicks,
                measures.impressions,
                measures.position,
            )
        })
        .collect();
    assert_eq!(shoes, [("example shoes", 10, 100, Some(2.0))]);
    assert_eq!(rows.days.days, 7);
    let asked = PageClicksAsked {
        project: seeded.project,
        range: None,
        prefix: SHOES.to_owned(),
    };
    let clicks = figures.page_clicks(&call, asked).await.expect("an answer");
    let clicks = clicks.expect("pages");
    assert_eq!(clicks.pages.len(), 1);
    assert!(clicks.complete, "{clicks:?}");
    assert_eq!(clicks.range.days(), 28);
    assert_eq!(
        clicks.range.to,
        date!(2026 - 03 - 01),
        "the newest settled day"
    );
}
