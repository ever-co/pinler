// SPDX-License-Identifier: Apache-2.0
//! A running host with the module, a few invented parts beside it, and callers of every kind.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::request::Parts;
use axum::http::{Request, StatusCode, header};
use ever_pinler_auth::{CredentialProvider, Grants, Guard, GuardParts};
use ever_pinler_core::access::CredentialNeed;
use ever_pinler_core::clock::{Clock, FixedClock, SystemClock};
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_core::env::Env;
use ever_pinler_core::id::{KeyId, PersonId, SystemIds};
use ever_pinler_core::name::{LinkKind, ModuleId, PluginId, ScopeName};
use ever_pinler_core::principal::{Caller, Person, Principal, Role as PersonRole};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::{async_trait, contract};
use ever_pinler_db::testing::{Role, TestDatabase};
use ever_pinler_db::{Db, MigrationSet};
use ever_pinler_events::{AuditTable, EventTable};
use ever_pinler_http::{AppAddress, FromBrowser, Operations, OtherOrigins, RateLimits};
use ever_pinler_jobs::{JobTable, Worker, WorkerSettings};
use ever_pinler_metrics::NoMetrics;
use ever_pinler_mod_platform::PlatformModule;
use ever_pinler_module_api::{Module, ModuleContext, ServiceRegistrar};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::outbound::{HttpRequest, HttpStream, Outbound, OutboundError, Reason};
use ever_pinler_plugin_api::plugin::{Plugin, Registrar, Verified};
use ever_pinler_plugin_api::settings::{
    Choice, Choices, CredentialField, CredentialsSchema, Field,
};
use ever_pinler_plugin_api::wire::NoWires;
use ever_pinler_plugin_api::{Capability, Version};
use ever_pinler_plugin_host::{Host, HostParts, Installation, PartTable, Registry, WorkspaceList};
use ever_pinler_test_utils::{TEST_NOW, test_clock, two_workspaces};
use ever_pinler_vault::MasterKeyVault;
use schemars::JsonSchema;
use sea_orm::ConnectionTrait;
use sea_orm::sea_query::{Alias, Expr, Func, Query};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use time::Duration;
use tower::ServiceExt as _;
use uuid::Uuid;

const VERSION: Version = Version::new(0, 1, 0);
pub const PLATFORM: ModuleId = ModuleId::from_static("platform");
/// The key the invented service takes.
pub const RIGHT_KEY: &str = "made-up-right-key";
/// A key it refuses, with a sentence that repeats it.
pub const WRONG_KEY: &str = "made-up-wrong-key";
/// With this key it never answers.
pub const SILENT_KEY: &str = "made-up-silent-key";

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct Said {
    pub text: String,
}

contract! {
    /// With the account of a workspace.
    pub trait Search = "search" @ 1, Connection {
        /// Says something.
        fn say(Nothing) -> Said as "say", resend Safe;
    }
}
contract! {
    /// One for the installation.
    pub trait Mail = "mail" @ 1, Provider {
        /// Says something.
        fn say(Nothing) -> Said as "say", resend Safe;
    }
}
contract! {
    /// Offered by a module.
    pub trait Notes = "notes" @ 1, Service {
        /// Says something.
        fn say(Nothing) -> Said as "say", resend Safe;
    }
}

struct Voice;

fn said() -> Said {
    Said {
        text: "here".to_owned(),
    }
}

#[async_trait]
impl Search for Voice {
    async fn say(&self, _: &Call, _: Nothing) -> Answer<Said> {
        Ok(said())
    }
}
#[async_trait]
impl Mail for Voice {
    async fn say(&self, _: &Call, _: Nothing) -> Answer<Said> {
        Ok(said())
    }
}
#[async_trait]
impl Notes for Voice {
    async fn say(&self, _: &Call, _: Nothing) -> Answer<Said> {
        Ok(said())
    }
}

/// A supplier with an account and settings.
struct Supplier;

#[async_trait]
impl Plugin for Supplier {
    fn manifest(&self) -> Manifest {
        let depths = [("first", "First page"), ("all", "All pages")];
        let depths = depths.map(|(value, label)| Choice {
            value: value.to_owned(),
            label: label.to_owned(),
        });
        let settings = vec![
            Field::whole_number("results", "Results to read", 10, 100).default(20),
            Field::select("depth", "How deep", Choices::Fixed(depths.into())).default("first"),
        ];
        let account = vec![
            CredentialField::plain("site", "Address of the service"),
            CredentialField::secret("token", "Access token"),
        ];
        let id = PluginId::from_static("example.search");
        let summary = "Reads public search results.";
        Manifest::plugin(id, "Example Search", summary, VERSION)
            .provides::<dyn Search>()
            .settings(settings)
            .credentials(CredentialsSchema::new(account))
            .capability(Capability::Secrets(vec!["token".to_owned()]))
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn Search>(|_| Ok(Arc::new(Voice)));
    }

