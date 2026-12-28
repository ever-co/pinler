// SPDX-License-Identifier: Apache-2.0
//! A project with what the modules beside this one hold of it, and made-up sites to read.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use axum::http::{Method, StatusCode};
use ever_pinler_core::async_trait;
use ever_pinler_core::principal::{Caller, Principal, Workspace};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::testing::{NamedWorkspaces, TestDatabase};
use ever_pinler_db::{Db, TenantTxn};
use ever_pinler_http::ThroughTool;
use ever_pinler_module_api::Module as _;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_plugin_api::outbound::{
    Bytes, HttpAnswer, HttpRequest, HttpStream, Outbound, OutboundError, Reason,
};
use ever_pinler_projects_api::testing::FakeProjects;
use ever_pinler_projects_api::{Project, ProjectId, Projects};
use ever_pinler_research_api::Research;
use ever_pinler_research_api::testing::FakeResearch;
use ever_pinler_research_data_api::testing::FakeResearchData;
use ever_pinler_research_data_api::{ResearchData, RunId};
use ever_pinler_submissions_api::Submissions;
use ever_pinler_submissions_api::testing::{FakeSubmissions, made_up_profile};
use ever_pinler_test_utils::{CountedIds, TEST_NOW, two_workspaces};
use ever_pinler_visibility_api::Visibility;
use ever_pinler_visibility_api::testing::FakeVisibility;
use sea_orm::ActiveValue::Set;
use sea_orm::{ColumnTrait as _, EntityTrait as _, QueryFilter as _};
use serde_json::{Value, json};
use time::format_description::well_known::Rfc3339;
use time::{Duration, OffsetDateTime};

use super::{project_id, projects, read, request, send};
use crate::MentionsModule;
use crate::domain::reasons::{Reason as Found, ReasonKind};
use crate::prospects::address_key;
use crate::tables::kinds::ProspectState;
use crate::tables::prospect::{self, Reasons};

/// Pages by their path, on any site.
#[derive(Default)]
pub(super) struct Sites(Mutex<HashMap<String, String>>);

impl Sites {
    pub(super) fn serve(&self, path: &str, source: &str) {
        let mut pages = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        pages.insert(path.to_owned(), source.to_owned());
    }
}

#[async_trait]
impl Outbound for Sites {
    async fn open(&self, _: HttpRequest) -> Result<HttpStream, OutboundError> {
        Err(OutboundError::new(
            Reason::NameNotFound,
            "pages are read whole",
        ))
    }

    async fn send(&self, request: HttpRequest) -> Result<HttpAnswer, OutboundError> {
        let pages = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let page = pages.get(request.url.path()).cloned();
        Ok(HttpAnswer {
            status: if page.is_some() { 200 } else { 404 },
            url: request.url,
            headers: vec![("content-type".to_owned(), "text/html".to_owned())],
            body: Bytes(page.unwrap_or_default().into_bytes()),
        })
    }

    async fn text_records(&self, _: &str) -> Result<Vec<String>, OutboundError> {
        Ok(Vec::new())
    }
}

/// One project of the first workspace.
pub(super) struct World {
    /// It stays until the test ends.
    _database: TestDatabase,
    /// Fails the test when a statement names no workspace.
    _statements: NamedWorkspaces,
    pub(super) app: Db,
    projects: Arc<FakeProjects>,
    submissions: Arc<FakeSubmissions>,
    pub(super) research: FakeResearch,
    pub(super) sites: Arc<Sites>,
    runs: Vec<Value>,
    cited: Vec<Value>,
    /// What the visibility module knows, where the workspace has it.
    pub(super) visibility: Option<FakeVisibility>,
    pub(super) now: OffsetDateTime,
    ids: u64,
}

impl World {
    pub(super) async fn new() -> Self {
        let database = TestDatabase::migrated(MentionsModule.migrations()).await;
        let (app, statements) = database.app_naming_workspaces().await;
        let world = Self {
            app,
            _database: database,
            _statements: statements,
            projects: projects(),
            submissions: Arc::default(),
            research: Self::research(),
            sites: Arc::default(),
            runs: Vec::new(),
            cited: Vec::new(),
            visibility: None,
            now: TEST_NOW,
            ids: 0,
        };
        let workspace = Self::workspace().id;
        world.projects.add(Project {
            id: Self::project(),
            workspace_id: workspace,
            name: "Slotwise".to_owned(),
            domain: "slotwise.example.com".to_owned(),
            market: "US".to_owned(),
            language: "en".to_owned(),
            created_at: TEST_NOW,
        });
        world.submissions.add_project(workspace, Self::project());
        world
    }

