// SPDX-License-Identifier: Apache-2.0
//! What somebody who calls the operations gets, against the table of checks and the parts of every workspace in memory.

mod parts;

use std::collections::BTreeSet;
use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use ever_pinler_auth::Grants;
use ever_pinler_connections_api::testing::conformance::{self, Bench};
use ever_pinler_connections_api::{AccountId, Connections};
use ever_pinler_core::id::{KeyId, PersonId, WorkspaceId};
use ever_pinler_core::name::PluginId;
use ever_pinler_core::principal::{Caller, Person, Principal, Role, Workspace};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_core::secret::Secret;
use ever_pinler_db::TenantTxn;
use ever_pinler_db::testing::{Probe, TestDatabase};
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_module_api::{Module as _, Unavailable};
use ever_pinler_plugin_api::plugin::Verified;
use ever_pinler_test_utils::{TEST_NOW, operator_of, two_workspaces};
use ever_pinler_workspaces_api::KeyScope;
use serde_json::{Value, json};
use time::Duration;

use crate::ConnectionsModule;
use crate::accounts::first_account;
use crate::checks::{self, Finding};
use crate::models::tests::a_row_in_each_table;
use parts::{CODE, Fields, ManyParts, OpenVault, RESEARCH, RULES, SEARCH, VISITS};

struct Server {
    _database: TestDatabase,
    host: TestHost,
    parts: Arc<ManyParts>,
}

async fn server() -> Server {
    let database = TestDatabase::migrated(ConnectionsModule.migrations()).await;
    let parts = Arc::new(ManyParts::default());
    let host = TestHost::new(database.app().await)
        .parts(parts.clone())
        .vault(Arc::new(OpenVault));
    Server {
        _database: database,
        host,
        parts,
    }
}

fn request(method: Method, path: &str, body: Option<&Value>) -> Request<Body> {
    let request = Request::builder().method(method).uri(path);
    let request = match body {
        Some(body) => request
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string())),
        None => request.body(Body::empty()),
    };
    request.expect("a request")
}

async fn answer_of(answer: axum::http::Response<Body>) -> (StatusCode, HeaderMap, Value) {
    let status = answer.status();
    let headers = answer.headers().clone();
    let body = to_bytes(answer.into_body(), 1_000_000)
        .await
        .expect("a body");
    let value = if body.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&body).expect("json")
    };
    (status, headers, value)
}

impl Server {
    async fn send(
        &self,
        caller: &Principal,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let sent = request(method, path, body.as_ref());
        let (status, _, value) =
            answer_of(self.host.send(&ConnectionsModule, Some(caller), sent).await).await;
        (status, value)
    }

    async fn guarded(
        &self,
        caller: &Principal,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let grants = Grants::new(KeyScope::declared(), Vec::new());
        let sent = request(method, path, body.as_ref());
        let answer = self
            .host
            .send_guarded(&ConnectionsModule, grants, Some(caller), sent);
        let (status, _, value) = answer_of(answer.await).await;
        (status, value)
    }
}

fn key_of(workspace: &Workspace, scope: KeyScope) -> Principal {
    Principal {
        caller: Caller::IntegrationKey {
            id: KeyId(uuid::Uuid::from_u128(7)),
            scopes: BTreeSet::from([scope.name()]),
        },
        ..operator_of(workspace)
    }
}

fn person_of(workspace: &Workspace, role: Role) -> Principal {
    let person = Person {
        id: PersonId(uuid::Uuid::from_u128(5)),
        own_workspace: workspace.id,
        role,
    };
    Principal {
        workspace: workspace.clone(),
        caller: Caller::Account(person),
    }
}

fn settings_of(id: &str) -> String {
    format!("/v1/providers/{id}/settings")
}

fn ids_of(list: &Value) -> Vec<&str> {
    let list = list.as_array().expect("a list");
    list.iter().filter_map(|one| one["id"].as_str()).collect()
}

