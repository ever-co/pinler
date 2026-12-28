// SPDX-License-Identifier: Apache-2.0
//! The choice of models against the table, with two model plugins that say where their text goes: one at a service, one
//! on this computer.

use std::collections::BTreeSet;
use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode, header};
use ever_pinler_auth::Grants;
use ever_pinler_connections_api::models::{Choices, Models};
use ever_pinler_connections_api::testing::models_conformance::{
    self as suite, HERE, OTHER_PROJECT, OUTSIDE, PROJECT,
};
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing, Pieces};
use ever_pinler_core::id::{KeyId, PersonId, WorkspaceId};
use ever_pinler_core::name::{PartId, PluginId};
use ever_pinler_core::principal::{Caller, Person, Principal, Role, Workspace};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::testing::{Probe, TestDatabase};
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_model_api::{
    Abilities, ChatReply, ChatRequest, DataPolicy, Description, ModelChat, ModelInfo, Piece,
    SchemaSupport,
};
use ever_pinler_module_api::Module as _;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_projects_api::testing::FakeProjects;
use ever_pinler_projects_api::{Project, ProjectId, Projects};
use ever_pinler_test_utils::{TEST_NOW, call_in, operator_of, two_workspaces};
use ever_pinler_workspaces_api::KeyScope;
use serde_json::{Value, json};
use uuid::Uuid;

use super::table::{self, Allowed, Lines, Model, PriceLine, Prices};
use crate::ConnectionsModule;
use crate::accounts::first_account;
use crate::checks::{self, Finding};

const CHOICES: &str = "/v1/models/choices";

/// A model that only says what it is. Nothing here may ask it a question.
struct MadeUp {
    data: DataPolicy,
    lists: bool,
}

#[async_trait]
impl ModelChat for MadeUp {
    async fn describe(&self, _: &Call, _: Nothing) -> Answer<Description> {
        Ok(Description {
            abilities: Abilities {
                schema: SchemaSupport::None,
                tools: true,
                streaming: false,
                images: false,
            },
            data: self.data.clone(),
            default_model: Some("usual".to_owned()),
        })
    }

    async fn complete(&self, _: &Call, _: ChatRequest) -> Answer<ChatReply> {
        Err(CallError::permanent(
            "asked",
            "no operation here asks a model",
        ))
    }

    async fn stream(
        &self,
        call: &Call,
        request: ChatRequest,
        _: &mut dyn Pieces<Piece>,
    ) -> Answer<ChatReply> {
        self.complete(call, request).await
    }

    async fn models(&self, _: &Call, _: Nothing) -> Answer<Vec<ModelInfo>> {
        if !self.lists {
            return Err(CallError::retry("unreachable", "the service is away"));
        }
        let one = |id: &str, name: Option<&str>| ModelInfo {
            id: id.to_owned(),
            name: name.map(str::to_owned),
            context_tokens: Some(8_000),
        };
        Ok(vec![one("small", Some("Small 3")), one("large", None)])
    }

    async fn configured(&self, _: &Call, _: Nothing) -> Answer<bool> {
        Ok(true)
    }
}

struct Server {
    _database: TestDatabase,
    host: TestHost,
}

fn plugin(id: &PartId, title: &str) -> Manifest {
    let id = PluginId::parse(id.as_str()).expect("the id of a plugin");
    Manifest::plugin(id, title, "Made up.", Version::new(0, 1, 0)).provides::<dyn ModelChat>()
}

async fn server_where(outside_lists: bool) -> Server {
    let database = TestDatabase::migrated(ConnectionsModule.migrations()).await;
    let [acme, birch] = two_workspaces();
    let projects = FakeProjects::default();
    for (id, workspace) in [(PROJECT, &acme), (OTHER_PROJECT, &acme), (THEIRS, &birch)] {
        projects.add(Project {
            id,
            workspace_id: workspace.id,
            name: "Harbor Cafe".to_owned(),
            domain: "harbor-cafe.example".to_owned(),
            market: "US".to_owned(),
            language: "en".to_owned(),
            created_at: TEST_NOW,
        });
    }
    let outside = MadeUp {
        data: DataPolicy::Outside {
            provider: "Made-up service".to_owned(),
        },
        lists: outside_lists,
    };
    let here = MadeUp {
        data: DataPolicy::ThisComputer,
        lists: true,
    };
    let host = TestHost::new(database.app().await)
        .offer::<dyn Projects>(Arc::new(projects))
        .plugin::<dyn ModelChat>(plugin(&OUTSIDE, "Outside"), Arc::new(outside))
        .plugin::<dyn ModelChat>(plugin(&HERE, "Here"), Arc::new(here));
    Server {
        _database: database,
        host,
    }
}