    /// Research that keeps what Pinler records for the project.
    fn research() -> FakeResearch {
        let empty = json!({
            "now": TEST_NOW.format(&Rfc3339).expect("a moment"),
            "projects": [{ "id": Self::project(), "workspace": Self::workspace().id }],
            "operations": [], "runs": [], "watches": [], "schedules": [], "actions": [],
            "briefs": [], "figures": {}, "estimates": {},
        });
        FakeResearch::from_file(&empty.to_string()).expect("the research")
    }

    pub(super) fn workspace() -> Workspace {
        let [acme, _] = two_workspaces();
        acme
    }

    pub(super) fn project() -> ProjectId {
        project_id(1)
    }

    /// The person whose installation this is.
    pub(super) fn owner() -> Principal {
        Principal {
            workspace: Self::workspace(),
            caller: Caller::LocalOwner,
        }
    }

    /// A transaction of the workspace, as another request would have one.
    pub(super) async fn txn(&self) -> TenantTxn {
        let scope = TenantScope::for_workspace(Self::workspace().id);
        self.app.tenant_txn(&scope).await.expect("a transaction")
    }

    /// The profile says that the product lives at this address.
    pub(super) fn live_at(&self, address: &str) {
        let mut profile = made_up_profile(Self::project());
        profile.name = "Slotwise".to_owned();
        profile.website_url = Some(address.to_owned());
        profile.repository_url = None;
        self.submissions.add_profile(Self::workspace().id, profile);
    }

    /// The project loses its product profile.
    pub(super) fn without_profile(&self) {
        let workspace = Self::workspace().id;
        self.submissions.add_project(workspace, Self::project());
    }

    /// A completed run of so many days ago, with its findings.
    pub(super) fn run(
        &mut self,
        capability: &str,
        input: Value,
        findings: Value,
        days_ago: i64,
    ) -> String {
        self.ids += 1;
        let id = RunId::from(CountedIds::nth(0xA000 + self.ids));
        let at = self.now - Duration::days(days_ago) + Duration::seconds(1);
        let at = at.format(&Rfc3339).expect("a moment");
        let mut run = json!({
            "id": id, "project": Self::project(), "provider": "stored-evidence",
            "capability": capability, "series": "d".repeat(64), "status": "completed",
            "recommendations": [], "created_at": at, "completed_at": at,
        });
        run["input"] = input;
        run["observations"] = findings;
        self.runs.push(run);
        id.uuid().to_string()
    }

    /// Answers to so many buyer questions cite this page.
    pub(super) fn cite(&mut self, url: &str, questions: u64) {
        self.ids += 1;
        let host = url::Url::parse(url).expect("an address");
        let host = host.host_str().expect("a host").to_owned();
        let page_id = ever_pinler_stable_json::sha256(&Value::from(url));
        self.cited.retain(|page| page["url"] != url);
        let at = self.now.format(&Rfc3339).expect("a moment");
        self.cited.push(json!({
            "page_id": page_id, "url": url, "site": host, "citations": questions,
            "question_count": questions, "questions": ["Which salon booking app is best?"],
            "engines": ["Recorded engine"], "owner": "other", "first_cited_at": at,
            "last_cited_at": at, "run": CountedIds::nth(0xA000 + self.ids), "observation": 1,
        }));
    }

    /// The module with everything beside it as it is now.
    pub(super) fn host(&self) -> TestHost {
        let data = json!({
            "now": self.now.format(&Rfc3339).expect("a moment"),
            "projects": [{
                "id": Self::project(), "workspace": Self::workspace().id,
                "domain": "slotwise.example.com"
            }],
            "runs": self.runs,
            "cited_pages": { (Self::project().uuid().to_string()): self.cited },
        });
        let data = FakeResearchData::from_file(&data.to_string()).expect("the research data");
        let host = TestHost::new(self.app.clone())
            .offer::<dyn Projects>(self.projects.clone())
            .offer::<dyn Submissions>(self.submissions.clone())
            .offer::<dyn Research>(Arc::new(self.research.clone()))
            .offer::<dyn ResearchData>(Arc::new(data))
            .outbound(self.sites.clone());
        let host = match &self.visibility {
            Some(known) => host.offer::<dyn Visibility>(Arc::new(known.clone())),
            None => host,
        };
        host.clock().advance(self.now - TEST_NOW);
        host
    }

    /// What the owner gets at an address behind the project.
    pub(super) async fn ask(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let path = format!("/v1/projects/{}/{path}", Self::project().uuid());
        send(&self.host(), &Self::owner(), method, &path, body).await
    }

    /// What an agent gets that works with the session of the owner, as the chat does.
    pub(super) async fn ask_as_agent(
        &self,
        method: Method,
        path: &str,
        body: Value,
    ) -> (StatusCode, Value) {
        let path = format!("/v1/projects/{}/{path}", Self::project().uuid());
        let mut request = request(method, &path, Some(body.to_string()));
        request.extensions_mut().insert(ThroughTool);
        let owner = Self::owner();
        let host = self.host();
        let answer = host.send(&MentionsModule, Some(&owner), request);
        read(answer.await).await
    }

