// SPDX-License-Identifier: Apache-2.0
//! The page of all projects with the real modules behind it, over one database: every project with its own figures, and
//! the same number of statements for one project as for 200.
#![cfg(all(
    feature = "overview",
    feature = "projects",
    feature = "research",
    feature = "site-data",
    feature = "visibility"
))]
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use ever_pinler_db::testing::{Sent, TestDatabase};
use ever_pinler_mod_overview::OverviewModule;
use ever_pinler_mod_projects::ProjectsModule;
use ever_pinler_mod_research::ResearchModule;
use ever_pinler_mod_site_data::SiteDataModule;
use ever_pinler_mod_visibility::VisibilityModule;
use ever_pinler_module_api::Module;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_projects_api::Projects;
use ever_pinler_research_data_api::ResearchData;
use ever_pinler_site_data_api::figures::SiteDataFigures;
use ever_pinler_test_utils::{operator_of, two_workspaces};
use ever_pinler_visibility_api::NamedInAnswers;
use sea_orm::ConnectionTrait as _;
use serde_json::{Value, json};

/// Projects of a workspace, numbered from 1, each measured by all three modules in its own way. Project `n` has `n`
/// clicks and `10 n` impressions at position 4 on 24 February, one answer of that day, which names its brand where `n`
/// is even, and one keyword at position `5 (n % 5)`, apart from each fifth, which tracks none.
const MEASURED: &str = "
WITH numbers AS (
    SELECT n, ('00000000-0000-7000-8000-' || lpad(to_hex($FIRST + n), 12, '0'))::uuid AS id
    FROM generate_series(1, $COUNT) AS n
), made AS (
    INSERT INTO projects_projects (id, workspace_id, name, domain, market, language, created_at)
    SELECT id, '$WORKSPACE', 'Project ' || n, 'site-' || n || '.example.com', 'US', 'en',
           timestamptz '2026-01-01' + n * interval '1 minute'
    FROM numbers
), connected AS (
    INSERT INTO site_data_connections (id, project_id, site_host, plugin_id, property, property_label, scope_kind,
        scope_value, gives_search, gives_visits, gives_index, engine, state, revision, workspace_id, created_at,
        updated_at)
    SELECT id, id, 'site-' || n || '.example.com', 'ever.site-source.example', 'site-' || n, 'Site', 'domain',
           'site-' || n || '.example.com', true, false, false, 'example', 'ready', 1, '$WORKSPACE', now(), now()
    FROM numbers
), read_days AS (
    INSERT INTO site_data_day_states (id, connection_id, data, day, state, settled, row_count, attempts, read_at,
        workspace_id, created_at, updated_at)
    SELECT gen_random_uuid(), id, 'search', date '2026-02-24', 'read', true, 1, 1, now(), '$WORKSPACE', now(), now()
    FROM numbers
), searched AS (
    INSERT INTO site_data_search_totals (id, project_id, connection_id, day, search_type, country, device, clicks,
        impressions, position_sum, workspace_id, created_at, updated_at)
    SELECT gen_random_uuid(), id, id, date '2026-02-24', 'web', 'USA', 'desktop', n, 10 * n, 40 * n, '$WORKSPACE',
           now(), now()
    FROM numbers
), followed AS (
    INSERT INTO visibility_companies (id, workspace_id, project_id, kind, name, revision, created_at, updated_at)
    SELECT id, '$WORKSPACE', id, 'brand', 'Project ' || n, 0, now(), now()
    FROM numbers
), asked AS (
    INSERT INTO visibility_prompts (id, workspace_id, project_id, text, text_key, language, language_set_by, country,
        branded, branded_set_by, enabled, source, created_at, updated_at)
    SELECT id, '$WORKSPACE', id, 'Best shoes', 'best shoes', 'en', 'worked_out', 'US', false, 'worked_out', true,
           'person', now(), now()
    FROM numbers
), engines AS (
    INSERT INTO visibility_engines (id, workspace_id, project_id, engine_key, plugin_id, kind, samples_per_day, enabled,
        slow, failures_in_a_row, imported, created_at, updated_at)
    SELECT id, '$WORKSPACE', id, 'example', 'ever.answer.example', 'model_search', 1, true, false, 0, false, now(),
           now()
    FROM numbers
), answered AS (
    INSERT INTO visibility_answers (id, workspace_id, project_id, prompt_id, engine_id, plugin_id, country, language,
        asked_at, received_at, text, format, searches_state, source, source_ref, derived_version, created_at,
        updated_at)
    SELECT id, '$WORKSPACE', id, id, id, 'ever.answer.example', 'US', 'en', timestamptz '2026-02-24 10:00Z',
           timestamptz '2026-02-24 10:01Z', 'An answer.', 'plain', 'not_offered', 'imported', id::text, 1, now(), now()
    FROM numbers
), named AS (
    INSERT INTO visibility_verdicts (id, workspace_id, project_id, answer_id, company_id, state, recommended,
        mention_count, judge_version, created_at, updated_at)
    SELECT gen_random_uuid(), '$WORKSPACE', id, id, id, 'unjudged', false, 1, 'names', now(), now()
    FROM numbers WHERE n % 2 = 0
), ran AS (
    INSERT INTO research_runs (workspace_id, id, project_id, provider_id, capability, input, series, status,
        observations, recommendations, created_at, started_at, completed_at, figures)
    SELECT '$WORKSPACE', id, id, 'example', 'rankings', '{}', repeat('1', 64), 'completed', '[]', '[]',
           timestamptz '2026-02-24 08:00Z', timestamptz '2026-02-24 08:00Z', timestamptz '2026-02-24 08:01Z', 1000
    FROM numbers WHERE n % 5 <> 0
)
INSERT INTO research_rank_points (workspace_id, id, project_id, run_id, run_created_at, position, provider_id, series,
    keyword, rank, standing, measured_at, capture_key)