async fn server() -> Server {
    server_where(true).await
}

const THEIRS: ProjectId = ProjectId(Uuid::from_u128(0xC));

impl Server {
    async fn send(
        &self,
        caller: &Principal,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let request = Request::builder().method(method).uri(path);
        let request = match body {
            Some(body) => request
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string())),
            None => request.body(Body::empty()),
        };
        let grants = Grants::new(KeyScope::declared(), ConnectionsModule.permissions());
        let request = request.expect("a request");
        let answer = self
            .host
            .send_guarded(&ConnectionsModule, grants, Some(caller), request);
        let answer = answer.await;
        let status = answer.status();
        let body = to_bytes(answer.into_body(), 1_000_000).await;
        let body = body.expect("a body");
        let value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        (status, value)
    }

    async fn saves(&self, caller: &Principal, path: &str, body: Value) -> Value {
        let (status, saved) = self.send(caller, Method::PUT, path, Some(body)).await;
        assert_eq!(status, StatusCode::OK, "{saved}");
        saved
    }

    async fn refuses(&self, caller: &Principal, path: &str, body: Value) -> (u16, String) {
        let (status, refused) = self.send(caller, Method::PUT, path, Some(body)).await;
        let sentence = refused["error"]["message"].as_str();
        let sentence = sentence.or_else(|| refused["message"].as_str());
        let sentence = sentence.unwrap_or_else(|| panic!("no sentence: {refused}"));
        (status.as_u16(), sentence.to_owned())
    }

    async fn reads(&self, caller: &Principal, path: &str) -> Value {
        let (status, read) = self.send(caller, Method::GET, path, None).await;
        assert_eq!(status, StatusCode::OK, "{read}");
        read
    }
}

fn of_project(project: ProjectId) -> String {
    format!("{CHOICES}?project={}", project.0)
}

fn person(workspace: &Workspace, role: Role) -> Principal {
    let person = Person {
        id: PersonId(Uuid::from_u128(5)),
        own_workspace: workspace.id,
        role,
    };
    Principal {
        workspace: workspace.clone(),
        caller: Caller::Account(person),
    }
}

/// The line of one kind of work.
fn line<'a>(choices: &'a Value, work: &str) -> &'a Value {
    let lines = choices["lines"].as_array().expect("lines");
    let found = lines.iter().find(|line| line["work"] == work);
    found.unwrap_or_else(|| panic!("no line {work}: {choices}"))
}

#[ever_pinler_core::async_trait]
impl suite::Bench for Server {
    fn models(&self) -> Arc<dyn Models> {
        self.host.service::<dyn Models>(&ConnectionsModule)
    }

    async fn save(&self, workspace: WorkspaceId, project: Option<ProjectId>, choices: Choices) {
        let cx = self.host.context(&ConnectionsModule);
        let scope = TenantScope::for_workspace(workspace);
        let txn = cx.txn(&scope).await.expect("a transaction");
        let prices = choices.prices.into_iter();
        let row = Model {
            workspace_id: workspace.uuid(),
            id: project.map_or(workspace.uuid(), |project| project.0),
            lines: Lines(match project {
                Some(_) => choices.project,
                None => choices.workspace,
            }),
            allowed: choices.allowed.map(Allowed),
            only_free: choices.only_free,
            prices: Prices(
                prices
                    .map(|(name, price)| PriceLine { name, price })
                    .collect(),
            ),
            changed_at: TEST_NOW,
            changed_by: None,
        };
        table::save(&txn, row).await.expect("saved");
        txn.commit().await.expect("kept");
    }
}

#[tokio::test]
async fn the_module_holds_to_the_suite_of_the_contract() {
    suite::nothing_chosen(&server().await).await;
    suite::project_before_workspace(&server().await).await;
    suite::only_the_list(&server().await).await;
}