#[tokio::test]
async fn the_list_shows_every_supplier_of_research_and_every_plugin_a_workspace_keeps_keys_for() {
    let server = server().await;
    let [acme, _] = two_workspaces();
    let sent = request(Method::GET, "/v1/providers", None);
    let owner = operator_of(&acme);
    let answer = server.host.send(&ConnectionsModule, Some(&owner), sent);
    let (status, headers, list) = answer_of(answer.await).await;
    assert_eq!(status, StatusCode::OK, "{list}");
    assert_eq!(headers[header::CACHE_CONTROL], "private, no-store");
    assert!(headers.get("x-pinler-integration-scope").is_none());
    let (search, visits) = (SEARCH, VISITS);
    let order = [
        "made-up-research",
        search.as_str(),
        visits.as_str(),
        "github",
    ];
    assert_eq!(ids_of(&list), order, "by what it is for, then by name");
    let research = json!({
        "id": "made-up-research",
        "name": "Made-up research",
        "configured": true,
        "capabilities": ["keyword-ideas"],
        "enabled": true,
        "credentialFields": [],
        "operations": { "keyword-ideas": {
            "description": "Keyword ideas for a seed term.",
            "fields": [
                { "name": "seed", "label": "Seed keyword", "type": "text", "required": true },
                { "name": "rule", "label": "Optional page rule", "type": "select", "options": ["chosen"] },
            ],
            "metered": true,
            "metering": "per-call",
        }},
        "kind": "research",
        "summary": "Keyword ideas from a file.",
    });
    assert_eq!(list[0], research);
    let visits = json!({
        "id": VISITS.as_str(),
        "name": "Made-up visits",
        "configured": false,
        "capabilities": [],
        "enabled": true,
        "credentialFields": [
            { "name": "siteUrl", "label": "Site address", "secret": false, "required": true },
            { "name": "apiKey", "label": "API key", "secret": true, "required": true },
        ],
        "operations": {},
        "kind": "site-data",
        "summary": "Visits of a made-up site.",
    });
    assert_eq!(list[2], visits);
    assert_eq!(list[3]["kind"], "code");

    for (scope, grant) in [(KeyScope::Read, "read"), (KeyScope::Research, "research")] {
        let sent = request(Method::GET, "/v1/providers", None);
        let key = key_of(&acme, scope);
        let answer = server.host.send(&ConnectionsModule, Some(&key), sent);
        let (status, headers, _) = answer_of(answer.await).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(headers["x-pinler-integration-scope"], grant);
    }
}

#[tokio::test]
async fn a_form_offers_the_page_rules_to_choose_that_are_on_for_the_workspace() {
    let server = server().await;
    let [acme, birch] = two_workspaces();
    server.parts.switch_off(acme.id, &RULES);
    for (workspace, choices) in [(acme, json!([])), (birch, json!(["chosen"]))] {
        let sent = request(Method::GET, "/v1/providers", None);
        let owner = operator_of(&workspace);
        let answer = server.host.send(&ConnectionsModule, Some(&owner), sent);
        let (status, _, list) = answer_of(answer.await).await;
        assert_eq!(status, StatusCode::OK, "{list}");
        let rule = &list[0]["operations"]["keyword-ideas"]["fields"][1];
        assert_eq!(rule["options"], choices);
    }
}

#[tokio::test]
async fn a_provider_without_keys_reads_as_not_set_up() {
    let server = server().await;
    let [acme, _] = two_workspaces();
    let owner = operator_of(&acme);
    let path = settings_of(VISITS.as_str());

    let (status, empty) = server.send(&owner, Method::GET, &path, None).await;
    assert_eq!(status, StatusCode::OK, "{empty}");
    let expected = json!({
        "providerId": VISITS.as_str(),
        "enabled": true,
        "configured": false,
        "configuredAt": null,
        "credentialFields": [
            { "name": "siteUrl", "label": "Site address", "secret": false, "required": true },
            { "name": "apiKey", "label": "API key", "secret": true, "required": true },
        ],
        "storedKeys": [],
        "values": {},
        "storageAvailable": true,
        "oauthAvailable": false,
        "takesAccount": true,
        "usesOperatorsAccount": false,
        "check": { "state": "none" },
    });
    assert_eq!(empty, expected);
}

