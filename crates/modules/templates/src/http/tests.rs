// SPDX-License-Identifier: Apache-2.0
//! What somebody who calls the operations gets, against the tables, a project service without a database and a module
//! that has audiences.

mod access;
mod approval;
mod changes;
mod checks;
mod copies;
mod links;
mod list;
mod room;
mod texts;
mod undo;
mod versions;

use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode, header};
use axum::response::Response;
use ever_pinler_core::id::IdGenerator as _;
use ever_pinler_core::name::{ModuleId, RecordKind};
use ever_pinler_core::principal::{Caller, Person, Principal, Role, Workspace};
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_db::{Db, TenantTxn};
use ever_pinler_http::ApiResult;
use ever_pinler_identity_api::testing::{FakeIdentity, person};
use ever_pinler_identity_api::{People, PersonCard};
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_module_api::{Card, CardDecl, Cards, Module, ModuleContext};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_projects_api::testing::FakeProjects;
use ever_pinler_projects_api::{Project, ProjectId, Projects};
use ever_pinler_test_utils::{CountedIds, TEST_NOW, two_workspaces};
use ever_pinler_turns_api::TurnsList;
use ever_pinler_turns_api::testing::FakeTurns;
use sea_orm::ActiveValue::Set;
use sea_orm::QueryOrder as _;
use sea_orm::entity::prelude::*;
use sea_orm_migration::async_trait::async_trait;
use serde_json::{Value, json};
use url::Url;

use crate::TemplatesModule;
use crate::tables::tests::{a_version, a_yes, database, first_workspace, of_an_audience};
use crate::tables::{text, version};

/// The moment the tests stand at, as the API writes it.
const NOW: &str = "2026-03-02T09:00:00.000Z";

/// The module that has audiences, with one of them.
struct Subscribers;

const NEWSLETTER: Uuid = Uuid::from_u128(0xA0D1);

#[async_trait]
impl Cards for Subscribers {
    async fn read(
        &self,
        _: &ModuleContext,
        _: &Principal,
        project: ProjectId,
        ids: &[Uuid],
    ) -> ApiResult<Vec<Card>> {
        let card = |id: &Uuid| Card {
            id: *id,
            project,
            title: "Product news".to_owned(),
            line: "214 people".to_owned(),
            address: format!("subscribers/audiences/{id}"),
            state: None,
        };
        let known = ids.iter().filter(|id| **id == NEWSLETTER);
        Ok(known.map(card).collect())
    }
}

impl Module for Subscribers {
    fn id(&self) -> ModuleId {
        ModuleId::from_static("subscribers")
    }

    fn manifest(&self) -> Manifest {
        let version = Version::new(0, 1, 0);
        Manifest::module(self.id(), "Subscribers", "Keeps audiences.", version)
    }

    fn cards(&self) -> Vec<CardDecl> {
        vec![CardDecl {
            record: RecordKind::from_static("audience"),
            title: "Audience".to_owned(),
            cards: Arc::new(Self),
        }]
    }
}

/// A server with two projects of the first workspace, and the person who writes there.
struct Bench {
    database: TestDatabase,
    host: TestHost,
    projects: Arc<FakeProjects>,
    turns: FakeTurns,
    ids: CountedIds,
    project: ProjectId,
    other_project: ProjectId,
    writer: Principal,
}

impl Bench {
    async fn new() -> Self {
        let database = database().await;
        let db = database.app().await;
        Self::on(database, db)
    }

    /// With this connection to the database.
    fn on(database: TestDatabase, db: Db) -> Self {
        let people = FakeIdentity::new();
        people.add_person(maria());
        people.add_person(jo());
        let people = Arc::new(people);
        let projects = Arc::new(FakeProjects::new(people.clone()));
        let turns = FakeTurns::new(TemplatesModule.turns().into_iter().map(|kind| kind.form));
        let app = Url::parse("https://pinler.example.com").expect("an address");
        let host = TestHost::new(db)
            .public_url(app)
            .offer::<dyn TurnsList>(Arc::new(turns.clone()))
            .offer::<dyn Projects>(projects.clone())
            .offer::<dyn People>(people)
            .beside(Subscribers);
        let ids = CountedIds::default();
        let [acme, _] = two_workspaces();
        let project = add_project(&projects, &ids, &acme, "de");
        let other_project = add_project(&projects, &ids, &acme, "en");
        Self {
            database,
            host,
            projects,
            turns,
            ids,
            project,
            other_project,
            writer: works_as(&maria(), Role::Editor),
        }
    }

    async fn call(
        &self,
        caller: &Principal,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let request = request(self.project, method, path, body);
        let answer = self.host.send(&TemplatesModule, Some(caller), request);
        answer_of(answer.await).await
    }

    /// The answer of a call of the writer that works.
    async fn done(&self, method: Method, path: &str, body: Option<Value>) -> Value {
        let (status, answer) = self.call(&self.writer, method, path, body).await;
        assert!(status.is_success(), "{status}: {answer}");
        answer
    }

