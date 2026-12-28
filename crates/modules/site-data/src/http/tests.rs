// SPDX-License-Identifier: Apache-2.0
//! What somebody who connects a source gets, against the tables, the made-up source and a project service without a
//! database.

use std::collections::BTreeSet;
use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode, header};
use ever_pinler_auth::Grants;
use ever_pinler_connections_api::Connections;
use ever_pinler_connections_api::testing::FakeConnections;
use ever_pinler_core::id::{KeyId, PersonId};
use ever_pinler_core::name::PluginId;
use ever_pinler_core::principal::{Caller, Person, Principal, Role, Workspace};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::testing::{NamedWorkspaces, TestDatabase};
use ever_pinler_identity_api::testing::FakeIdentity;
use ever_pinler_jobs::JobHandler as _;
use ever_pinler_module_api::Module as _;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_projects_api::testing::FakeProjects;
use ever_pinler_projects_api::{Project, ProjectId, Projects};
use ever_pinler_site_source_api::fake::FakeSource;
use ever_pinler_site_source_api::{Day, SiteSource};
use ever_pinler_test_utils::{TEST_NOW, operator_of, two_workspaces};
use ever_pinler_workspaces_api::KeyScope;
use sea_orm::entity::prelude::*;
use serde_json::{Value, json};

use crate::SiteDataModule;
use crate::import::ImportDays;
use crate::tables::days::search_day;
use crate::tables::kinds::{Data, ImportState};
use crate::tables::tests::database;
use crate::tables::work::import;

/// The plugin id the test host answers for every source.
pub(super) const SOURCE: &str = "offered-by-the-test";
pub(super) const COVERING: &str = "sc-domain:example.com";
const ELSEWHERE: &str = "https://shop.example.org/en/";

/// A second project of the first workspace, on the shop's host.
pub(super) const SHOP_PROJECT: Uuid = Uuid::from_u128(0x5174);

pub(super) struct Server {
    pub(super) database: TestDatabase,
    /// Fails the test when a statement of the module names no workspace.
    _statements: NamedWorkspaces,
    pub(super) host: TestHost,
    pub(super) project: Uuid,
    pub(super) owner: Principal,
}

/// A project on `example.com` of the first workspace, the made-up source, and the accounts of `connections` if given.
async fn server_with(fake: FakeSource, connections: Option<FakeConnections>) -> Server {
    server_offering(fake, connections, |host| host).await
}

/// The same, with more services offered on the host.
pub(super) async fn server_offering(
    fake: FakeSource,
    connections: Option<FakeConnections>,
    more: impl FnOnce(TestHost) -> TestHost,
) -> Server {
    let database = database().await;
    let [acme, _] = two_workspaces();
    fake.set_today(Day(TEST_NOW.date()));
    let project = Uuid::from_u128(0x5173);
    let projects = FakeProjects::new(Arc::new(FakeIdentity::new()));
    projects.add(Project {
        id: ProjectId::from(project),
        workspace_id: acme.id,
        name: "Example".to_owned(),
        domain: "example.com".to_owned(),
        market: "US".to_owned(),
        language: "en".to_owned(),
        created_at: TEST_NOW,
    });
    projects.add(Project {
        id: ProjectId::from(SHOP_PROJECT),
        workspace_id: acme.id,
        name: "Shop".to_owned(),
        domain: "shop.example.org".to_owned(),
        market: "US".to_owned(),
        language: "en".to_owned(),
        created_at: TEST_NOW,
    });
    let source: Arc<dyn SiteSource> = Arc::new(fake);
    let (app, statements) = database.app_naming_workspaces().await;
    let mut host = TestHost::new(app)
        .offer::<dyn Projects>(Arc::new(projects))
        .offer::<dyn SiteSource>(source);
    if let Some(connections) = connections {
        host = host.offer::<dyn Connections>(Arc::new(connections));
    }
    let host = more(host);
    Server {
        database,
        _statements: statements,
        host,
        project,
        owner: operator_of(&acme),
    }
}

pub(super) async fn sample_server() -> Server {
    server_with(FakeSource::sample().expect("the sample"), None).await
}