#[tokio::test]
async fn a_change_without_anything_to_change_or_with_a_wrong_value_is_refused_as_before() {
    let server = server().await;
    let [acme, _] = two_workspaces();
    let owner = operator_of(&acme);
    let path = settings_of(VISITS.as_str());
    let nothing = [json!({}), json!({ "credentials": {} })];
    for body in nothing {
        let (status, refused) = server.send(&owner, Method::PATCH, &path, Some(body)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(
            refused["message"],
            "Provide an activation or credential change."
        );
    }
    let wrong = [
        json!({ "other": "x" }),
        json!({ "apiKey": "" }),
        json!({ "apiKey": "  " }),
        json!({ "apiKey": "a\nb" }),
        json!({ "apiKey": "a".repeat(16_385) }),
    ];
    for credentials in wrong {
        let body = json!({ "credentials": credentials });
        let (status, refused) = server.send(&owner, Method::PATCH, &path, Some(body)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{credentials}");
        let sentence = "The credential changes contain an unsupported field or invalid value.";
        assert_eq!(refused["message"], sentence);
    }
    let unknown = settings_of("ever.nothing");
    let body = Some(json!({ "enabled": false }));
    let (status, refused) = server.send(&owner, Method::PATCH, &unknown, body).await;
    assert_eq!(
        (status, refused["message"].as_str()),
        (StatusCode::NOT_FOUND, Some("Provider was not found."))
    );
    assert_eq!(server.parts.saved(acme.id, &VISITS), Fields::new());
}

#[tokio::test]
async fn an_owner_saves_keys_that_are_never_read_back_and_changes_only_what_is_named() {
    let server = server().await;
    let [acme, birch] = two_workspaces();
    let owner = operator_of(&acme);
    let path = settings_of(VISITS.as_str());
    let key = "made-up-key-0001";
    let body = json!({ "credentials": { "siteUrl": "https://stats.example.com", "apiKey": key } });
    let (status, saved) = server.send(&owner, Method::PATCH, &path, Some(body)).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert!(
        !saved.to_string().contains(key),
        "a secret is never read back"
    );
    assert_eq!(saved["configured"], true);
    assert_eq!(saved["configuredAt"], "2026-03-02T09:00:00.000Z");
    assert_eq!(saved["storedKeys"], json!(["apiKey", "siteUrl"]));
    assert_eq!(
        saved["values"],
        json!({ "siteUrl": "https://stats.example.com" })
    );
    assert_eq!(saved["check"], json!({ "state": "unchecked" }));
    assert_eq!(
        server
            .parts
            .saved(acme.id, &VISITS)
            .get("apiKey")
            .map(String::as_str),
        Some(key)
    );
    let (_, read) = server.send(&owner, Method::GET, &path, None).await;
    assert_eq!(read, saved);
    let (_, theirs) = server
        .send(&operator_of(&birch), Method::GET, &path, None)
        .await;
    assert_eq!(
        theirs["storedKeys"],
        json!([]),
        "another workspace keeps its own keys"
    );

    let body = json!({ "enabled": false, "credentials": { "siteUrl": null } });
    let (status, changed) = server.send(&owner, Method::PATCH, &path, Some(body)).await;
    assert_eq!(status, StatusCode::OK, "{changed}");
    assert_eq!(
        (changed["enabled"].clone(), changed["configured"].clone()),
        (json!(false), json!(false))
    );
    assert_eq!(
        changed["storedKeys"],
        json!(["apiKey"]),
        "the key that was not named stays"
    );
    assert_eq!(server.parts.switched(acme.id, &VISITS), Some(false));
    let audit = server.host.audit();
    let fields: Vec<Value> = audit
        .iter()
        .filter_map(|entry| entry.details.get("fields").cloned())
        .collect();
    assert_eq!(
        fields,
        [json!(["apiKey", "siteUrl"]), json!(["siteUrl"])],
        "names only, never values"
    );
    assert!(!format!("{audit:?}").contains(key));
}

#[tokio::test]
async fn a_provider_with_its_keys_says_what_else_it_needs() {
    let server = server().await;
    let [acme, birch] = two_workspaces();
    let sentence = "Name a model that searches.";
    server.parts.lacks(acme.id, &VISITS, sentence);
    let path = settings_of(VISITS.as_str());
    let fields = json!({ "siteUrl": "https://stats.example.com", "apiKey": "made-up-key-0001" });
    for (workspace, lacks) in [(&acme, json!(sentence)), (&birch, Value::Null)] {
        let owner = operator_of(workspace);
        let body = json!({ "credentials": fields });
        let (_, saved) = server.send(&owner, Method::PATCH, &path, Some(body)).await;
        assert_eq!(saved["lacks"], lacks, "{saved}");
        assert_eq!(saved["configured"], lacks.is_null());
    }
}

#[tokio::test]
async fn a_disconnect_forgets_the_keys_and_the_checks_and_turns_the_provider_off() {
    let server = server().await;
    let [acme, _] = two_workspaces();
    let owner = operator_of(&acme);
    let path = settings_of("github");
    server
        .host
        .check_finds(CODE.into(), Ok(Verified::Works { note: None }));
    let body = json!({ "credentials": { "token": "made-up-token" } });
    let (status, _) = server.send(&owner, Method::PATCH, &path, Some(body)).await;
    assert_eq!(status, StatusCode::OK);
    let (status, checked) = server
        .send(&owner, Method::POST, "/v1/providers/github/check", None)
        .await;
    assert_eq!(
        (status, &checked["check"]),
        (StatusCode::OK, &json!({ "state": "works" }))
    );

    let (status, gone) = server.send(&owner, Method::DELETE, &path, None).await;
    assert_eq!(status, StatusCode::OK, "{gone}");
    assert_eq!(gone["enabled"], false);
    assert_eq!(gone["configuredAt"], Value::Null);
    assert_eq!(gone["storedKeys"], json!([]));
    assert_eq!(gone["check"], json!({ "state": "none" }));
    assert_eq!(server.parts.saved(acme.id, &CODE), Fields::new());
    let cx = server.host.context(&ConnectionsModule);
    let txn = cx
        .txn(&TenantScope::of(&owner))
        .await
        .expect("a transaction");
    assert!(
        checks::all(&txn).await.expect("the checks").is_empty(),
        "the checks go with the keys"
    );
    let (status, twice) = server.send(&owner, Method::DELETE, &path, None).await;
    assert_eq!((status, twice), (StatusCode::OK, gone));
}

#[tokio::test]
async fn a_check_asks_the_service_and_keeps_what_it_said_until_the_keys_change() {
    let server = server().await;
    let [acme, _] = two_workspaces();
    let owner = operator_of(&acme);
    let check = format!("/v1/providers/{}/check", VISITS.as_str());
    let path = settings_of(VISITS.as_str());

    let (status, refused) = server.send(&owner, Method::POST, &check, None).await;
    assert_eq!(
        (status, refused["code"].as_str()),
        (StatusCode::CONFLICT, Some("no_account"))
    );
    let body = json!({ "credentials": { "siteUrl": "https://stats.example.com", "apiKey": "made-up-key" } });
    server.send(&owner, Method::PATCH, &path, Some(body)).await;
    let (status, refused) = server.send(&owner, Method::POST, &check, None).await;
    let sentence = "This provider tells whether its keys work only when it runs.";
    assert_eq!(
        (status, refused["message"].as_str()),
        (StatusCode::CONFLICT, Some(sentence))
    );

    let sentence = "The service refused this API key. Copy it again from its settings.";
    let refusal = Verified::Refused {
        sentence: sentence.to_owned(),
    };
    server.host.check_finds(VISITS.into(), Ok(refusal));
    let (status, found) = server.send(&owner, Method::POST, &check, None).await;
    assert_eq!(status, StatusCode::OK, "{found}");
    assert_eq!(
        found["check"],
        json!({ "state": "refused", "sentence": sentence })
    );
    let (_, read) = server.send(&owner, Method::GET, &path, None).await;
    assert_eq!(read["check"], found["check"]);

    server.parts.saves_at(TEST_NOW + Duration::minutes(5));
    let body = json!({ "credentials": { "apiKey": "made-up-key-2" } });
    let (_, saved) = server.send(&owner, Method::PATCH, &path, Some(body)).await;
    assert_eq!(
        saved["check"],
        json!({ "state": "unchecked" }),
        "a check of the keys before says nothing"
    );
    server.host.clock().advance(Duration::minutes(5));
    server
        .host
        .check_finds(VISITS.into(), Ok(Verified::Works { note: None }));
    let (_, works) = server.send(&owner, Method::POST, &check, None).await;
    assert_eq!(works["check"], json!({ "state": "works" }));

    server.host.check_finds(
        VISITS.into(),
        Err(Unavailable::Failed("made-up outage".to_owned())),
    );
    let (status, away) = server.send(&owner, Method::POST, &check, None).await;
    let sentence = "The service of this provider did not answer. Try again later.";
    assert_eq!(
        (status, away["message"].as_str()),
        (StatusCode::BAD_GATEWAY, Some(sentence))
    );
    assert!(
        !away.to_string().contains("outage"),
        "the reason goes to the log only"
    );

    let body = json!({ "enabled": false });
    server.send(&owner, Method::PATCH, &path, Some(body)).await;
    let (status, off) = server.send(&owner, Method::POST, &check, None).await;
    assert_eq!(
        (status, off["code"].as_str()),
        (StatusCode::CONFLICT, Some("provider_off"))
    );
    let (_, read) = server.send(&owner, Method::GET, &path, None).await;
    assert_eq!(read["check"], json!({ "state": "off" }));
}

#[tokio::test]
async fn members_read_owners_change_and_the_demo_and_visitors_keep_no_keys() {
    let server = server().await;
    let [acme, _] = two_workspaces();
    let path = settings_of(VISITS.as_str());
    let body = || Some(json!({ "enabled": false }));
    let member = person_of(&acme, Role::Editor);
    let (status, _) = server.guarded(&member, Method::GET, &path, None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .guarded(&member, Method::GET, "/v1/providers", None)
        .await;
    assert_eq!(status, StatusCode::OK);
    for (method, path) in [
        (Method::PATCH, path.clone()),
        (Method::DELETE, path.clone()),
    ] {
        let sent = if method == Method::PATCH {
            body()
        } else {
            None
        };
        let (status, _) = server.guarded(&member, method, &path, sent).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }
    let reader = key_of(&acme, KeyScope::Read);
    assert_eq!(
        server
            .guarded(&reader, Method::GET, "/v1/providers", None)
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        server.guarded(&reader, Method::GET, &path, None).await.0,
        StatusCode::FORBIDDEN
    );

    // The public demo is a flag of the installation, which the guard of the test host does not raise.
    let (_, document, _) = super::router().into_parts();
    let document = serde_json::to_value(document).expect("the document");
    let sentence = "The demo cannot store provider keys or connect accounts. Open your own workspace to connect a provider.";
    let changes = [
        ("/v1/providers/{providerId}/settings", "patch"),
        ("/v1/providers/{providerId}/settings", "delete"),
        ("/v1/providers/{providerId}/check", "post"),
    ];
    for (path, method) in changes {
        let policy = &document["paths"][path][method][ever_pinler_http::POLICY_EXTENSION];
        assert_eq!(
            policy["access"]["demo_unavailable"], sentence,
            "{path} {method}"
        );
    }
    let visitor = Principal {
        caller: Caller::Visitor {
            person: Person {
                id: PersonId(uuid::Uuid::from_u128(9)),
                own_workspace: acme.id,
                role: Role::Owner,
            },
            expires_at: None,
        },
        ..operator_of(&acme)
    };
    let (status, refused) = server.guarded(&visitor, Method::PATCH, &path, body()).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    assert_eq!(
        server.parts.switched(acme.id, &VISITS),
        None,
        "nothing changed"
    );
}

#[tokio::test]
async fn no_workspace_sees_or_changes_the_checks_of_another() {
    let database = TestDatabase::migrated(ConnectionsModule.migrations()).await;
    let probe = Probe::start(&database, a_row_in_each_table).await;
    let probe = probe.expect("no leak");
    let theirs = probe
        .ids_of_the_other(&checks::TABLE)
        .await
        .expect("the check of the other one");
    let theirs = theirs[0];
    probe
        .read("the checks", checks::all)
        .await
        .expect("no leak");
    let over = async |txn: &TenantTxn| {
        let refused = Finding::Refused("No.".to_owned());
        checks::record(txn, theirs, VISITS.as_str(), refused, TEST_NOW).await
    };
    probe
        .write("record over theirs", over)
        .await
        .expect("no leak");
    let forgets = async |txn: &TenantTxn| checks::forget(txn, VISITS.as_str()).await;
    probe.write("forget", forgets).await.expect("no leak");
}

/// The accounts the parts keep, with checks that found them working, a minute after the one before.
struct ModuleBench(Server);

#[ever_pinler_core::async_trait]
impl Bench for ModuleBench {
    fn connections(&self) -> Arc<dyn Connections> {
        self.0.host.service::<dyn Connections>(&ConnectionsModule)
    }

    async fn add_account(
        &self,
        workspace: WorkspaceId,
        plugin: PluginId,
        label: &str,
    ) -> AccountId {
        let server = &self.0;
        let host = &server.host;
        host.clock().advance(Duration::minutes(1));
        let now = ever_pinler_core::clock::Clock::now(host.clock());
        server.parts.saves_at(now);
        let field = if plugin == VISITS {
            "siteUrl"
        } else {
            "account"
        };
        let fields = Fields::from([(field.to_owned(), label.to_owned())]);
        let scope = TenantScope::for_workspace(workspace);
        let cx = host.context(&ConnectionsModule);
        let txn = cx.txn(&scope).await.expect("a transaction");
        let has_first = !server.parts.saved(workspace, &plugin).is_empty();
        let id = if has_first {
            AccountId(server.parts.add_more(workspace, &plugin, label, fields))
        } else {
            let secrets = fields
                .into_iter()
                .map(|(name, value)| (name, Some(Secret::new(value))));
            cx.parts()
                .save_account(&txn, &plugin.clone().into(), secrets.collect())
                .await
                .expect("saved");
            first_account(workspace, plugin.as_str())
        };
        checks::record(&txn, id.0, plugin.as_str(), Finding::Works, now)
            .await
            .expect("checked");
        txn.commit().await.expect("kept");
        id
    }

    async fn signs_in(&self, _: PluginId) {}
}

async fn bench() -> ModuleBench {
    ModuleBench(server().await)
}

#[tokio::test]
async fn the_module_lists_the_accounts_of_each_workspace() {
    conformance::listing(&bench().await).await;
}

#[tokio::test]
async fn the_module_marks_a_refused_account() {
    conformance::refusing(&bench().await).await;
}

#[tokio::test]
async fn a_person_connects_an_account_on_the_providers_page_and_comes_back_only_to_this_app() {
    let server = server().await;
    let [acme, _] = two_workspaces();
    let connections = server.host.service::<dyn Connections>(&ConnectionsModule);
    let call = ever_pinler_test_utils::call_in(&acme);
    let ask = |plugin: PluginId, back_to: &str| ever_pinler_connections_api::ConnectLinkAsk {
        plugin,
        back_to: back_to.to_owned(),
    };
    let form = connections.connect_link(&call, ask(VISITS, "/projects/1/site-data"));
    let form = form.await.expect("an answer").expect("a link");
    assert_eq!(
        form.address,
        format!("/providers#provider-{}", VISITS.as_str())
    );
    assert_eq!(
        form.kind,
        ever_pinler_connections_api::ConnectKind::AccountForm
    );
    let code = connections.connect_link(&call, ask(CODE, "/projects/1/submissions"));
    let code = code.await.expect("an answer").expect("a link");
    assert_eq!(
        code.address, "/providers#provider-github",
        "the id the page shows"
    );
    let away = connections.connect_link(&call, ask(SEARCH, "https://evil.test/"));
    let away = away.await.expect("an answer").expect_err("refused");
    assert_eq!(away.message, "Come back to a page of this app.");
    let unknown = connections.connect_link(&call, ask(RESEARCH, "/providers"));
    let unknown = unknown.await.expect("an answer");
    assert!(unknown.is_ok(), "a research supplier is on the page too");
    let nothing = PluginId::from_static("ever.nothing");
    let missing = connections.connect_link(&call, ask(nothing, "/providers"));
    let missing = missing
        .await
        .expect("an answer")
        .expect_err("no such provider");
    assert_eq!(missing.status, 404);
}