SELECT '$WORKSPACE', gen_random_uuid(), id, id, timestamptz '2026-02-24 08:00Z', 0, 'example', repeat('1', 64),
       'shoes', 5 * (n % 5), 'ranked', timestamptz '2026-02-24 08:00Z', id::text
FROM numbers WHERE n % 5 <> 0";

/// The four modules as one server has them, each over the same counted connections.
struct Server {
    _database: TestDatabase,
    host: TestHost,
    sent: Sent,
}

impl Server {
    /// With so many projects in the first workspace, and three in the second one.
    async fn with(projects: usize) -> Self {
        let modules: [&dyn Module; 4] = [
            &ProjectsModule,
            &ResearchModule,
            &SiteDataModule,
            &VisibilityModule,
        ];
        let tables = modules.into_iter().filter_map(Module::migrations);
        let database = TestDatabase::migrated(tables).await;
        let owner = database.owner().await.txn().await.expect("a transaction");
        for (place, count) in [projects, 3].into_iter().enumerate() {
            let filled = MEASURED
                .replace("$WORKSPACE", &two_workspaces()[place].id.to_string())
                .replace("$COUNT", &count.to_string())
                .replace("$FIRST", &(place * 0x1_0000).to_string());
            owner
                .conn()
                .execute_unprepared(&filled)
                .await
                .expect("filled");
        }
        owner.commit().await.expect("kept");
        let (db, sent) = database.app_counted().await;
        let registry = TestHost::new(db.clone()).service::<dyn Projects>(&ProjectsModule);
        let with_projects = || TestHost::new(db.clone()).offer::<dyn Projects>(registry.clone());
        let search = with_projects().service::<dyn SiteDataFigures>(&SiteDataModule);
        let answers = with_projects().service::<dyn NamedInAnswers>(&VisibilityModule);
        let ranks = with_projects().service::<dyn ResearchData>(&ResearchModule);
        let host = with_projects()
            .offer::<dyn SiteDataFigures>(search)
            .offer::<dyn NamedInAnswers>(answers)
            .offer::<dyn ResearchData>(ranks);
        Self {
            _database: database,
            host,
            sent,
        }
    }

