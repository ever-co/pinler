// SPDX-License-Identifier: Apache-2.0
//! A running host with the module, and stand-ins of the projects and of the research data beside it.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::request::Parts;
use axum::http::{HeaderValue, Request, StatusCode, header};
use ever_pinler_audits_api::AuditHistory;
use ever_pinler_audits_api::testing::FakeAuditHistory;
use ever_pinler_auth::{CredentialProvider, Grants, Guard, GuardParts};
use ever_pinler_core::access::CredentialNeed;
use ever_pinler_core::async_trait;
use ever_pinler_core::clock::{FixedClock, SystemClock};
use ever_pinler_core::env::Env;
use ever_pinler_core::id::{PersonId, SystemIds};
use ever_pinler_core::name::{LinkKind, ModuleId, WorkspaceName};
use ever_pinler_core::principal::{Caller, Person, Principal, Role, Workspace, WorkspaceKind};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::MigrationSet;
use ever_pinler_db::testing::{NamedWorkspaces, TestDatabase};
use ever_pinler_events::{AuditTable, EventTable};
use ever_pinler_http::{AppAddress, FromBrowser, Operations, OtherOrigins, RateLimits};
use ever_pinler_jobs::JobTable;
use ever_pinler_metrics::NoMetrics;
use ever_pinler_mod_reports::ReportsModule;
use ever_pinler_module_api::{Module, ServiceRegistrar};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::outbound::{HttpRequest, HttpStream, Outbound, OutboundError, Reason};
use ever_pinler_plugin_api::wire::NoWires;
use ever_pinler_plugin_host::{Host, HostParts, Installation, PartTable, Registry, WorkspaceList};
use ever_pinler_projects_api::Projects;
use ever_pinler_projects_api::testing::FakeProjects;
use ever_pinler_public_links_api::{LinkAsked, LinkValue, PublicLinks};
use ever_pinler_reports_api::Reports;
use ever_pinler_research_data_api::ResearchData;
use ever_pinler_research_data_api::testing::FakeResearchData;
use ever_pinler_test_utils::{operator_of, test_clock, two_workspaces};
use ever_pinler_vault::MasterKeyVault;
use serde_json::Value;
use tower::ServiceExt as _;
use uuid::Uuid;

use crate::world;

const VERSION: Version = Version::new(0, 1, 0);
const REPORTS: ModuleId = ModuleId::from_static("reports");

/// The module `projects`, as its contract and fake show it.
struct ProjectsStandIn(FakeProjects);

impl Module for ProjectsStandIn {
    fn id(&self) -> ModuleId {
        ModuleId::from_static("projects")
    }

    fn manifest(&self) -> Manifest {
        let id = ModuleId::from_static("projects");
        Manifest::module(id, "Projects", "The sites.", VERSION)
            .always_on()
            .provides::<dyn Projects>()
    }

    fn services(&self, registrar: &mut ServiceRegistrar) {
        let projects = self.0.clone();
        registrar.provide::<dyn Projects>(move |_| Arc::new(projects.clone()));
    }
}

/// The module `research`, as the contract of its data and its fake show it.
struct ResearchStandIn(FakeResearchData);

impl Module for ResearchStandIn {
    fn id(&self) -> ModuleId {
        ModuleId::from_static("research")
    }

    fn manifest(&self) -> Manifest {
        let id = ModuleId::from_static("research");
        Manifest::module(id, "Research", "The stored answers.", VERSION)
            .always_on()
            .provides::<dyn ResearchData>()
    }

    fn services(&self, registrar: &mut ServiceRegistrar) {
        let research = self.0.clone();
        registrar.provide::<dyn ResearchData>(move |_| Arc::new(research.clone()));
    }
}

/// The module `audits`, as the contract of its history and its fake show it.
struct AuditsStandIn(FakeAuditHistory);

impl Module for AuditsStandIn {
    fn id(&self) -> ModuleId {
        ModuleId::from_static("audits")
    }

    fn manifest(&self) -> Manifest {
        let id = ModuleId::from_static("audits");
        Manifest::module(id, "Site audit", "The audits.", VERSION)
            .always_on()
            .provides::<dyn AuditHistory>()
    }