/// The made-up source as Search Console: its search rows come from Google.
fn search_console() -> FakeSource {
    let sample = include_str!("../../../../contracts/site-source/fixtures/site.json");
    let mut fixture: Value = serde_json::from_str(sample).expect("json");
    fixture["description"]["engine"] = json!("google");
    FakeSource::from_file(&fixture.to_string()).expect("the fixture")
}

pub(super) fn request(method: Method, path: &str, body: Option<&Value>) -> Request<Body> {
    let request = Request::builder().method(method).uri(path);
    let request = match body {
        Some(body) => request
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string())),
        None => request.body(Body::empty()),
    };
    request.expect("a request")
}

pub(super) async fn answer_of(answer: axum::http::Response<Body>) -> (StatusCode, Value) {
    let status = answer.status();
    let body = to_bytes(answer.into_body(), 1_000_000)
        .await
        .expect("a body");
    let value = if body.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&body).expect("json")
    };
    (status, value)
}

/// An integration key of the workspace with this one scope.
fn key_of(workspace: &Workspace, scope: KeyScope) -> Principal {
    Principal {
        caller: Caller::IntegrationKey {
            id: KeyId(Uuid::from_u128(7)),
            scopes: BTreeSet::from([scope.name()]),
        },
        ..operator_of(workspace)
    }
}

impl Server {
    pub(super) fn path(&self, path: &str) -> String {
        format!("/v1/projects/{}/site-data{path}", self.project)
    }

    pub(super) async fn send(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let request = request(method, &self.path(path), body.as_ref());
        let answer = self.host.send(&SiteDataModule, Some(&self.owner), request);
        answer_of(answer.await).await
    }

    pub(super) async fn connect(&self, plugin: &str, property: &str) -> (StatusCode, Value) {
        let path = format!("/connections/{plugin}");
        let body = json!({ "property": property });
        self.send(Method::PUT, &path, Some(body)).await
    }

    async fn imports(&self) -> Vec<import::Model> {
        let scope = TenantScope::for_workspace(two_workspaces()[0].id);
        let app = self.database.app().await;
        let txn = app.tenant_txn(&scope).await.expect("a transaction");
        let found = import::Entity::find().all(txn.conn()).await;
        let mut imports = found.expect("imports");
        imports.sort_by_key(|work| (work.created_at, work.data));
        imports
    }

    /// Runs the queued import job of an import once, as the worker would.
    async fn run_import(&self, id: Uuid) {
        let jobs = self.host.jobs().into_iter();
        let mut about = jobs.filter(|job| job.kind.as_str() == "import" && job.record == Some(id));
        let job = about.next_back().expect("the job of the import");
        let cx = self.host.context(&SiteDataModule);
        ImportDays.run(&cx, &job).await.expect("read");
    }
}

#[tokio::test]
async fn the_sources_say_what_they_give_and_where_to_connect_an_account() {
    let server = sample_server().await;
    let (status, listed) = server.send(Method::GET, "/sources", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        listed,
        json!({ "sources": [{
            "pluginId": SOURCE,
            "title": SOURCE,
            "summary": "",
            "on": true,
            "gives": ["search", "visits", "index"],
            "engine": "example",
            "account": { "state": "unchecked", "label": null, "refusal": null },
            "moreAccounts": [],
            "connectLink": null,
            "connection": null
        }]})
    );

    let without = FakeConnections::new();
    let server = server_with(FakeSource::sample().expect("the sample"), Some(without)).await;
    let (_, listed) = server.send(Method::GET, "/sources", None).await;
    let source = &listed["sources"][0];
    assert_eq!(
        source["account"],
        json!({ "state": "none", "label": null, "refusal": null })
    );
    let link =
        json!({ "address": format!("/settings/plugins/{SOURCE}/account"), "kind": "account_form" });
    assert_eq!(source["connectLink"], link);

    let with = FakeConnections::new();
    let plugin = PluginId::parse(SOURCE).expect("an id");
    with.add(two_workspaces()[0].id, plugin, "owner@example.com");
    let server = server_with(FakeSource::sample().expect("the sample"), Some(with)).await;
    let (_, listed) = server.send(Method::GET, "/sources", None).await;
    let source = &listed["sources"][0];
    let account = json!({ "state": "works", "label": "owner@example.com", "refusal": null });
    assert_eq!(source["account"], account);
    assert_eq!(source["connectLink"], Value::Null);
}

