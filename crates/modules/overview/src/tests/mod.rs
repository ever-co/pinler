// SPDX-License-Identifier: Apache-2.0
//! The two operations over the services of the modules that measure, without their databases: a project measured by all
//! three, and each of them as it can be in a workspace.

mod access;
mod parts;
mod portfolio;
mod zones;

use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::{Request, Response, StatusCode};
use ever_pinler_core::principal::Workspace;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_identity_api::testing::FakeIdentity;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_projects_api::testing::FakeProjects;
use ever_pinler_projects_api::{Project, ProjectId, Projects};
use ever_pinler_research_data_api::ResearchData;
use ever_pinler_research_data_api::testing::FakeResearchData;
use ever_pinler_site_data_api::figures::SiteDataFigures;
use ever_pinler_site_data_api::testing::{FakeSiteData, SearchFact};
use ever_pinler_test_utils::{TEST_NOW, two_workspaces};
use ever_pinler_visibility_api::NamedInAnswers;
use ever_pinler_visibility_api::testing::{FakeNamed, Followed};
use serde_json::{Value, json};
use time::macros::date;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

/// The project of the first workspace.
const PROJECT: ProjectId = ProjectId(Uuid::from_u128(0x5173));
/// The project of the second one.
const FOREIGN: ProjectId = ProjectId(Uuid::from_u128(0x5174));

/// How a module that measures is in a workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// On and set up.
    On,
    /// Switched off by the workspace.
    Off,
    /// Not in this server.
    NotInstalled,
    /// On, with nothing connected or measured for the project.
    NotSetUp,
    /// On, with a database that does not answer.
    Failing,
}

fn a_project(workspace: &Workspace, id: ProjectId, name: &str) -> Project {
    Project {
        id,
        workspace_id: workspace.id,
        name: name.to_owned(),
        domain: format!("{}.example.com", name.to_lowercase()),
        market: "US".to_owned(),
        language: "en".to_owned(),
        created_at: TEST_NOW,
    }
}

fn projects() -> FakeProjects {
    let projects = FakeProjects::new(Arc::new(FakeIdentity::new()));
    let [acme, birch] = two_workspaces();
    projects.add(a_project(&acme, PROJECT, "Acme"));
    projects.add(a_project(&birch, FOREIGN, "Birch"));
    projects
}

/// Search rows of two days of the period and of one before it. No source read the other days.
fn search() -> FakeSiteData {
    let search = FakeSiteData::default();
    let fact = |day, clicks, impressions| {
        SearchFact::new(
            day,
            "shoes",
            "https://acme.example.com/",
            clicks,
            impressions,
        )
    };
    let read = [
        date!(2026 - 02 - 20),
        date!(2026 - 02 - 24),
        date!(2026 - 02 - 25),
    ];
    let first = date!(2026 - 02 - 16);
    let all = std::iter::successors(Some(first), |day: &Date| day.next_day()).take(14);
    let unread: Vec<Date> = all.filter(|day| !read.contains(day)).collect();
    for (workspace, project) in two_workspaces().iter().zip([PROJECT, FOREIGN]) {
        search.add(workspace.id, project);
        let facts = vec![fact(read[0], 4, 50), fact(read[1], 10, 100)];
        search.add_search(workspace.id, project, facts);
        search.leave_out(workspace.id, project, &unread);
    }
    search
}

fn a_company(name: &str, host: Option<&str>, own: bool) -> Followed {
    Followed {
        name: name.to_owned(),
        host: host.map(str::to_owned),
        own,
    }
}

/// Answers on two days of the period and on one before it.
fn answers() -> FakeNamed {
    let answers = FakeNamed::default();
    for (workspace, project) in two_workspaces().iter().zip([PROJECT, FOREIGN]) {
        let follow = |company| answers.follow(workspace.id, project, company);
        follow(a_company("Acme", Some("acme.example.com"), true));
        follow(a_company("Birch", None, false));
        let at = |day: Date| day.midnight().assume_utc() + time::Duration::hours(10);
        let said = |day, names: &[&str]| answers.answer(workspace.id, project, at(day), names);
        said(date!(2026 - 02 - 20), &["Acme"]);
        said(date!(2026 - 02 - 24), &["Acme", "Birch"]);
        said(date!(2026 - 02 - 25), &["Birch"]);
    }
    answers
}

