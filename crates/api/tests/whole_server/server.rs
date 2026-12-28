// SPDX-License-Identifier: Apache-2.0
//! A server of this build without its network: every module over one database on the host a real server runs, the worker
//! that runs their jobs, and a clock the test moves. No call reaches another site: what one shows comes from [`Pages`].

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode, header};
use ever_pinler_core::PLATFORM_VERSION;
use ever_pinler_core::async_trait;
use ever_pinler_core::clock::{Clock, FixedClock};
use ever_pinler_core::env::Env;
use ever_pinler_core::id::{IdGenerator, SystemIds};
use ever_pinler_core::name::ModuleId;
use ever_pinler_core::principal::{Principal, Workspace};
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_db::{Db, MigrationSet, workspaces};
use ever_pinler_events::{AuditTable, EventTable, deliveries, hearings};
use ever_pinler_http::request_key_migrations;
use ever_pinler_jobs::{JobTable, Switches, Worker, WorkerSettings};
use ever_pinler_metrics::NoMetrics;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::outbound::{
    BodyReader, HttpRequest, HttpStream, Outbound, OutboundError,
};
use ever_pinler_plugin_api::wire::NoWires;
use ever_pinler_plugin_host::{
    Host, HostParts, Installation, PartTable, Registry, WorkspaceList, migration_set,
};
use ever_pinler_test_utils::test_clock;
use ever_pinler_vault::MasterKeyVault;
use sea_orm::{ColumnTrait as _, EntityTrait as _, QueryFilter as _};
use serde_json::Value;
use time::{Duration, OffsetDateTime};
use tower::ServiceExt as _;
use uuid::Uuid;

/// The table of tasks as an operator sees it.
mod task {
    use sea_orm::entity::prelude::*;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "host_tasks")]
    pub(super) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(super) module: String,
        #[sea_orm(primary_key, auto_increment = false)]
        pub(super) name: String,
        pub(super) log: Option<String>,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// The table of jobs as an operator sees it.
mod job {
    use sea_orm::entity::prelude::*;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "host_jobs")]
    pub(super) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(super) id: Uuid,
        pub(super) module: String,
        pub(super) kind: String,
        pub(super) record: Option<Uuid>,
        pub(super) state: String,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// The module and the kind of a job, as the worker names them.
pub(crate) type Kind = (String, String);
/// How many jobs of a kind wait for each record.
pub(crate) type Waiting = BTreeMap<(Kind, Option<Uuid>), usize>;

/// The pages other sites show, by their address. Every other page is gone.
#[derive(Default)]
pub(crate) struct Pages(pub(crate) HashMap<&'static str, &'static str>);

