// SPDX-License-Identifier: Apache-2.0
//! A running host with the module, invented projects and rules beside it, and a made-up site to crawl.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex, PoisonError};

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::request::Parts;
use axum::http::{Request, StatusCode, header};
use ever_pinler_audit_rule_api::{
    AuditRules, Found, Group, PageCheck, Reach, Rule, RuleBook, Severity, SiteCheck,
};
use ever_pinler_auth::{CredentialProvider, Grants, Guard, GuardParts};
use ever_pinler_core::access::CredentialNeed;
use ever_pinler_core::async_trait;
use ever_pinler_core::clock::{FixedClock, SystemClock};
use ever_pinler_core::contract::{Answer, Call, Nothing};
use ever_pinler_core::env::Env;
use ever_pinler_core::id::{KeyId, PersonId, SystemIds, WorkspaceId};
use ever_pinler_core::name::{ModuleId, PluginId, ScopeName};
use ever_pinler_core::principal::{Caller, Person, Principal, Role as PersonRole};
use ever_pinler_core::problem::Problem;
use ever_pinler_db::MigrationSet;
use ever_pinler_db::testing::{Role, TestDatabase};
use ever_pinler_events::{AuditTable, EventTable};
use ever_pinler_http::{Operations, OtherOrigins, RateLimits};
use ever_pinler_jobs::{JobTable, Worker, WorkerSettings};
use ever_pinler_metrics::NoMetrics;
use ever_pinler_mod_audits::AuditsModule;
use ever_pinler_module_api::{Module, ModuleContext, ServiceRegistrar};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::outbound::{
    BodyReader, HttpRequest, HttpStream, Outbound, OutboundError, Reason,
};
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use ever_pinler_plugin_api::wire::NoWires;
use ever_pinler_plugin_host::{Host, HostParts, Installation, PartTable, Registry, WorkspaceList};
use ever_pinler_projects_api::testing::FakeProjects;
use ever_pinler_projects_api::{Project, ProjectId, Projects};
use ever_pinler_test_utils::{TEST_NOW, test_clock, two_workspaces};
use ever_pinler_vault::MasterKeyVault;
use sea_orm::ConnectionTrait;
use sea_orm::sea_query::{Alias, Expr, Func, Query};
use serde_json::Value;
use tower::ServiceExt as _;
use uuid::Uuid;

const VERSION: Version = Version::new(0, 1, 0);
const AUDITS: ModuleId = ModuleId::from_static("audits");
/// The project of `acme`, on the made-up site.
pub const PROJECT: Uuid = Uuid::from_u128(0x5409);
/// A project of `acme` on another site.
pub const OTHER_PROJECT: Uuid = Uuid::from_u128(0x5410);

/// A made-up site: paths and their pages. A test changes it between two crawls.
#[derive(Clone, Default)]
pub struct Site {
    pages: Arc<Mutex<HashMap<String, (u16, String)>>>,
    asked: Arc<Mutex<Vec<(String, String)>>>,
}

fn html(title: Option<&str>, words: &str, links: &[&str]) -> String {
    let title = title.map_or_else(String::new, |title| format!("<title>{title}</title>"));
    let mut anchors = String::new();
    for link in links {
        anchors.push_str("<a href=\"");
        anchors.push_str(link);
        anchors.push_str("\">page</a>");
    }
    format!(
        "<!doctype html><html lang=\"en\"><head>{title}</head><body><h1>Shop</h1><p>{words}</p><nav>{anchors}</nav></body></html>"
    )
}

impl Site {
    /// A shop with two pages of the same title, a page without one, a broken link, a page the rules keep crawlers
    /// out of, and a page only the sitemap names.
    pub fn shop() -> Self {
        let site = Self::default();
        let robots = "User-agent: *\nDisallow: /private\nSitemap: https://shop.test/sitemap.xml\n";
        site.set("/robots.txt", 200, robots);
        let sitemap = "<?xml version=\"1.0\"?><urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\"><url><loc>https://shop.test/</loc></url><url><loc>https://shop.test/orphan</loc></url></urlset>";
        site.set("/sitemap.xml", 200, sitemap);
        site.set(
            "/",
            200,
            &html(
                Some("Shop"),
                "Boots and coats.",
                &["/boots", "/coats", "/plain", "/private"],
            ),
        );
        site.set(
            "/boots",
            200,
            &html(Some("Winter boots"), "Warm boots.", &["/", "/coats"]),
        );
        site.set(
            "/coats",
            200,
            &html(Some("Winter boots"), "Warm coats.", &["/", "/gone"]),
        );
        site.set("/plain", 200, &html(None, "No title here.", &["/"]));
        site.set(
            "/orphan",
            200,
            &html(Some("Orphan"), "Nobody links here.", &[]),
        );
        site
    }