#[tokio::test]
async fn the_properties_say_which_cover_the_project() {
    let server = sample_server().await;
    let path = format!("/sources/{SOURCE}/properties");
    let (status, listed) = server.send(Method::GET, &path, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        listed,
        json!({ "properties": [
            { "id": COVERING, "label": "example.com",
              "scope": { "kind": "domain", "value": "example.com" }, "coversProject": true },
            { "id": ELSEWHERE, "label": ELSEWHERE,
              "scope": { "kind": "prefix", "value": ELSEWHERE }, "coversProject": false }
        ]})
    );
}

/// The list names every site of the account, also those of other customers. The property in use stands in the status,
/// which everybody reads.
#[tokio::test]
async fn only_people_who_edit_see_every_property_of_an_account() {
    let server = sample_server().await;
    let [acme, _] = two_workspaces();
    let person = |role: Role| Principal {
        caller: Caller::Account(Person {
            id: PersonId(Uuid::from_u128(9)),
            own_workspace: acme.id,
            role,
        }),
        ..operator_of(&acme)
    };
    let asked = async |who: &Principal, path: String| {
        let grants = Grants::new(KeyScope::declared(), SiteDataModule.permissions());
        let sent = request(Method::GET, &server.path(&path), None);
        let host = &server.host;
        let answer = host.send_guarded(&SiteDataModule, grants, Some(who), sent);
        answer_of(answer.await).await
    };
    let list = || format!("/sources/{SOURCE}/properties");
    for who in [person(Role::Owner), person(Role::Editor)] {
        assert_eq!(asked(&who, list()).await.0, StatusCode::OK);
    }
    let viewer = person(Role::Viewer);
    let (status, refused) = asked(&viewer, list()).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let sentence = "Your role in this workspace does not allow this.";
    assert_eq!(refused["message"], sentence);
    for scope in [KeyScope::Read, KeyScope::Research] {
        let (status, _) = asked(&key_of(&acme, scope), list()).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }
    server.connect(SOURCE, COVERING).await;
    let (status, found) = asked(&viewer, "/status".to_owned()).await;
    assert_eq!(status, StatusCode::OK);
    let property = &found["connections"][0]["connection"]["property"];
    assert_eq!(property, COVERING);
}

#[tokio::test]
async fn connecting_starts_the_first_import_newest_first_and_a_daily_one() {
    let server = sample_server().await;
    let (status, made) = server.connect(SOURCE, COVERING).await;
    assert_eq!(status, StatusCode::OK, "{made}");
    assert_eq!(made["state"], "first_import");
    assert_eq!(made["siteHost"], "example.com");
    assert_eq!(
        made["scope"],
        json!({ "kind": "domain", "value": "example.com" })
    );
    assert_eq!(made["gives"], json!(["search", "visits", "index"]));
    let planned: Vec<(String, String, String, i32)> = server
        .imports()
        .await
        .iter()
        .map(|work| {
            let from = Day(work.from_day).to_string();
            let to = Day(work.to_day).to_string();
            (format!("{:?}", work.data), from, to, work.days_total)
        })
        .collect();
    let first = |data: &str| {
        (
            data.to_owned(),
            "2024-11-07".to_owned(),
            "2026-03-01".to_owned(),
            480,
        )
    };
    assert_eq!(
        planned,
        [first("Search"), first("Visits")],
        "16 months or what the source keeps"
    );
    let kinds: Vec<String> = server
        .host
        .jobs()
        .iter()
        .map(|job| job.kind.to_string())
        .collect();
    assert_eq!(kinds, ["import", "import", "daily"]);
    let daily = server.host.jobs().pop().expect("the daily job");
    assert_eq!(
        daily.record,
        made["id"].as_str().and_then(|id| id.parse().ok())
    );

    let (status, again) = server.connect(SOURCE, COVERING).await;
    assert_eq!(
        (status, &again),
        (StatusCode::OK, &made),
        "the same property changes nothing"
    );
    assert_eq!(server.host.jobs().len(), 3);
}