/// A page that arrives in one piece.
struct Whole(Option<&'static str>);

#[async_trait]
impl BodyReader for Whole {
    async fn next(&mut self) -> Result<Option<Vec<u8>>, OutboundError> {
        Ok(self.0.take().map(|page| page.as_bytes().to_vec()))
    }
}

#[async_trait]
impl Outbound for Pages {
    async fn open(&self, request: HttpRequest) -> Result<HttpStream, OutboundError> {
        let page = self.0.get(request.url.as_str()).copied();
        Ok(HttpStream {
            status: if page.is_some() { 200 } else { 404 },
            url: request.url,
            headers: vec![("content-type".to_owned(), "text/html".to_owned())],
            body: Box::new(Whole(page)),
        })
    }

    async fn text_records(&self, _: &str) -> Result<Vec<String>, OutboundError> {
        Ok(Vec::new())
    }
}

/// The server.
pub(crate) struct Server {
    _database: TestDatabase,
    db: Db,
    clock: Arc<FixedClock>,
    host: Arc<Host>,
    worker: Worker,
    operations: Router,
}

/// The tables of the host itself and of every module.
fn migrations(installation: &Installation) -> Vec<MigrationSet> {
    let of_modules = installation.modules().iter();
    let of_modules = of_modules.filter_map(|module| module.module.migrations());
    let of_host = [
        migration_set(),
        ever_pinler_jobs::migration_set(),
        ever_pinler_events::migration_set(),
        request_key_migrations(),
    ];
    of_host.into_iter().chain(of_modules).collect()
}

fn events_of(installation: &Installation, queue: &JobTable) -> EventTable {
    let mut table = EventTable::new(Arc::new(queue.clone()));
    for module in installation.modules() {
        let with_module = table
            .with_events(module.module.events())
            .with(&module.id, &module.module.consumers())
            .and_then(|table| table.with_listeners(&module.id, &module.module.listeners()));
        table = with_module.expect("the names of the consumers and listeners");
    }
    table
}

/// The worker with the jobs and tasks of every module.
fn worker_of(host: &Arc<Host>, queue: JobTable, db: &Db) -> Worker {
    let switches: Arc<dyn Switches> = Arc::clone(host) as _;
    let mut worker = Worker::new(queue, switches, WorkerSettings::default());
    for module in host.installation().modules() {
        let context = host.context(&module.id).expect("a running module");
        let mut jobs = module.module.jobs();
        jobs.extend(deliveries(db, module.module.consumers()).expect("the names of the consumers"));
        jobs.extend(hearings(db, module.module.listeners()).expect("the names of the listeners"));
        worker = worker.with(&module.id, context, jobs, module.module.tasks());
    }
    assert_eq!(worker.problems(), Vec::<String>::new());
    worker
}

fn operations_of(host: &Host) -> Router {
    let modules = host.installation().modules().iter();
    modules.fold(Router::new(), |all, module| {
        let context = host.context(&module.id).expect("a running module");
        let (router, _, _) = module.module.router().into_parts();
        all.merge(router.with_state(context.clone()))
    })
}

impl Server {
    /// Starts it with these modules and plugins, and with what the operator set.
    pub(crate) async fn start(registry: &Registry, variables: &[(&str, &str)]) -> Self {
        Self::start_beside(Pages::default(), registry, variables).await
    }

    /// The same beside other sites that show these pages.
    pub(crate) async fn start_beside(
        pages: Pages,
        registry: &Registry,
        variables: &[(&str, &str)],
    ) -> Self {
        Self::reaching(Arc::new(pages), registry, variables).await
    }

    /// Starts it with this in the place of the internet.
    pub(crate) async fn reaching(
        outbound: Arc<dyn Outbound>,
        registry: &Registry,
        variables: &[(&str, &str)],
    ) -> Self {
        let variables = variables.iter();
        let variables = variables.map(|(name, value)| ((*name).to_owned(), (*value).to_owned()));
        let env = Env::from_source(variables.collect::<HashMap<String, String>>());
        let version = Version::parse(PLATFORM_VERSION).expect("a version");
        let sealing = env.declared(&MasterKeyVault::variables());
        let vault = MasterKeyVault::read(&sealing.expect("its variables"));
        let installation = Installation::of(registry, &env, &version);
        let installation = installation.expect("a sound build");

        let database = TestDatabase::migrated(migrations(&installation)).await;
        let db = database.app().await;
        let clock = Arc::new(test_clock());
        let time: Arc<dyn Clock> = clock.clone();
        let ids: Arc<dyn IdGenerator> = Arc::new(SystemIds);
        let queue = JobTable::new(db.clone(), Arc::clone(&time), Arc::clone(&ids));
        let workspaces = WorkspaceList::new(db.clone(), Arc::clone(&time), Arc::clone(&ids));
        let parts = HostParts {
            db: db.clone(),
            clock: Arc::clone(&time),
            ids: Arc::clone(&ids),
            public_url: None,
            jobs: Arc::new(queue.clone()),
            outbox: Arc::new(events_of(&installation, &queue)),
            audit: Arc::new(AuditTable::new(time, ids)),
            vault: Arc::new(vault.expect("a key or none")),
            outbound,
            wires: Arc::new(NoWires),
            metrics: Arc::new(NoMetrics),
            workspaces: Arc::new(workspaces),
            records: Arc::new(PartTable::new(db.clone())),
        };
        let host = Arc::new(Host::start(installation, &parts).expect("a host"));
        Self {
            _database: database,
            worker: worker_of(&host, queue, &db),
            operations: operations_of(&host),
            db,
            clock,
            host,
        }
    }

    /// The modules of this build.
    pub(crate) fn modules(&self) -> Vec<ModuleId> {
        let modules = self.host.installation().modules().iter();
        modules.map(|module| module.id.clone()).collect()
    }

    /// The time on the clock of the test.
    pub(crate) fn now(&self) -> OffsetDateTime {
        self.clock.now()
    }

    /// Adds a workspace beside the two every test database has.
    pub(crate) async fn add(&self, workspace: &Workspace) {
        let txn = self.db.plain_txn().await.expect("a transaction");
        let added = workspaces::add(&txn, workspace, self.clock.now()).await;
        assert!(added.expect("an answer"), "a new workspace");
        txn.commit().await.expect("the workspace is kept");
    }

    /// Asks an operation as this caller.
    pub(crate) async fn ask(
        &self,
        caller: &Principal,
        (method, path): (Method, &str),
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let request = Request::builder().method(method).uri(path);
        let request = request.header(header::CONTENT_TYPE, "application/json");
        let body = body.map_or_else(Body::empty, |body| Body::from(body.to_string()));
        let mut request = request.body(body).expect("a request");
        request.extensions_mut().insert(caller.clone());
        let answer = self.operations.clone().oneshot(request).await;
        let answer = answer.expect("an answer");
        let status = answer.status();
        let body = to_bytes(answer.into_body(), 10_000_000).await;
        let body = serde_json::from_slice(&body.expect("a body"));
        (status, body.unwrap_or(Value::Null))
    }

    /// Lets this much time pass, in which nothing runs.
    pub(crate) fn pass(&self, time: Duration) {
        self.clock.advance(time);
    }

    /// Lets this much time pass and runs the jobs that are due then.
    pub(crate) async fn work_after(&self, wait: Duration) {
        self.pass(wait);
        self.worker.run_due_jobs().await.expect("the jobs run");
    }

    /// Runs the tasks that are due, and answers what this one left for the operator to read.
    pub(crate) async fn task(&self, module: &str, name: &str) -> Option<String> {
        self.worker.run_due_tasks().await.expect("the tasks run");
        let txn = self.db.plain_txn().await.expect("a transaction");
        let id = (module.to_owned(), name.to_owned());
        let row = task::Entity::find_by_id(id).one(txn.conn()).await;
        row.expect("an answer").expect("the task").log
    }

    /// The jobs of these kinds that wait for their turn.
    pub(crate) async fn waiting(&self, kinds: &[(&str, &str)]) -> Waiting {
        let txn = self.db.plain_txn().await.expect("a transaction");
        let rows = job::Entity::find().filter(job::Column::State.ne("ended"));
        let rows = rows.all(txn.conn()).await.expect("the jobs");
        let mut waiting = Waiting::new();
        for job in rows {
            let kind = (job.module, job.kind);
            if kinds.contains(&(kind.0.as_str(), kind.1.as_str())) {
                *waiting.entry((kind, job.record)).or_default() += 1;
            }
        }
        waiting
    }
}