    pub fn set(&self, path: &str, status: u16, body: &str) {
        let mut pages = self.pages.lock().unwrap_or_else(PoisonError::into_inner);
        pages.insert(path.to_owned(), (status, body.to_owned()));
    }

    /// Gives `/plain` a title.
    pub fn fix_plain(&self) {
        self.set(
            "/plain",
            200,
            &html(Some("Plain coats"), "No title here.", &["/"]),
        );
    }

    /// The addresses asked so far, with the user agent each was asked with.
    pub fn asked(&self) -> Vec<(String, String)> {
        self.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

struct Bytes(Option<Vec<u8>>);

#[async_trait]
impl BodyReader for Bytes {
    async fn next(&mut self) -> Result<Option<Vec<u8>>, OutboundError> {
        Ok(self.0.take())
    }
}

#[async_trait]
impl Outbound for Site {
    async fn open(&self, request: HttpRequest) -> Result<HttpStream, OutboundError> {
        let url = request.url.clone();
        let agent = request
            .headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("user-agent"));
        let agent = agent.map_or_else(String::new, |(_, value)| value.clone());
        self.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((url.to_string(), agent));
        if url.host_str() != Some("shop.test") {
            return Err(OutboundError::new(Reason::NameNotFound, "no such name"));
        }
        let pages = self.pages.lock().unwrap_or_else(PoisonError::into_inner);
        let (status, body) = pages
            .get(url.path())
            .cloned()
            .unwrap_or((404, html(Some("Not found"), "Nothing.", &[])));
        let kind = if url.path() == "/sitemap.xml" {
            "application/xml"
        } else if url.path() == "/robots.txt" {
            "text/plain"
        } else {
            "text/html; charset=utf-8"
        };
        Ok(HttpStream {
            status,
            url,
            headers: vec![("content-type".to_owned(), kind.to_owned())],
            body: Box::new(Bytes(Some(body.into_bytes()))),
        })
    }

    async fn text_records(&self, _: &str) -> Result<Vec<String>, OutboundError> {
        Ok(Vec::new())
    }
}

/// Rules of a made-up plugin: a page without a title, and pages with the same title.
struct ExampleRules;

fn rule(id: &str, severity: Severity, reach: Reach) -> Rule {
    Rule {
        id: id.to_owned(),
        group: Group::Titles,
        severity,
        reach,
        title: format!("The rule {id}."),
        why: "Search engines show the title.".to_owned(),
        fix: "Write one title for each page.".to_owned(),
    }
}

#[async_trait]
impl AuditRules for ExampleRules {
    async fn describe(&self, _: &Call, _: Nothing) -> Answer<RuleBook> {
        Ok(RuleBook {
            rules: vec![
                rule("title-missing", Severity::Error, Reach::Page),
                rule("title-duplicate", Severity::Warning, Reach::Site),
            ],
        })
    }

    async fn check_page(&self, _: &Call, check: PageCheck) -> Answer<Found> {
        let page = check.page;
        let document = page.document.as_ref();
        let missing = document.is_some_and(|document| document.titles.is_empty());
        let rule = rule("title-missing", Severity::Error, Reach::Page);
        let issues = missing.then(|| rule.issue(&page.address, "No title element."));
        Ok(Found {
            issues: issues.into_iter().collect(),
        })
    }