#[tokio::test]
async fn a_property_must_be_readable_and_cover_the_project_in_the_old_words() {
    let server = server_with(search_console(), None).await;
    let (status, refused) = server.connect(SOURCE, ELSEWHERE).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let sentence = "The Search Console property must cover the configured project domain.";
    assert_eq!(refused["message"], sentence);

    let server = sample_server().await;
    let (_, refused) = server.connect(SOURCE, ELSEWHERE).await;
    assert_eq!(
        refused["message"],
        "The property must cover the domain of this project."
    );
    let (status, refused) = server.connect(SOURCE, "sc-domain:other.example.net").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let sentence = "The connected account cannot read sc-domain:other.example.net.";
    assert_eq!(refused["message"], sentence);
    assert_eq!(server.imports().await.len(), 0);
}

#[tokio::test]
async fn a_project_reads_its_visits_from_one_source() {
    let server = sample_server().await;
    server.connect(SOURCE, COVERING).await;
    let (status, refused) = server.connect("ever.site-source.other", COVERING).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let sentence =
        format!("This project already reads its visits from {SOURCE}. Disconnect it first.");
    assert_eq!(refused["message"], sentence);
}

#[tokio::test]
async fn disconnecting_keeps_the_days_and_connecting_again_goes_on() {
    let server = sample_server().await;
    let (_, made) = server.connect(SOURCE, COVERING).await;
    let search = server.imports().await[0].id;
    server.run_import(search).await;
    let path = format!("/connections/{SOURCE}");
    let (status, off) = server.send(Method::DELETE, &path, None).await;
    assert_eq!((status, &off["state"]), (StatusCode::OK, &json!("off")));
    let stopped = server.imports().await;
    let reasons: Vec<Option<&str>> = stopped.iter().map(|work| work.reason.as_deref()).collect();
    assert_eq!(reasons, [Some("The source was disconnected."); 2]);
    let jobs = server.host.jobs();
    let daily = jobs.iter().filter(|job| job.kind.as_str() == "daily");
    assert_eq!(daily.count(), 0, "the daily job was taken back");

    let (status, again) = server.connect(SOURCE, COVERING).await;
    assert_eq!((status, &again["id"]), (StatusCode::OK, &made["id"]));
    assert_eq!(again["state"], "first_import");
    let restarted = server.imports().await;
    let newest = restarted
        .iter()
        .find(|work| work.data == Data::Search && work.state == ImportState::Waiting);
    let newest = newest.expect("a new first import");
    server.run_import(newest.id).await;
    let scope = TenantScope::for_workspace(two_workspaces()[0].id);
    let app = server.database.app().await;
    let txn = app.tenant_txn(&scope).await.expect("a transaction");
    let work = import::Entity::find_by_id(newest.id).one(txn.conn()).await;
    let work = work.expect("read").expect("the import");
    assert_eq!(
        (work.days_done, work.next_day),
        (10, Some(Day(TEST_NOW.date()).minus(11).0)),
        "seven days read, and the three settled days read before passed over"
    );
    let rows = search_day::Entity::find()
        .count(txn.conn())
        .await
        .expect("rows");
    assert!(rows > 0, "the days stayed");
}

#[tokio::test]
async fn another_property_waits_until_the_days_of_the_first_are_erased() {
    let server = sample_server().await;
    server.connect(SOURCE, COVERING).await;
    let search = server.imports().await[0].id;
    server.run_import(search).await;
    let path = format!("/connections/{SOURCE}");
    server.send(Method::DELETE, &path, None).await;

    let scope = TenantScope::for_workspace(two_workspaces()[0].id);
    let app = server.database.app().await;
    let txn = app.tenant_txn(&scope).await.expect("a transaction");
    let kept = crate::store::connections::connection_to(&txn, server.project, SOURCE).await;
    let kept = kept.expect("read").expect("the connection");
    let mut moved: crate::tables::setup::connection::ActiveModel = kept.into();
    moved.property = sea_orm::ActiveValue::Set("sc-domain:old.example.com".to_owned());
    moved.property_label = sea_orm::ActiveValue::Set("old.example.com".to_owned());
    moved.update(txn.conn()).await.expect("moved");
    txn.commit().await.expect("kept");

    let (status, refused) = server.connect(SOURCE, COVERING).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let sentence =
        "This source keeps the days of old.example.com. Disconnect it and erase its days first.";
    assert_eq!(refused["message"], sentence);

    let erase = format!("{path}?erase=true");
    let (status, erased) = server.send(Method::DELETE, &erase, None).await;
    assert_eq!((status, erased), (StatusCode::NO_CONTENT, Value::Null));
    let txn = app.tenant_txn(&scope).await.expect("a transaction");
    let rows = search_day::Entity::find()
        .count(txn.conn())
        .await
        .expect("rows");
    assert_eq!(rows, 0, "every day went with the connection");
    let (status, _) = server.connect(SOURCE, COVERING).await;
    assert_eq!(status, StatusCode::OK);
    let (status, missing) = server
        .send(Method::DELETE, "/connections/ever.unknown", None)
        .await;
    assert_eq!(
        (status, &missing["message"]),
        (StatusCode::NOT_FOUND, &json!("Connection was not found."))
    );
}