#[tokio::test]
async fn an_owner_chooses_for_the_workspace_and_for_one_project() {
    let server = server().await;
    let [acme, birch] = two_workspaces();
    let owner = person(&acme, Role::Owner);
    let before = server.reads(&owner, CHOICES).await;
    assert_eq!(before["changedAt"], Value::Null);
    assert_eq!(before["allowed"], Value::Null);
    for work in ["chat", "assistants", "writing", "sorting"] {
        let line = line(&before, work);
        assert_eq!(line["first"], Value::Null);
        assert_eq!(line["chosenBy"], "nobody");
        let uses = json!({ "model": { "plugin": OUTSIDE, "model": null }, "price": null });
        assert_eq!(line["uses"], uses, "{work}: nobody said what it costs");
    }

    let small = json!({ "plugin": HERE, "model": "small" });
    let chosen = json!({
        "lines": [
            { "work": "chat", "first": small },
            { "work": "writing", "second": { "plugin": OUTSIDE } },
        ],
        "prices": [{ "model": { "plugin": OUTSIDE }, "inputUsd": 0.15, "outputUsd": 0.6 }],
    });
    let saved = server.saves(&owner, CHOICES, chosen.clone()).await;
    let writing = line(&saved, "writing");
    assert_eq!(writing["uses"]["model"], small, "as Ever SI");
    let price = json!({ "inputUsd": 0.15, "outputUsd": 0.6, "writtenOn": day_of_test() });
    assert_eq!(writing["thenUses"]["price"], price);
    let nothing = json!({ "inputUsd": 0.0, "outputUsd": 0.0, "writtenOn": null });
    assert_eq!(writing["uses"]["price"], nothing, "it is on this computer");
    assert_eq!(server.reads(&owner, CHOICES).await, saved);

    let own = json!({ "lines": [{ "work": "writing", "first": { "plugin": OUTSIDE, "model": "large" } }] });
    let project = server.saves(&owner, &of_project(PROJECT), own).await;
    let writing = line(&project, "writing");
    assert_eq!(
        (&writing["uses"]["model"]["model"], &writing["chosenBy"]),
        (&json!("large"), &json!("project"))
    );
    assert_eq!(
        writing["thenUses"],
        Value::Null,
        "the project chose its line"
    );
    let chat = line(&project, "chat");
    assert_eq!(
        (&chat["first"], &chat["uses"]["model"]),
        (&Value::Null, &small)
    );
    let other = server.reads(&owner, &of_project(OTHER_PROJECT)).await;
    assert_eq!(line(&other, "writing")["uses"]["model"], small);
    let theirs = server.reads(&person(&birch, Role::Owner), CHOICES).await;
    assert_eq!(theirs, before, "another workspace saw nothing of it");

    let entries = server.host.audit();
    let last = entries.last().expect("an entry");
    assert_eq!((entries.len(), last.record), (2, Some(PROJECT.0)));
    let lines = json!([format!("Writing: {OUTSIDE} large")]);
    assert_eq!(last.details["lines"], lines);
}

fn day_of_test() -> Value {
    json!(TEST_NOW.date().to_string())
}

#[tokio::test]
async fn a_price_keeps_its_day_until_it_changes() {
    let server = server().await;
    let [acme, _] = two_workspaces();
    let owner = person(&acme, Role::Owner);
    let prices = |large: f64| {
        json!({ "prices": [
            { "model": { "plugin": OUTSIDE, "model": "small" }, "inputUsd": 0.1, "outputUsd": 0.4 },
            { "model": { "plugin": OUTSIDE, "model": "large" }, "inputUsd": large, "outputUsd": 9 },
        ] })
    };
    server.saves(&owner, CHOICES, prices(3.0)).await;
    server.host.clock().advance(time::Duration::days(3));
    let saved = server.saves(&owner, CHOICES, prices(2.5)).await;
    let day = |place: usize| &saved["prices"][place]["price"]["writtenOn"];
    assert_eq!(*day(0), day_of_test(), "it is as old as it was");
    let today = (TEST_NOW + time::Duration::days(3)).date().to_string();
    assert_eq!(*day(1), json!(today));
}

#[tokio::test]
async fn what_the_rules_refuse_is_not_saved_and_not_asked() {
    let server = server().await;
    let [acme, _] = two_workspaces();
    let owner = person(&acme, Role::Owner);
    let large = json!({ "plugin": OUTSIDE, "model": "large" });
    let small = json!({ "plugin": HERE, "model": "small" });
    let own = json!({ "lines": [{ "work": "writing", "first": large }] });
    server
        .saves(&owner, &of_project(PROJECT), own.clone())
        .await;

    let narrowed = json!({ "allowed": [small], "lines": [{ "work": "chat", "first": large }] });
    let not_on_it = "large is not on the list of models this workspace may use. An owner can add it in the settings, under Models.";
    let refused = server.refuses(&owner, CHOICES, narrowed).await;
    assert_eq!(refused, (403, not_on_it.to_owned()));
    server
        .saves(&owner, CHOICES, json!({ "allowed": [small] }))
        .await;
    let project = server.reads(&owner, &of_project(PROJECT)).await;
    let writing = line(&project, "writing");
    assert_eq!(
        (&writing["refused"], &writing["uses"]),
        (&json!(not_on_it), &Value::Null)
    );
    assert_eq!(line(&project, "chat")["uses"]["model"], small);
    let refused = server.refuses(&owner, &of_project(PROJECT), own).await;
    assert_eq!(refused, (403, not_on_it.to_owned()));

    let free = json!({ "onlyFree": true, "lines": [{ "work": "chat", "first": large }] });
    let nobody_said = "This workspace only uses models that cost nothing, and nobody said what large costs. An owner says it in the settings, under Models.";
    let refused = server.refuses(&owner, CHOICES, free.clone()).await;
    assert_eq!(refused, (409, nobody_said.to_owned()));
    let mut with_price = free;
    with_price["prices"] = json!([{ "model": large, "inputUsd": 0, "outputUsd": 0 }]);
    let saved = server.saves(&owner, CHOICES, with_price).await;
    assert_eq!(line(&saved, "chat")["uses"]["model"], large);
}