    async fn check_site(&self, _: &Call, check: SiteCheck) -> Answer<Found> {
        let mut by_title: HashMap<&str, Vec<&url::Url>> = HashMap::new();
        for page in &check.pages {
            if let Some(title) = &page.title {
                by_title
                    .entry(title.as_str())
                    .or_default()
                    .push(&page.address);
            }
        }
        let rule = rule("title-duplicate", Severity::Warning, Reach::Site);
        let mut issues = Vec::new();
        for pages in by_title.values().filter(|pages| pages.len() > 1) {
            for page in pages {
                issues.push(rule.issue(page, "Another page has this title."));
            }
        }
        Ok(Found { issues })
    }
}

struct RulesPlugin;

#[async_trait]
impl Plugin for RulesPlugin {
    fn manifest(&self) -> Manifest {
        let id = PluginId::from_static("example.rules");
        Manifest::plugin(id, "Example rules", "Checks titles.", VERSION)
            .provides::<dyn AuditRules>()
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn AuditRules>(|_| Ok(Arc::new(ExampleRules)));
    }
}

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

fn projects() -> FakeProjects {
    let projects = FakeProjects::default();
    let [acme, _] = two_workspaces();
    let project = |id: Uuid, domain: &str| Project {
        id: ProjectId(id),
        workspace_id: acme.id,
        name: domain.to_owned(),
        domain: domain.to_owned(),
        market: "US".to_owned(),
        language: "en".to_owned(),
        created_at: TEST_NOW,
    };
    projects.add(project(PROJECT, "shop.test"));
    projects.add(project(OTHER_PROJECT, "other.test"));
    for world in OLD_WORLDS {
        let world: Value = serde_json::from_str(world).expect("a world");
        for old in world["projects"].as_array().expect("projects") {
            let workspace = usize::from(old["tenant"] != "alpha");
            let id = old["id"].as_str().expect("an id").parse().expect("an id");
            let domain = old["domain"].as_str().expect("a domain");
            let mut made = project(id, domain);
            made.workspace_id = two_workspaces()[workspace].id;
            projects.add(made);
        }
    }
    projects
}

/// The projects of the old audit history, of `alpha` (here `acme`) and `beta` (here `birch`).
const OLD_WORLDS: [&str; 3] = [
    include_str!("../../../../../tests/golden/audits/routes-world.json"),
    include_str!("../../../../../tests/golden/audits/archives-old-audit-history.json"),
    include_str!("../../../../../tests/golden/audits/archives-old-audit-campaign.json"),
];

fn registry() -> Registry {
    Registry::default()
        .module(AuditsModule)
        .module(ProjectsStandIn(projects()))
        .plugin(RulesPlugin)
}

/// Reads who calls from the request: the kind of caller and the name of the workspace.
struct Names;

#[async_trait]
impl CredentialProvider for Names {
    async fn resolve(
        &self,
        parts: &Parts,
        _: &CredentialNeed,
    ) -> Result<Option<Principal>, Problem> {
        let sent = parts.headers.get("authorization");
        let Some(sent) = sent.and_then(|sent| sent.to_str().ok()) else {
            return Ok(None);
        };
        let (kind, workspace) = sent.split_once(' ').expect("a kind and a workspace");
        Ok(Some(caller(kind, workspace)))
    }
}

fn caller(kind: &str, workspace: &str) -> Principal {
    let mut workspaces = two_workspaces().into_iter();
    let workspace = workspaces
        .find(|one| one.name.as_str() == workspace)
        .expect("a workspace");
    let person = Person {
        id: PersonId(Uuid::from_u128(5)),
        own_workspace: workspace.id,
        role: PersonRole::Owner,
    };
    let caller = match kind {
        "owner" => Caller::Account(person),
        "key" => Caller::IntegrationKey {
            id: KeyId(Uuid::from_u128(6)),
            scopes: BTreeSet::from([ScopeName::from_static("read")]),
        },
        "demo" => Caller::DemoRole {
            id: "founder".to_owned(),
        },
        other => panic!("no caller {other}"),
    };
    Principal { workspace, caller }
}

pub struct Running {
    pub database: TestDatabase,
    pub site: Site,
    host: Arc<Host>,
    clock: Arc<FixedClock>,
    app: Router,
    worker: Worker,
}

fn tables() -> Vec<MigrationSet> {
    vec![
        ever_pinler_plugin_host::migration_set(),
        ever_pinler_jobs::migration_set(),
        ever_pinler_events::migration_set(),
        AuditsModule.migrations().expect("the tables"),
    ]
}

pub async fn start() -> Running {
    let database = TestDatabase::migrated(tables()).await;
    let db = database.app_as(Role::Runtime).await;
    let clock = Arc::new(test_clock());
    let queue = JobTable::new(db.clone(), clock.clone(), Arc::new(SystemIds));
    let site = Site::shop();
    let host = Arc::new(host(&db, &clock, &queue, &site));
    let cx = host.context(&AUDITS).expect("the module runs").clone();
    Running {
        app: app(&cx, &host),
        worker: worker(&cx, &host, queue),
        database,
        site,
        host,
        clock,
    }
}

fn host(db: &ever_pinler_db::Db, clock: &Arc<FixedClock>, queue: &JobTable, site: &Site) -> Host {
    let variables = [("PINLER_CREDENTIALS_SECRET", "7a".repeat(32))];
    let variables = variables.map(|(name, value)| (name.to_owned(), value));
    let env: Env<HashMap<String, String>> = Env::from_source(variables.into());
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
        outbound: Arc::new(site.clone()),
        wires: Arc::new(NoWires),
        metrics: Arc::new(NoMetrics),
        workspaces: Arc::new(WorkspaceList::new(
            db.clone(),
            clock.clone(),
            Arc::new(SystemIds),
        )),
        records: Arc::new(PartTable::new(db.clone())),
    };
    let installation = Installation::of(&registry(), &env, &VERSION).expect("an installation");
    Host::start(installation, &parts).expect("a host")
}