    fn services(&self, registrar: &mut ServiceRegistrar) {
        let audits = self.0.clone();
        registrar.provide::<dyn AuditHistory>(move |_| Arc::new(audits.clone()));
    }
}

/// The workspaces the tests made, by the name their operators send.
type Made = Arc<Mutex<HashMap<String, Workspace>>>;

/// The operator key of the workspace the request names: `alpha` is `acme`, `beta` is `birch`, and a workspace a test
/// made has its own name. The link of a route is opened by the module.
struct Operators {
    made: Made,
    host: Arc<Host>,
}

impl Operators {
    /// Who a link lets in, as the guard of the server asks.
    async fn holder(&self, kind: &LinkKind, sent: &str) -> Result<Principal, Problem> {
        let offered = self.host.contributions::<dyn PublicLinks>();
        let (_, links) = offered.first().expect("the links of the module");
        let cx = self.host.context(&REPORTS).expect("the module runs");
        let asked = LinkAsked {
            kind: kind.clone(),
            value: LinkValue::new(sent.strip_prefix("Bearer ").unwrap_or_default()),
        };
        let opened = links.open(&cx.installation_call(), asked).await;
        let opened = opened.expect("an answer")?;
        Ok(Principal {
            workspace: opened.workspace,
            caller: Caller::PublicLink {
                kind: kind.clone(),
                record: opened.record,
            },
        })
    }
}

#[async_trait]
impl CredentialProvider for Operators {
    async fn resolve(
        &self,
        parts: &Parts,
        need: &CredentialNeed,
    ) -> Result<Option<Principal>, Problem> {
        let sent = parts.headers.get(header::AUTHORIZATION);
        let sent = sent.and_then(|sent| sent.to_str().ok());
        if let CredentialNeed::PublicLink(kind) = need {
            let holder = self.holder(kind, sent.unwrap_or_default());
            return holder.await.map(Some);
        }
        let Some(tenant) = sent.filter(|sent| !sent.starts_with("Bearer ")) else {
            return Ok(None);
        };
        let visited = tenant.strip_prefix(VISITOR_OF);
        let tenant = visited.unwrap_or(tenant);
        let made = self
            .made
            .lock()
            .expect("the workspaces")
            .get(tenant)
            .cloned();
        let workspace = made.unwrap_or_else(|| {
            let [acme, birch] = two_workspaces();
            if world::workspace_of(tenant) == 0 {
                acme
            } else {
                birch
            }
        });
        let mut caller = operator_of(&workspace);
        if visited.is_some() {
            caller.caller = Caller::Visitor {
                person: Person {
                    id: PersonId(Uuid::from_u128(9)),
                    own_workspace: workspace.id,
                    role: Role::Owner,
                },
                expires_at: None,
            };
        }
        Ok(Some(caller))
    }
}

/// What stands before the name of a workspace to visit it without an account.
pub const VISITOR_OF: &str = "visitor of ";

/// The ends of the addresses where a person says yes: a client shares with a report, and an agency makes a link to one.
const OF_A_PERSON: [&str; 2] = ["/agency-approvals", "/share"];

/// The same request from a page of the app that somebody opened with the key of the operator.
fn at_a_page(request: Request<Body>) -> Request<Body> {
    let (mut parts, body) = request.into_parts();
    let own = [
        (header::HOST, "app.example.com"),
        (header::ORIGIN, "https://app.example.com"),
    ];
    let own = own.map(|(name, value)| (name, HeaderValue::from_static(value)));
    parts.headers.extend(own);
    let key = parts.headers.get(header::AUTHORIZATION).cloned();
    FromBrowser::mark(&mut parts, &AppAddress::default());
    // The operators of these tests read the workspace here, and a page sends no such header.
    if let Some(key) = key {
        parts.headers.insert(header::AUTHORIZATION, key);
    }
    Request::from_parts(parts, body)
}

/// No site is reached.
struct Nowhere;

#[async_trait]
impl Outbound for Nowhere {
    async fn open(&self, _: HttpRequest) -> Result<HttpStream, OutboundError> {
        Err(OutboundError::new(
            Reason::NameNotFound,
            "no site in these tests",
        ))
    }