#[tokio::test]
async fn the_status_counts_the_days_read_and_shows_the_newest_import() {
    let server = sample_server().await;
    let (status, empty) = server.send(Method::GET, "/status", None).await;
    assert_eq!(
        (status, empty),
        (StatusCode::OK, json!({ "connections": [] }))
    );
    server.connect(SOURCE, COVERING).await;
    let search = server.imports().await[0].id;
    server.run_import(search).await;
    let (_, status) = server.send(Method::GET, "/status", None).await;
    let days = &status["connections"][0]["days"];
    let search_days = &days[0];
    assert_eq!(search_days["data"], "search");
    assert_eq!(
        (&search_days["read"], &search_days["failed"]),
        (&json!(7), &json!(0))
    );
    assert_eq!(
        (&search_days["oldest"], &search_days["newest"]),
        (&json!("2026-02-23"), &json!("2026-03-01"))
    );
    let progress = &search_days["import"];
    assert_eq!(
        (
            &progress["kind"],
            &progress["state"],
            &progress["daysDone"],
            &progress["daysTotal"]
        ),
        (&json!("first"), &json!("running"), &json!(7), &json!(480))
    );
    assert_eq!(days[1]["read"], 0, "the visits are not read yet");
}

#[tokio::test]
async fn days_read_again_stay_inside_what_the_source_keeps() {
    let server = sample_server().await;
    let ask = |from: &str, to: &str| json!({ "pluginId": SOURCE, "from": from, "to": to, "data": "search" });
    let (status, missing) = server
        .send(
            Method::POST,
            "/imports",
            Some(ask("2026-02-01", "2026-02-10")),
        )
        .await;
    assert_eq!(
        (status, &missing["message"]),
        (StatusCode::NOT_FOUND, &json!("Connection was not found."))
    );
    server.connect(SOURCE, COVERING).await;
    let refusals = [
        (
            ask("2026-02-10", "2026-02-01"),
            "The first day must not come after the last.",
        ),
        (
            ask("2026-02-10", "2026-03-02"),
            "A source gives days up to yesterday.",
        ),
        (
            ask("2024-01-01", "2024-02-01"),
            "This source gives days from 2024-11-07 on.",
        ),
        (
            ask("2026-02-31", "2026-03-01"),
            "Give the day as YYYY-MM-DD.",
        ),
    ];
    for (asked, sentence) in refusals {
        let (status, refused) = server.send(Method::POST, "/imports", Some(asked)).await;
        assert_eq!(
            (status, &refused["message"]),
            (StatusCode::UNPROCESSABLE_ENTITY, &json!(sentence))
        );
    }
    let (status, running) = server
        .send(
            Method::POST,
            "/imports",
            Some(ask("2026-02-01", "2026-02-10")),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "the first import still runs");
    let sentence = "An import of these days is still running. Start again when it has finished.";
    assert_eq!(running["message"], sentence);

    let scope = TenantScope::for_workspace(two_workspaces()[0].id);
    let app = server.database.app().await;
    let txn = app.tenant_txn(&scope).await.expect("a transaction");
    import::Entity::delete_many()
        .exec(txn.conn())
        .await
        .expect("no imports");
    txn.commit().await.expect("kept");
    let (status, started) = server
        .send(
            Method::POST,
            "/imports",
            Some(ask("2026-02-01", "2026-02-10")),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{started}");
    let started = &started["imports"];
    assert_eq!(started.as_array().map(Vec::len), Some(1));
    assert_eq!(
        (
            &started[0]["kind"],
            &started[0]["data"],
            &started[0]["daysTotal"]
        ),
        (&json!("repair"), &json!("search"), &json!(10))
    );
}

#[tokio::test]
async fn a_source_without_an_account_answers_with_the_way_to_connect_one() {
    let server = sample_server().await;
    let opened = super::Opened {
        scope: TenantScope::for_workspace(two_workspaces()[0].id),
        call: ever_pinler_test_utils::call_in(&two_workspaces()[0]),
        project: Project {
            id: ProjectId::from(server.project),
            workspace_id: two_workspaces()[0].id,
            name: "Example".to_owned(),
            domain: "example.com".to_owned(),
            market: "US".to_owned(),
            language: "en".to_owned(),
            created_at: TEST_NOW,
        },
    };
    let cx = server.host.context(&SiteDataModule);
    let why = crate::reach::Unreachable::NotConnected;
    let refused = super::unreachable(&cx, &opened, SOURCE, why).await;
    let response = axum::response::IntoResponse::into_response(refused);
    let (status, body) = answer_of(response).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "no_account");
    let link =
        json!({ "address": format!("/settings/modules#plugin-{SOURCE}"), "kind": "account_form" });
    assert_eq!(body["connectLink"], link);
}