#[tokio::test]
async fn a_choice_that_says_something_else_is_refused_with_its_place() {
    let server = server().await;
    let [acme, _] = two_workspaces();
    let owner = person(&acme, Role::Owner);
    let here = json!({ "plugin": HERE });
    let unknown = json!({ "plugin": "ever.model.nobody-has" });
    let blank = json!({ "plugin": HERE, "model": " small" });
    let price = |usd: f64| json!({ "model": here, "inputUsd": usd, "outputUsd": 0 });
    let table = [
        (
            json!({ "lines": [{ "work": "chat", "second": here }] }),
            "lines[0].second",
        ),
        (
            json!({ "lines": [{ "work": "writing", "first": unknown }] }),
            "lines[0].first.plugin",
        ),
        (
            json!({ "lines": [{ "work": "sorting", "first": blank }] }),
            "lines[0].first.model",
        ),
        (
            json!({ "lines": [{ "work": "sorting" }, { "work": "sorting" }] }),
            "lines[1].work",
        ),
        (json!({ "allowed": [here, unknown] }), "allowed[1].plugin"),
        (
            json!({ "prices": [price(1.0), price(2.0)] }),
            "prices[1].model",
        ),
    ];
    for (body, place) in table {
        let (status, refused) = server.send(&owner, Method::PUT, CHOICES, Some(body)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{place}: {refused}");
        assert!(
            refused.to_string().contains(&format!("\"{place}\"")),
            "{place}: {refused}"
        );
    }
    let below = json!({ "prices": [price(-1.0)] });
    assert_eq!(server.refuses(&owner, CHOICES, below).await.0, 400);
    let (status, sentence) = server
        .refuses(&owner, &of_project(PROJECT), json!({ "onlyFree": true }))
        .await;
    assert_eq!(status, 400);
    assert!(
        sentence
            .starts_with("The list of models, the switch and the prices belong to the workspace.")
    );
    let (status, _) = server.refuses(&owner, &of_project(THEIRS), json!({})).await;
    assert_eq!(status, 404, "a project of another workspace");
    let changed = server.reads(&owner, CHOICES).await["changedAt"].clone();
    assert_eq!(changed, Value::Null, "nothing was saved");
}

#[tokio::test]
async fn everybody_reads_and_only_an_owner_in_person_chooses() {
    let server = server().await;
    let [acme, _] = two_workspaces();
    let caller = |caller: Caller| Principal {
        workspace: acme.clone(),
        caller,
    };
    let key = |scope: KeyScope| {
        caller(Caller::IntegrationKey {
            id: KeyId(Uuid::from_u128(7)),
            scopes: BTreeSet::from([scope.name()]),
        })
    };
    let Caller::Account(owner) = person(&acme, Role::Owner).caller else {
        unreachable!("it was made as an account");
    };
    let visitor = caller(Caller::Visitor {
        person: owner,
        expires_at: None,
    });
    let table = [
        ("the operator", operator_of(&acme), true),
        ("an owner", person(&acme, Role::Owner), true),
        ("an editor", person(&acme, Role::Editor), false),
        ("a viewer", person(&acme, Role::Viewer), false),
        ("a visitor", visitor, false),
        ("a key that reads", key(KeyScope::Read), false),
    ];
    for (who, caller, chooses) in table {
        for path in [CHOICES, "/v1/models"] {
            server.reads(&caller, path).await;
        }
        let (status, _) = server
            .send(&caller, Method::PUT, CHOICES, Some(json!({})))
            .await;
        assert_eq!(status.is_success(), chooses, "{who}: {status}");
    }
}

#[tokio::test]
async fn the_list_says_where_the_text_goes_and_what_nobody_said() {
    let [acme, _] = two_workspaces();
    let owner = person(&acme, Role::Owner);
    let server = server().await;
    let rules = json!({ "allowed": [{ "plugin": HERE }, { "plugin": OUTSIDE, "model": "small" }] });
    server.saves(&owner, CHOICES, rules).await;
    let list = server.reads(&owner, "/v1/models").await;
    let models = list["models"].as_array().expect("models");
    let short: Vec<Value> = models
        .iter()
        .map(|one| {
            let name = &one["model"]["model"];
            let is_free = &one["price"]["inputUsd"];
            json!([
                one["title"],
                name,
                one["name"],
                one["goesTo"],
                one["service"],
                is_free,
                one["refused"].is_null()
            ])
        })
        .collect();
    let service = "Made-up service";
    // The usual one of the plugin outside may be used: the list says which one that is.
    let expected = [
        json!(["Outside", null, "usual", "outside", service, null, true]),
        json!([
            "Outside", "small", "Small 3", "outside", service, null, true
        ]),
        json!(["Outside", "large", null, "outside", service, null, false]),
        json!(["Here", null, "usual", "this_computer", null, 0.0, true]),
        json!([
            "Here",
            "small",
            "Small 3",
            "this_computer",
            null,
            0.0,
            false
        ]),
        json!(["Here", "large", null, "this_computer", null, 0.0, false]),
    ];
    assert_eq!(short, expected);
    assert_eq!(list["notListed"], json!([]));

    let away = server_where(false).await;
    let list = away.reads(&owner, "/v1/models").await;
    assert_eq!(
        list["notListed"],
        json!([{ "plugin": OUTSIDE, "title": "Outside" }])
    );
    assert_eq!(list["models"].as_array().map(Vec::len), Some(1 + 3));
}

#[tokio::test]
async fn without_a_model_the_sentence_says_what_to_do() {
    let server = server().await;
    let [acme, _] = two_workspaces();
    for plugin in [OUTSIDE, HERE] {
        server.host.switch(&plugin, false);
    }
    let choices = server.reads(&person(&acme, Role::Viewer), CHOICES).await;
    let chat = line(&choices, "chat");
    let sentence = "Connect a model first: an owner connects one in the settings of the workspace.";
    assert_eq!(
        (&chat["refused"], &chat["uses"]),
        (&json!(sentence), &Value::Null)
    );
    let ask = ever_pinler_connections_api::models::ModelAsk::new(
        ever_pinler_connections_api::models::Work::Chat,
    );
    let models = server.host.service::<dyn Models>(&ConnectionsModule);
    let answer = models
        .choose(&call_in(&acme), ask)
        .await
        .expect("an answer");
    assert_eq!(answer.expect_err("none is connected").code, "no_model");
}

/// The choice of the workspace with nothing chosen.
fn nothing_chosen(txn: &TenantTxn) -> Model {
    Model {
        workspace_id: txn.scope().workspace().uuid(),
        id: txn.scope().workspace().uuid(),
        lines: Lines::default(),
        allowed: None,
        only_free: false,
        prices: Prices::default(),
        changed_at: TEST_NOW,
        changed_by: None,
    }
}

/// The probe for leaks wants something of both workspaces in every table of the module.
pub(crate) async fn a_row_in_each_table(txn: &TenantTxn) -> Result<(), DbErr> {
    let account = first_account(txn.scope().workspace(), OUTSIDE.as_str());
    checks::record(txn, account.0, OUTSIDE.as_str(), Finding::Works, TEST_NOW).await?;
    table::save(txn, nothing_chosen(txn)).await
}

#[tokio::test]
async fn no_workspace_sees_or_changes_the_choice_of_another() {
    let database = TestDatabase::migrated(ConnectionsModule.migrations()).await;
    let probe = Probe::start(&database, a_row_in_each_table).await;
    let probe = probe.expect("no leak");
    let theirs = probe.ids_of_the_other(&table::TABLE).await;
    let theirs = theirs.expect("the choice of the other one")[0];
    let reads = async |txn: &TenantTxn| table::choices(txn, Some(ProjectId(theirs))).await;
    probe.read("the choice", reads).await.expect("no leak");
    let over = async |txn: &TenantTxn| {
        let over = Model {
            id: theirs,
            only_free: true,
            ..nothing_chosen(txn)
        };
        table::save(txn, over).await
    };
    probe
        .write("save over theirs", over)
        .await
        .expect("no leak");
}