    async fn verify(&self, host: HostHandle) -> Answer<Verified> {
        let token = host.secret("token")?.reveal().to_owned();
        match token.as_str() {
            RIGHT_KEY => Ok(Verified::Works {
                note: Some("The account of Example Ltd.".to_owned()),
            }),
            SILENT_KEY => Err(CallError::retry("silent", format!("{token} got no answer"))),
            _ => Ok(Verified::Refused {
                sentence: format!("The key {token} is wrong."),
            }),
        }
    }
}

/// The one way to send mail here, so the operator chose it.
struct Post;

#[async_trait]
impl Plugin for Post {
    fn manifest(&self) -> Manifest {
        let id = PluginId::from_static("example.mail");
        let summary = "Keeps mails instead of sending them.";
        Manifest::plugin(id, "Example Mail", summary, VERSION)
            .provides::<dyn Mail>()
            .fake()
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn Mail>(|_| Ok(Arc::new(Voice)));
    }
}

struct Plain(Manifest);

impl Module for Plain {
    fn id(&self) -> ModuleId {
        ModuleId::parse(self.0.id.as_str()).expect("the id of a module")
    }

    fn manifest(&self) -> Manifest {
        self.0.clone()
    }

    fn services(&self, registrar: &mut ServiceRegistrar) {
        if !self.0.provides.is_empty() {
            registrar.provide::<dyn Notes>(|_| Arc::new(Voice));
        }
    }
}

fn module(id: &'static str, title: &str) -> Manifest {
    Manifest::module(ModuleId::from_static(id), title, "It.", VERSION)
}

/// The module, one that nothing needs, one that another one needs, and two plugins.
pub fn registry() -> Registry {
    let notes = module("notes", "Notes").provides::<dyn Notes>();
    let reports = module("reports", "Reports").requires::<dyn Notes>();
    Registry::default()
        .module(PlatformModule)
        .module(Plain(notes))
        .module(Plain(reports))
        .plugin(Supplier)
        .plugin(Post)
}

/// Reads who calls from the request: the kind of caller and the name of the workspace, from a program in its
/// authorization, from a browser in its cookie.
struct Names;

#[async_trait]
impl CredentialProvider for Names {
    async fn resolve(
        &self,
        parts: &Parts,
        _: &CredentialNeed,
    ) -> Result<Option<Principal>, Problem> {
        let sent = parts.headers.get("authorization");
        let sent = sent.or_else(|| parts.headers.get("cookie"));
        let Some(sent) = sent.and_then(|sent| sent.to_str().ok()) else {
            return Ok(None);
        };
        let (kind, workspace) = sent.split_once(' ').expect("a kind and a workspace");
        Ok(Some(caller(kind, workspace)))
    }
}

pub fn caller(kind: &str, workspace: &str) -> Principal {
    let mut workspaces = two_workspaces().into_iter();
    let found = workspaces.find(|one| one.name.as_str() == workspace);
    let workspace = found.expect("a workspace");
    let person = |role| Person {
        id: PersonId(Uuid::from_u128(5)),
        own_workspace: workspace.id,
        role,
    };
    let caller = match kind {
        "local" => Caller::LocalOwner,
        "operator" => Caller::OperatorKey,
        "owner" => Caller::Account(person(PersonRole::Owner)),
        "editor" => Caller::Account(person(PersonRole::Editor)),
        "viewer" => Caller::Account(person(PersonRole::Viewer)),
        "visitor" => Caller::Visitor {
            person: person(PersonRole::Owner),
            expires_at: Some(TEST_NOW + Duration::days(14)),
        },
        "key" => Caller::IntegrationKey {
            id: KeyId(Uuid::from_u128(6)),
            scopes: BTreeSet::from([ScopeName::from_static("read")]),
        },
        "demo" => Caller::DemoRole {
            id: "founder".to_owned(),
        },
        "link" => Caller::PublicLink {
            kind: LinkKind::from_static("project-report"),
            record: Uuid::from_u128(7),
        },
        other => panic!("no caller {other}"),
    };
    Principal { workspace, caller }
}

/// A request such as `PATCH modules/reports`, at the addresses of the module.
fn asked(request: &str) -> axum::http::request::Builder {
    let (method, path) = request.split_once(' ').expect("a method and a path");
    let request = Request::builder().method(method);
    request.uri(format!("/v1/platform/{path}"))
}

fn body_of(body: Option<Value>) -> Body {
    body.map_or_else(Body::empty, |body| Body::from(body.to_string()))
}

/// Reaches nobody.
struct Offline;

#[async_trait]
impl Outbound for Offline {
    async fn open(&self, _: HttpRequest) -> Result<HttpStream, OutboundError> {
        Err(OutboundError::new(Reason::ConnectionRefused, "no network"))
    }

    async fn text_records(&self, _: &str) -> Result<Vec<String>, OutboundError> {
        Ok(Vec::new())
    }
}