#[tokio::test]
async fn a_key_that_reads_and_the_demo_change_nothing_and_a_page_reaches_everything() {
    let server = sample_server().await;
    let [acme, _] = two_workspaces();
    let grants = || Grants::new(KeyScope::declared(), SiteDataModule.permissions());
    let guarded = async |caller: &Principal, request: Request<Body>| {
        let answer = server
            .host
            .send_guarded(&SiteDataModule, grants(), Some(caller), request);
        answer_of(answer.await).await
    };
    let reader = key_of(&acme, KeyScope::Read);
    let read = request(Method::GET, &server.path("/sources"), None);
    assert_eq!(guarded(&reader, read).await.0, StatusCode::OK);
    let body = json!({ "property": COVERING });
    let path = server.path(&format!("/connections/{SOURCE}"));
    let connect = || request(Method::PUT, &path, Some(&body));
    let (status, refused) = guarded(&reader, connect()).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let sentence = "This integration key does not have access to this operation.";
    assert_eq!(refused["message"], sentence);
    let (_, document, _) = crate::http::router().into_parts();
    let document = serde_json::to_value(document).expect("the document");
    let operation =
        &document["paths"]["/v1/projects/{projectId}/site-data/connections/{pluginId}"]["put"];
    let policy = &operation[ever_pinler_http::POLICY_EXTENSION];
    let sentence = "The demo cannot store provider keys or connect accounts. Open your own workspace to connect a provider.";
    assert_eq!(policy["access"]["demo_unavailable"], sentence, "{policy}");

    let page = Principal {
        caller: Caller::LocalOwner,
        ..operator_of(&acme)
    };
    let asked = [
        (Method::GET, "/sources".to_owned()),
        (Method::GET, format!("/sources/{SOURCE}/properties")),
        (Method::GET, "/status".to_owned()),
        (Method::GET, "/search".to_owned()),
        (Method::GET, "/search/movers".to_owned()),
        (Method::GET, "/search/opportunities".to_owned()),
        (Method::GET, "/brand-terms".to_owned()),
    ];
    for (method, path) in asked {
        let sent = request(method, &server.path(&path), None);
        let answer = server
            .host
            .send_from_page(&SiteDataModule, grants(), Some(&page), sent);
        let (status, _) = answer_of(answer.await).await;
        assert_eq!(status, StatusCode::OK, "{path}");
    }
    let sent = request(Method::PUT, &path, Some(&body));
    let answer = server
        .host
        .send_from_page(&SiteDataModule, grants(), Some(&page), sent);
    assert_eq!(answer_of(answer.await).await.0, StatusCode::OK);
}