/// A reading of a keyword of the project, as the file of the fake writes it.
fn a_reading(keyword: &str, at: OffsetDateTime, rank: Option<u32>) -> Value {
    let at = at.format(&time::format_description::well_known::Rfc3339);
    json!({ "keyword": keyword, "measured_at": at.expect("a time"), "rank": rank })
}

/// The ranks of the first project, and the same of the second one.
fn ranks_of(readings: &[Value]) -> FakeResearchData {
    let [acme, birch] = two_workspaces();
    let file = json!({
        "now": "2026-03-02T09:00:00Z",
        "projects": [
            { "id": PROJECT, "workspace": acme.id, "domain": "acme.example.com" },
            { "id": FOREIGN, "workspace": birch.id, "domain": "birch.example.com" },
        ],
        "runs": [],
        "ranks": { PROJECT.0.to_string(): readings, FOREIGN.0.to_string(): readings },
    });
    FakeResearchData::from_file(&file.to_string()).expect("the ranks")
}

/// Three keywords on one day of the period, and one of them again on a later one.
fn ranks() -> FakeResearchData {
    let first = time::macros::datetime!(2026-02-24 08:00 UTC);
    let later = time::macros::datetime!(2026-02-26 08:00 UTC);
    ranks_of(&[
        a_reading("running shoes", first, Some(2)),
        a_reading("trail shoes", first, Some(12)),
        a_reading("red shoes", first, None),
        a_reading("trail shoes", later, Some(9)),
    ])
}

/// The server with its three sources, each as a workspace can have it.
struct Server {
    _database: TestDatabase,
    host: TestHost,
}

impl Server {
    async fn with(search: State, answers: State, ranks: State) -> Self {
        let database = TestDatabase::migrated([]).await;
        let host = TestHost::new(database.app().await);
        let host = host.offer::<dyn Projects>(Arc::new(projects()));
        let host = with_ranks(with_answers(with_search(host, search), answers), ranks);
        Self {
            _database: database,
            host,
        }
    }

    async fn whole() -> Self {
        Self::with(State::On, State::On, State::On).await
    }
}

fn with_search(host: TestHost, state: State) -> TestHost {
    let service = match state {
        State::NotInstalled => return host,
        State::NotSetUp => FakeSiteData::default(),
        State::On | State::Off | State::Failing => search(),
    };
    if state == State::Failing {
        service.break_spans();
    }
    let host = host.offer::<dyn SiteDataFigures>(Arc::new(service));
    if state == State::Off {
        return host.switched_off::<dyn SiteDataFigures>();
    }
    host
}

fn with_answers(host: TestHost, state: State) -> TestHost {
    let service = match state {
        State::NotInstalled => return host,
        State::NotSetUp => FakeNamed::default(),
        State::On | State::Off | State::Failing => answers(),
    };
    if state == State::Failing {
        service.break_down();
    }
    let host = host.offer::<dyn NamedInAnswers>(Arc::new(service));
    if state == State::Off {
        return host.switched_off::<dyn NamedInAnswers>();
    }
    host
}

fn with_ranks(host: TestHost, state: State) -> TestHost {
    let service = match state {
        State::NotInstalled => return host,
        State::NotSetUp => ranks_of(&[]),
        State::On | State::Off | State::Failing => ranks(),
    };
    if state == State::Failing {
        service.break_ranks();
    }
    let host = host.offer::<dyn ResearchData>(Arc::new(service));
    if state == State::Off {
        return host.switched_off::<dyn ResearchData>();
    }
    host
}

fn get(path: &str) -> Request<Body> {
    Request::get(path).body(Body::empty()).expect("a request")
}

async fn answer_of(answer: Response<Body>) -> (StatusCode, Value) {
    let status = answer.status();
    let body = to_bytes(answer.into_body(), 1_000_000).await;
    let body = serde_json::from_slice(&body.expect("a body"));
    (status, body.expect("json"))
}

fn overview_path(project: ProjectId) -> String {
    format!("/v1/projects/{}/overview?days=7", project.0)
}