    /// What the first workspace reads, and the statements it cost.
    async fn read(&self, path: &str) -> (Value, Vec<String>) {
        let asked = Request::get(path).body(Body::empty()).expect("a request");
        let caller = operator_of(&two_workspaces()[0]);
        let _ = self.sent.take();
        let answer = self.host.send(&OverviewModule, Some(&caller), asked).await;
        let statements = self.sent.take();
        assert_eq!(answer.status(), StatusCode::OK, "{path}");
        let body = to_bytes(answer.into_body(), 10_000_000).await;
        let body = serde_json::from_slice(&body.expect("a body"));
        (body.expect("json"), statements)
    }
}

/// The line of project `n`, as [`MEASURED`] says.
fn line(n: usize) -> Value {
    let nothing =
        json!({ "clicks": null, "impressions": null, "averagePosition": null, "mentions": null });
    let tracks = !n.is_multiple_of(5);
    json!({
        "projectId": format!("00000000-0000-7000-8000-{n:012x}"),
        "name": format!("Project {n}"),
        "domain": format!("site-{n}.example.com"),
        "now": {
            "clicks": n,
            "impressions": 10 * n,
            "averagePosition": 4.0,
            "mentions": u8::from(n.is_multiple_of(2)),
        },
        "before": nothing,
        "keywords": tracks.then_some(1),
        "firstPage": tracks.then_some(u8::from(n % 5 <= 2)),
    })
}

#[tokio::test]
async fn all_projects_cost_as_many_statements_as_one() {
    let (page, one) = Server::with(1).await.read("/v1/portfolio?days=7").await;
    assert_eq!(page["projects"], json!([line(1)]));
    assert!(!one.is_empty(), "the statements are counted");
    let mut full = Vec::new();
    for count in [199, 200] {
        let server = Server::with(count).await;
        let (page, statements) = server.read("/v1/portfolio?days=7").await;
        let expected: Vec<Value> = (1..=count).rev().map(line).collect();
        assert_eq!(page["projects"], Value::Array(expected), "the newest first");
        full.push(statements.len());
    }
    let lists = |statements: &[String]| {
        let of_projects = |statement: &&String| statement.contains("projects_projects");
        statements.iter().filter(of_projects).count()
    };
    assert_eq!(lists(&one), 1, "{one:#?}");
    assert_eq!(full[0], one.len(), "199 projects cost what one costs");
    // A full page of the project list is followed by a look for the next one, which is empty here.
    let look = full[1] - full[0];
    assert!(
        (1..=2).contains(&look),
        "200 projects cost {look} statements more"
    );
}

/// A long period costs what a short one does, and the figures of a project are the ones on the page of all projects.
#[tokio::test]
async fn a_project_costs_the_same_over_7_and_90_days() {
    let server = Server::with(4).await;
    let path = |days: u8| {
        format!("/v1/projects/00000000-0000-7000-8000-000000000004/overview?days={days}")
    };
    let (week, short) = server.read(&path(7)).await;
    let (quarter, long) = server.read(&path(90)).await;
    assert_eq!(short.len(), long.len(), "{long:#?}");
    let now = &line(4)["now"];
    let mut day = now.clone();
    day["date"] = json!("2026-02-24");
    let positions = json!({
        "date": "2026-02-24", "top3": 0, "top10": 0, "top20": 1, "top50": 0, "top100": 0, "notFound": 0
    });
    let own = json!({ "name": "Project 4", "host": null, "mentions": 1, "own": true });
    for overview in [&week, &quarter] {
        assert_eq!(&overview["now"], now);
        assert_eq!(overview["days"], json!([day]));
        assert_eq!(overview["beforeDays"], json!([]));
        assert_eq!(overview["positions"], json!([positions]));
        assert_eq!(overview["answers"], json!([own]));
    }
}