pub struct Running {
    pub database: TestDatabase,
    pub host: Arc<Host>,
    clock: Arc<FixedClock>,
    app: Router,
    worker: Worker,
}

fn tables() -> Vec<MigrationSet> {
    let own = PlatformModule.migrations().expect("the tables");
    vec![
        ever_pinler_plugin_host::migration_set(),
        ever_pinler_jobs::migration_set(),
        ever_pinler_events::migration_set(),
        own,
    ]
}

pub async fn start() -> Running {
    start_as(Role::Runtime, false).await
}

pub async fn start_as(role: Role, demo: bool) -> Running {
    let database = TestDatabase::migrated(tables()).await;
    let db = database.app_as(role).await;
    let clock = Arc::new(test_clock());
    let queue = JobTable::new(db.clone(), clock.clone(), Arc::new(SystemIds));
    let host = Arc::new(host(&db, &clock, &queue));
    let cx = host.context(&PLATFORM).expect("the module runs").clone();
    Running {
        app: app(&cx, &host, demo),
        worker: worker(&cx, &host, queue),
        database,
        host,
        clock,
    }
}

fn host(db: &Db, clock: &Arc<FixedClock>, queue: &JobTable) -> Host {
    let variables = [
        ("PINLER_CREDENTIALS_SECRET", "7a".repeat(32)),
        ("PINLER_MAIL_PROVIDER", "example.mail".to_owned()),
    ];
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
        outbound: Arc::new(Offline),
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

fn app(cx: &ModuleContext, host: &Arc<Host>, demo: bool) -> Router {
    let (router, document, problems) = PlatformModule.router().into_parts();
    assert_eq!(problems, Vec::<String>::new());
    let guard = Guard::new(GuardParts {
        provider: Arc::new(Names),
        grants: Grants::default(),
        switches: host.clone(),
        limits: RateLimits::new(HashMap::new(), Arc::new(SystemClock)),
        origins: OtherOrigins::default(),
        demo,
        body_bytes: 100_000,
    });
    let operations = Operations::of(&document, Some(&PLATFORM));
    guard.around(router.with_state(cx.clone()), operations)
}

fn worker(cx: &ModuleContext, host: &Arc<Host>, queue: JobTable) -> Worker {
    let worker = Worker::new(queue, host.clone(), WorkerSettings::default());
    let jobs = PlatformModule.jobs();
    worker.with(&PLATFORM, cx, jobs, PlatformModule.tasks())
}

impl Running {
    pub fn context(&self) -> &ModuleContext {
        self.host.context(&PLATFORM).expect("the module runs")
    }

    /// Sends a request the way a client does. `caller` is a kind and a workspace, `owner acme` for example.
    pub async fn send(
        &self,
        caller: &str,
        request: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let request = asked(request).header(header::AUTHORIZATION, caller);
        self.answer(request.body(body_of(body)).expect("a request"))
            .await
    }

    /// Sends a request the way a page of the web app does, with the session of its browser.
    pub async fn page_sends(
        &self,
        caller: &str,
        request: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let page = "https://app.example.com";
        let request = asked(request).header(header::COOKIE, caller);
        let request = request.header(header::ORIGIN, page).body(body_of(body));
        let (mut parts, body) = request.expect("a request").into_parts();
        let app = AppAddress(Some(page.parse().expect("an address")));
        FromBrowser::mark(&mut parts, &app);
        self.answer(Request::from_parts(parts, body)).await
    }

    async fn answer(&self, request: Request<Body>) -> (StatusCode, Value) {
        let answer = self.app.clone().oneshot(request).await;
        let answer = answer.expect("an answer");
        let status = answer.status();
        let bytes = to_bytes(answer.into_body(), 1_000_000).await;
        let read = serde_json::from_slice(&bytes.expect("a body"));
        (status, read.expect("an answer in JSON"))
    }

    /// The answer of a request that must work.
    pub async fn done(&self, caller: &str, request: &str, body: Option<Value>) -> Value {
        let (status, answer) = self.send(caller, request, body).await;
        assert_eq!(status, StatusCode::OK, "{request}: {answer}");
        answer
    }

    /// One part of the list of modules or of plugins.
    pub async fn one(&self, caller: &str, list: &str, id: &str) -> Value {
        let parts = self.done(caller, &format!("GET {list}"), None).await;
        let mut parts = parts.as_array().expect("a list").iter();
        let found = parts.find(|part| part["id"] == id);
        found.expect("it is in the list").clone()
    }

    /// Runs what is due, and gives the number of attempts.
    pub async fn work(&self) -> usize {
        self.worker.run_due_jobs().await.expect("the jobs")
    }

    pub fn later(&self, by: Duration) {
        self.clock.advance(by);
        assert!(self.clock.now() > TEST_NOW);
    }

    /// Every row of a table as JSON, whatever the workspace, in the order of a column.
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