    /// The status, the code and the sentence of a refusal.
    async fn refusal(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> (u16, String, String) {
        let (status, answer) = self.call(&self.writer, method, path, body).await;
        let words = |member: &str| answer[member].as_str().unwrap_or_default().to_owned();
        (status.as_u16(), words("code"), words("message"))
    }

    /// A new e-mail with this name.
    async fn template(&self, name: &str) -> Value {
        let input = json!({ "name": name, "kind": "e-mail" });
        self.done(Method::POST, "", Some(input)).await
    }

    /// The names of a list, in its order.
    async fn names(&self, query: &str) -> Vec<String> {
        let list = self.done(Method::GET, query, None).await;
        names_of(&list)
    }

    /// Saves a version of the text of a template in its first language and puts it in use. The words of the draft stay
    /// those of the version.
    async fn approve(&self, template: &Value) {
        let txn = first_workspace(&self.database).await;
        approve_in(&txn, template).await;
        txn.commit().await.expect("kept");
    }

    /// Writes other words into the draft of a template.
    async fn write(&self, template: &Value, words: &str) {
        let txn = first_workspace(&self.database).await;
        let mut draft: text::ActiveModel = draft_of(&txn, id_of(template)).await.into();
        draft.subject = Set(json!([{ "words": { "text": words } }]));
        draft.update(txn.conn()).await.expect("a draft");
        txn.commit().await.expect("kept");
    }

    /// The confirmation of the audience "Product news".
    async fn text_of_an_audience(&self) -> Uuid {
        let txn = first_workspace(&self.database).await;
        let mut confirmation = of_an_audience(&txn, NEWSLETTER);
        confirmation.project_id = Set(self.project.uuid());
        let id = *confirmation.id.as_ref();
        confirmation.insert(txn.conn()).await.expect("a row");
        txn.commit().await.expect("kept");
        id
    }
}

/// The same in a transaction that goes on.
async fn approve_in(txn: &TenantTxn, template: &Value) {
    let item = id_of(template);
    let draft = draft_of(txn, item).await;
    let version = version::ActiveModel {
        language: Set(draft.language.clone()),
        subject: Set(draft.subject.clone()),
        preview: Set(draft.preview.clone()),
        blocks: Set(draft.blocks.clone()),
        ..a_version(txn, item, 1)
    };
    let version_id = *version.id.as_ref();
    version.insert(txn.conn()).await.expect("a version");
    let yes = a_yes(txn, version_id);
    yes.insert(txn.conn()).await.expect("a yes");
    let mut draft: text::ActiveModel = draft.into();
    draft.approved_version_id = Set(Some(version_id));
    draft.update(txn.conn()).await.expect("a draft");
}

fn add_project(
    projects: &FakeProjects,
    ids: &CountedIds,
    workspace: &Workspace,
    language: &str,
) -> ProjectId {
    let id = ProjectId::from(ids.next());
    projects.add(Project {
        id,
        workspace_id: workspace.id,
        name: "Slotwise".to_owned(),
        domain: "slotwise.example.com".to_owned(),
        market: "US".to_owned(),
        language: language.to_owned(),
        created_at: TEST_NOW,
    });
    id
}

fn maria() -> PersonCard {
    PersonCard {
        name: "Maria".to_owned(),
        ..person(1)
    }
}

fn jo() -> PersonCard {
    PersonCard {
        name: "Jo".to_owned(),
        ..person(2)
    }
}

/// A person at work in the first workspace.
fn works_as(person: &PersonCard, role: Role) -> Principal {
    let [acme, _] = two_workspaces();
    Principal {
        workspace: acme,
        caller: Caller::Account(Person {
            id: person.id,
            own_workspace: person.own_workspace.id,
            role,
        }),
    }
}

/// A request to the templates of a project. `path` stands below them.
fn request(project: ProjectId, method: Method, path: &str, body: Option<Value>) -> Request<Body> {
    let path = format!("/v1/projects/{}/templates{path}", project.uuid());
    let request = Request::builder().method(method).uri(path);
    let request = match body {
        Some(body) => request
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string())),
        None => request.body(Body::empty()),
    };
    request.expect("a request")
}

async fn answer_of(answer: Response<Body>) -> (StatusCode, Value) {
    let status = answer.status();
    let body = to_bytes(answer.into_body(), 4_000_000).await;
    let body = body.expect("a body");
    let value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    (status, value)
}

async fn draft_of(txn: &TenantTxn, item: Uuid) -> text::Model {
    let draft = text::Entity::find()
        .filter(text::Column::ItemId.eq(item))
        .order_by_asc(text::Column::Language);
    let draft = draft.one(txn.conn()).await.expect("an answer");
    draft.expect("a draft")
}

fn id_of(template: &Value) -> Uuid {
    let id = template["id"].as_str().expect("an id");
    Uuid::parse_str(id).expect("an id")
}

fn names_of(list: &Value) -> Vec<String> {
    let templates = list["templates"].as_array().expect("a list");
    let name = |template: &Value| template["name"].as_str().expect("a name").to_owned();
    templates.iter().map(name).collect()
}