    pub(super) async fn get(&self, path: &str) -> Value {
        let (status, answer) = self.ask(Method::GET, path, None).await;
        assert_eq!(status, StatusCode::OK, "{path}: {answer}");
        answer
    }

    pub(super) async fn post(&self, path: &str, body: Value) -> Value {
        let (status, answer) = self.ask(Method::POST, path, Some(body)).await;
        assert_eq!(status, StatusCode::OK, "{path}: {answer}");
        answer
    }

    pub(super) async fn put(&self, path: &str, body: Value) -> Value {
        let (status, answer) = self.ask(Method::PUT, path, Some(body)).await;
        assert_eq!(status, StatusCode::OK, "{path}: {answer}");
        answer
    }

    /// The status and the sentence of a refusal.
    pub(super) async fn refused(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> (u16, String) {
        let (status, answer) = self.ask(method, path, body).await;
        let sentence = answer["message"].as_str().unwrap_or_default();
        (status.as_u16(), sentence.to_owned())
    }

    pub(super) async fn competitors(&self, revision: i32, sites: &[&str]) {
        let list = json!({ "revision": revision, "questions": [], "competitors": sites });
        self.put("buyer-questions", list).await;
    }

    /// The prospect at this address, which has to be there.
    pub(super) async fn prospect(&self, address: &str) -> Value {
        let list = self.get("prospects?limit=200").await;
        let prospects = list["prospects"].as_array().expect("a list");
        let found = prospects.iter().find(|one| one["address"] == address);
        let found = found.cloned();
        found.unwrap_or_else(|| panic!("{address} is not a prospect: {list}"))
    }

    /// A page found in a ranked list, in this state, with its id.
    pub(super) async fn page(&mut self, address: &str, state: ProspectState) -> String {
        self.ids += 1;
        let id = CountedIds::nth(0xB000 + self.ids);
        let host = url::Url::parse(address).expect("an address");
        let reason = Found {
            kind: ReasonKind::RankingList,
            detail: "Ranks 2 for \"salon booking app\"".to_owned(),
            run_id: None,
            observation: None,
            subject: None,
        };
        let row = prospect::ActiveModel {
            id: Set(id),
            workspace_id: Set(Self::workspace().id.uuid()),
            project_id: Set(Self::project().uuid()),
            address: Set(address.to_owned()),
            address_key: Set(address_key(address)),
            host: Set(host.host_str().expect("a host").to_owned()),
            title: Set(Some("The 9 best salon booking apps".to_owned())),
            state: Set(state),
            skip_reason: Set(None),
            reasons: Set(Reasons(vec![reason])),
            reason_kinds: Set(vec!["ranking-list".to_owned()]),
            reason_count: Set(1),
            reading: Set(None),
            contacts: Set(None),
            contacts_state: Set(None),
            contacts_checked_at: Set(None),
            created_at: Set(self.now),
            updated_at: Set(self.now),
        };
        let txn = self.txn().await;
        let added = prospect::Entity::insert(row).exec(txn.conn()).await;
        added.expect("the prospect");
        txn.commit().await.expect("it stays");
        id.to_string()
    }

    /// Puts a prospect into a state, past the rules of the operations.
    pub(super) async fn put_into(&self, prospect: &str, state: ProspectState) {
        let row = prospect::ActiveModel {
            id: Set(prospect.parse().expect("its id")),
            state: Set(state),
            ..Default::default()
        };
        let txn = self.txn().await;
        let own = prospect::Column::WorkspaceId.eq(txn.scope().workspace().uuid());
        let change = prospect::Entity::update(row).validate().expect("its key");
        let changed = change.filter(own).exec(txn.conn()).await;
        changed.expect("the prospect");
        txn.commit().await.expect("it stays");
    }

    pub(super) async fn check(&self, prospect: &Value) -> Value {
        let id = prospect["id"].as_str().expect("its id");
        self.post(&format!("prospects/{id}/check"), json!({})).await
    }

    /// Asks for a change of a prospect.
    pub(super) async fn change(&self, prospect: &Value, change: Value) -> (StatusCode, Value) {
        let id = prospect["id"].as_str().expect("its id");
        let path = format!("prospects/{id}");
        self.ask(Method::PATCH, &path, Some(change)).await
    }

    /// The sentence that refuses a change of a prospect.
    pub(super) async fn refuses(&self, prospect: &Value, change: Value) -> String {
        let (status, answer) = self.change(prospect, change).await;
        assert_eq!(status, StatusCode::CONFLICT, "{answer}");
        answer["message"].as_str().expect("a sentence").to_owned()
    }
}