fn app(cx: &ModuleContext, host: &Arc<Host>) -> Router {
    let (router, document, problems) = AuditsModule.router().into_parts();
    assert_eq!(problems, Vec::<String>::new());
    let guard = Guard::new(GuardParts {
        provider: Arc::new(Names),
        grants: Grants::default(),
        switches: host.clone(),
        limits: RateLimits::new(HashMap::new(), Arc::new(SystemClock)),
        origins: OtherOrigins::default(),
        demo: false,
        body_bytes: 100_000,
    });
    let operations = Operations::of(&document, Some(&AUDITS));
    guard.around(router.with_state(cx.clone()), operations)
}

fn worker(cx: &ModuleContext, host: &Arc<Host>, queue: JobTable) -> Worker {
    let worker = Worker::new(queue, host.clone(), WorkerSettings::default());
    worker.with(&AUDITS, cx, AuditsModule.jobs(), AuditsModule.tasks())
}

impl Running {
    /// Sends a request as `caller`, a kind and a workspace such as `owner acme`, and gives the status and the answer.
    pub async fn send(
        &self,
        caller: &str,
        request: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let (method, path) = request.split_once(' ').expect("a method and a path");
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::AUTHORIZATION, caller);
        let request = request.header(header::CONTENT_TYPE, "application/json");
        let body = body.map_or_else(Body::empty, |body| Body::from(body.to_string()));
        let answer = self
            .app
            .clone()
            .oneshot(request.body(body).expect("a request"))
            .await
            .expect("an answer");
        let status = answer.status();
        let bytes = to_bytes(answer.into_body(), 10_000_000)
            .await
            .expect("a body");
        let read = serde_json::from_slice(&bytes).expect("an answer in JSON");
        (status, read)
    }

    /// The answer of a request that must work.
    pub async fn done(&self, caller: &str, request: &str, body: Option<Value>) -> Value {
        let (status, answer) = self.send(caller, request, body).await;
        assert!(status.is_success(), "{request}: {status} {answer}");
        answer
    }

    /// Runs the jobs that are due until none is left, and gives the number of attempts.
    pub async fn work(&self) -> usize {
        let mut attempts = 0;
        loop {
            let ran = self.worker.run_due_jobs().await.expect("the jobs");
            if ran == 0 {
                return attempts;
            }
            attempts += ran;
        }
    }

    /// Moves the time of the host on.
    pub fn later(&self, by: time::Duration) {
        self.clock.advance(by);
    }

    pub fn context(&self) -> &ModuleContext {
        self.host.context(&AUDITS).expect("the module runs")
    }

    /// Every row of a table as JSON, in the order of a column.
    pub async fn rows(&self, table: &str, order: &str) -> Vec<Value> {
        let owner = self.database.owner().await;
        let txn = owner.txn().await.expect("a transaction");
        let row = Func::cust("to_jsonb").arg(Expr::col(Alias::new("one")));
        let ask = Query::select()
            .expr_as(row, Alias::new("row"))
            .from_as(Alias::new(table.to_owned()), Alias::new("one"))
            .order_by(Alias::new(order.to_owned()), sea_orm::Order::Asc)
            .to_owned();
        let rows = txn.conn().query_all(&ask).await.expect("rows");
        rows.iter()
            .map(|row| row.try_get("", "row").expect("a row"))
            .collect()
    }
}

/// The workspace of `acme`.
pub fn acme() -> WorkspaceId {
    two_workspaces()[0].id
}