    async fn text_records(&self, _: &str) -> Result<Vec<String>, OutboundError> {
        Ok(Vec::new())
    }
}

/// An answer of a route.
pub struct Answer {
    pub status: StatusCode,
    pub cache: Option<String>,
    pub body: Value,
}

pub struct Running {
    pub projects: FakeProjects,
    pub audits: FakeAuditHistory,
    pub clock: Arc<FixedClock>,
    host: Arc<Host>,
    app: Router,
    made: Made,
    database: TestDatabase,
    _statements: NamedWorkspaces,
    _folder: tempfile::TempDir,
}

fn tables() -> Vec<MigrationSet> {
    vec![
        ever_pinler_plugin_host::migration_set(),
        ever_pinler_jobs::migration_set(),
        ever_pinler_events::migration_set(),
        ReportsModule.migrations().expect("the table"),
    ]
}

/// A host whose installation has these files of definitions, given as names and texts, in this order.
pub async fn start(definitions: &[(&str, &str)]) -> Running {
    let folder = tempfile::tempdir().expect("a folder");
    let mut names = Vec::new();
    for (name, text) in definitions {
        let path = folder.path().join(name);
        std::fs::write(&path, text).expect("a file of definitions");
        names.push(path.to_string_lossy().into_owned());
    }
    let mut variables = HashMap::from([("PINLER_CREDENTIALS_SECRET".to_owned(), "7a".repeat(32))]);
    if !names.is_empty() {
        variables.insert("PINLER_REPORT_DEFINITIONS".to_owned(), names.join(","));
    }
    let env: Env<HashMap<String, String>> = Env::from_source(variables);
    let database = TestDatabase::migrated(tables()).await;
    let (db, statements) = database.app_naming_workspaces().await;
    let clock = Arc::new(test_clock());
    let queue = JobTable::new(db.clone(), clock.clone(), Arc::new(SystemIds));
    let sealing = env.declared(&MasterKeyVault::variables());
    let vault = MasterKeyVault::read(&sealing.expect("its variables")).expect("a key");
    let parts = HostParts {
        db: db.clone(),
        clock: clock.clone(),
        ids: Arc::new(SystemIds),
        public_url: None,
        jobs: Arc::new(queue.clone()),
        outbox: Arc::new(EventTable::new(Arc::new(queue.clone()))),
        audit: Arc::new(AuditTable::new(clock.clone(), Arc::new(SystemIds))),
        vault: Arc::new(vault),
        outbound: Arc::new(Nowhere),
        wires: Arc::new(NoWires),
        metrics: Arc::new(NoMetrics),
        workspaces: Arc::new(WorkspaceList::new(
            db.clone(),
            clock.clone(),
            Arc::new(SystemIds),
        )),
        records: Arc::new(PartTable::new(db)),
    };
    let projects = world::projects();
    let audits = FakeAuditHistory::new();
    let registry = Registry::default()
        .module(ReportsModule)
        .module(ProjectsStandIn(projects.clone()))
        .module(ResearchStandIn(world::research()))
        .module(AuditsStandIn(audits.clone()));
    let installation = Installation::of(&registry, &env, &VERSION).expect("an installation");
    let host = Arc::new(Host::start(installation, &parts).expect("a host"));
    let made = Made::default();
    let app = app(&host, made.clone());
    Running {
        projects,
        audits,
        clock,
        host,
        app,
        made,
        database,
        _statements: statements,
        _folder: folder,
    }
}

fn app(host: &Arc<Host>, made: Made) -> Router {
    let cx = host.context(&REPORTS).expect("the module runs").clone();
    let (router, document, problems) = ReportsModule.router().into_parts();
    assert_eq!(problems, Vec::<String>::new());
    let guard = Guard::new(GuardParts {
        provider: Arc::new(Operators {
            made,
            host: host.clone(),
        }),
        grants: Grants::default(),
        switches: host.clone(),
        limits: RateLimits::new(HashMap::new(), Arc::new(SystemClock)),
        origins: OtherOrigins::default(),
        demo: false,
        body_bytes: 100_000,
    });
    let operations = Operations::of(&document, Some(&REPORTS));
    guard.around(router.with_state(cx), operations)
}

fn asked(
    tenant: &str,
    method: &str,
    path: &str,
    body: Option<String>,
    key: Option<&str>,
) -> Request<Body> {
    let mut request = Request::builder()
        .method(method)
        .uri(path)
        .header(header::AUTHORIZATION, tenant)
        .header(header::CONTENT_TYPE, "application/json");
    if let Some(key) = key {
        request = request.header("idempotency-key", key);
    }
    let body = body.map_or_else(Body::empty, Body::from);
    request.body(body).expect("a request")
}

impl Running {
    /// Asks a route as the operator of a tenant, or as nobody.
    pub async fn get(&self, tenant: Option<&str>, path: &str) -> Answer {
        let mut request = Request::builder().method("GET").uri(path);
        if let Some(tenant) = tenant {
            request = request.header(header::AUTHORIZATION, tenant);
        }
        self.answer(request.body(Body::empty()).expect("a request"))
            .await
    }

    /// Sends a request with a body as the operator of a tenant, with a request key when there is one. What only a person
    /// says comes from a page of the app.
    pub async fn send(
        &self,
        tenant: &str,
        method: &str,
        path: &str,
        body: Option<String>,
        key: Option<&str>,
    ) -> Answer {
        let request = asked(tenant, method, path, body, key);
        let is_a_yes = method == "POST" && OF_A_PERSON.iter().any(|end| path.ends_with(end));
        let request = if is_a_yes {
            at_a_page(request)
        } else {
            request
        };
        self.answer(request).await
    }

    /// Posts a body as a program that holds the key of the operator of a tenant.
    pub async fn post_as_program(&self, tenant: &str, path: &str, body: &Value) -> Answer {
        let request = asked(tenant, "POST", path, Some(body.to_string()), None);
        self.answer(request).await
    }

    async fn answer(&self, request: Request<Body>) -> Answer {
        let answer = self.app.clone().oneshot(request).await;
        let answer = answer.expect("an answer");
        let status = answer.status();
        let cache = answer.headers().get(header::CACHE_CONTROL);
        let cache = cache.map(|value| value.to_str().expect("a header").to_owned());
        let bytes = to_bytes(answer.into_body(), 10_000_000)
            .await
            .expect("a body");
        let body = serde_json::from_slice(&bytes).expect("an answer in JSON");
        Answer {
            status,
            cache,
            body,
        }
    }

    /// The workspace of this name. Its operator sends the name.
    pub async fn workspace(&self, name: WorkspaceName) -> Workspace {
        let cx = self.host.context(&REPORTS).expect("the module runs");
        let made = cx.workspaces().ensure(&name, WorkspaceKind::Operator);
        let made = made.await.expect("a workspace");
        let mut all = self.made.lock().expect("the workspaces");
        all.insert(name.as_str().to_owned(), made.clone());
        made
    }

    /// Gives what the module keeps of a workspace to another, as the server does when a visitor signs in.
    pub async fn relocate(&self, from: &Workspace, to: &Workspace) {
        let cx = self.host.context(&REPORTS).expect("the module runs");
        let plan = ReportsModule.data_plan().expect("a plan");
        let txn = self.database.owner().await.txn().await;
        let txn = txn.expect("a transaction");
        let moved = plan.relocate(cx, &txn, from.id, to.id).await;
        moved.expect("moved");
        txn.commit().await.expect("kept");
    }

    /// Erases what the module keeps of a workspace.
    pub async fn erase(&self, workspace: &Workspace) {
        let cx = self.host.context(&REPORTS).expect("the module runs");
        let plan = ReportsModule.data_plan().expect("a plan");
        let txn = self.database.owner().await.txn().await;
        let txn = txn.expect("a transaction");
        plan.erase(cx, &txn, workspace.id).await.expect("erased");
        txn.commit().await.expect("kept");
    }

    /// The service the module offers other modules, as one of them gets it.
    pub async fn reports(&self) -> Arc<dyn Reports> {
        let cx = self.host.context(&REPORTS).expect("the module runs");
        let scope = TenantScope::for_workspace(two_workspaces()[0].id);
        cx.service::<dyn Reports>(&scope)
            .await
            .expect("the service")
    }
}
