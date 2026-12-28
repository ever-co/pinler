// SPDX-License-Identifier: Apache-2.0
//! A host with a few invented modules that keep notes, and a database in which every table has rows of both workspaces.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::contract::{Answer, Call, Nothing};
use ever_pinler_core::env::Env;
use ever_pinler_core::id::{IdGenerator, SystemIds, WorkspaceId};
use ever_pinler_core::name::{ModuleId, TableName, WorkspaceName};
use ever_pinler_core::principal::{Workspace, WorkspaceKind};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_core::secret::Secret;
use ever_pinler_core::{async_trait, contract};
use ever_pinler_db::testing::{Role, TestDatabase};
use ever_pinler_db::{
    Connections, Db, DbErr, HostPlan, MigrationSet, Migrator, TableDecl, TenantTxn, Txn,
    create_workspace_table, erase_rows, move_rows, page_of, workspaces,
};
use ever_pinler_events::{AuditTable, EventTable};
use ever_pinler_http::request_key_migrations;
use ever_pinler_jobs::JobTable;
use ever_pinler_life_cycle::{EraseLimits, LifeCycle, LifeParts, host_plans};
use ever_pinler_metrics::NoMetrics;
use ever_pinler_module_api::{
    DataPlan, EraseProgress, Erasing, ExportSink, Module, ModuleContext, OnePerson, PersonPlan,
    Personal, PlanError, ServiceRegistrar, WorkspaceOrder,
};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::outbound::{HttpRequest, HttpStream, Outbound, OutboundError, Reason};
use ever_pinler_plugin_api::wire::NoWires;
use ever_pinler_plugin_host::{Host, HostParts, Installation, PartTable, Registry, WorkspaceList};
use ever_pinler_test_utils::{TEST_NOW, test_clock, two_workspaces};
use ever_pinler_vault::{MasterKeyVault, Sealed, SealedFor, Vault};
use schemars::JsonSchema;
use sea_orm::sea_query::{
    Alias, ColumnDef, Condition, Expr, ExprTrait, Query, SelectStatement, Table,
};
use sea_orm::{ConnectionTrait, DatabaseBackend, Statement};
use sea_orm_migration::schema::{pk_uuid, text, var_binary_null};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use time::OffsetDateTime;
use tokio::sync::Notify;
use uuid::Uuid;

const VERSION: Version = Version::new(0, 1, 0);
/// What a note is sealed for.
const NOTE: &str = "keeper.note";
/// What the host seals an account for.
const ACCOUNT: &str = "host.part-account";

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct Said {
    pub text: String,
}

contract! {
    /// Offered by the module authors.
    pub trait Authors = "authors" @ 1, Service {
        /// Says something.
        fn say(Nothing) -> Said as "say", resend Safe;
    }
}

struct Voice;

#[async_trait]
impl Authors for Voice {
    async fn say(&self, _: &Call, _: Nothing) -> Answer<Said> {
        Ok(Said {
            text: "here".to_owned(),
        })
    }
}

/// What the plans were asked to do, and what goes wrong.
#[derive(Default)]
pub struct Course {
    steps: Mutex<Vec<String>>,
    failing: Mutex<Option<String>>,
    stuck: Mutex<Option<String>>,
    panicking: Mutex<Option<String>>,
    endless: Mutex<Option<String>>,
    /// The person is in the project of the order again. Notes that end with `later` were written since.
    pub is_back: AtomicBool,
    /// Up to when the module of the books was asked to erase, step by step.
    pub limits: Mutex<Vec<Option<OffsetDateTime>>>,
    /// Whom the module of the authors erases in the workspace somebody moves into.
    pub erased_before: Mutex<Option<OnePerson>>,
    /// Somebody waits in the step that is stuck.
    pub reached: Notify,
    /// Lets it go on.
    pub released: Notify,
}

impl Course {
    /// The steps since the last time somebody asked.
    pub fn steps(&self) -> Vec<String> {
        std::mem::take(&mut self.steps.lock().expect("the steps"))
    }

    /// This step fails from now on. None: no step does.
    pub fn fail(&self, step: Option<&str>) {
        *self.failing.lock().expect("the step") = step.map(str::to_owned);
    }

    /// This step panics from now on.
    pub fn panic(&self, step: Option<&str>) {
        *self.panicking.lock().expect("the step") = step.map(str::to_owned);
    }

    /// This step always says that there is more.
    pub fn never_done(&self, step: &str) {
        *self.endless.lock().expect("the step") = Some(step.to_owned());
    }

    fn is_never_done(&self, step: &str) -> bool {
        self.endless.lock().expect("the step").as_deref() == Some(step)
    }

    /// This step does not end before it is released.
    pub fn stick(&self, step: &str) {
        *self.stuck.lock().expect("the step") = Some(step.to_owned());
    }

    async fn step(&self, step: String) -> Result<(), PlanError> {
        let is_stuck = self.stuck.lock().expect("the step").as_ref() == Some(&step);
        let is_failing = self.failing.lock().expect("the step").as_ref() == Some(&step);
        let is_panicking = self.panicking.lock().expect("the step").as_ref() == Some(&step);
        self.steps.lock().expect("the steps").push(step);
        if is_stuck {
            self.reached.notify_one();
            self.released.notified().await;
        }
        assert!(!is_panicking, "the shelf falls");
        if is_failing {
            return Err(PlanError::new("the shelf is stuck"));
        }
        Ok(())
    }
}

/// A module with one table of notes, each with a secret that is sealed for its workspace.
#[derive(Clone)]
pub struct Keeper {
    id: &'static str,
    table: TableName,
    migrations: fn() -> Vec<Box<dyn MigrationTrait>>,
    manifest: Manifest,
    course: Arc<Course>,
    says: Says,
}

/// What a module says about people.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Says {
    NothingAboutPeople,
    CannotBeAsked,
    ItsNotesAreAboutPeople,
    ItFindsAPart,
}

/// Where a person looks at a module that cannot be asked, or finds only a part.
pub const LOOK: &str = "Look through the notes on the shelves.";

fn keeper(
    id: &'static str,
    table: &'static str,
    migrations: fn() -> Vec<Box<dyn MigrationTrait>>,
    course: &Arc<Course>,
) -> Keeper {
    Keeper {
        id,
        table: TableName::from_static(table),
        migrations,
        manifest: Manifest::module(ModuleId::from_static(id), id, "Keeps notes.", VERSION),
        course: Arc::clone(course),
        says: Says::NothingAboutPeople,
    }
}

impl Keeper {
    /// Its notes are about people. The text of one is the id of a person, with the id of a project behind it where only
    /// that project holds the note.
    pub fn about_people(self) -> Self {
        Self {
            says: Says::ItsNotesAreAboutPeople,
            ..self
        }
    }

    /// Its notes may name people, and it does not find them.
    pub fn not_asked(self) -> Self {
        Self {
            says: Says::CannotBeAsked,
            ..self
        }
    }

    /// The same module, some of whose notes about people nobody can find.
    pub fn finds_a_part(self) -> Self {
        Self {
            says: Says::ItFindsAPart,
            ..self
        }
    }

    fn notes_about(&self, txn: &TenantTxn, person: &OnePerson) -> SelectStatement {
        let text = || Expr::col("text");
        let mut notes = Condition::any();
        for id in &person.ids {
            notes = notes.add(match person.project {
                Some(project) => text().like(format!("{id} {}%", project.0)),
                None => text().like(format!("{id}%")),
            });
        }
        let workspace = txn.scope().workspace().uuid();
        let mut about = Query::select()
            .columns(["id", "text"])
            .from(Alias::new(self.table.as_str()))
            .and_where(Expr::col("workspace_id").eq(workspace))
            .cond_where(notes)
            .to_owned();
        if person.before.is_some() {
            about.and_where(text().not_like("%later"));
        }
        about
    }
}

/// It erases one note in each step.
#[async_trait]
impl PersonPlan for Keeper {
    async fn export_person(
        &self,
        _: &ModuleContext,
        txn: &TenantTxn,
        person: &OnePerson,
        sink: &mut dyn ExportSink,
    ) -> Result<(), PlanError> {
        self.course
            .step(format!("{} export person", self.id))
            .await?;
        for note in txn.conn().query_all(&self.notes_about(txn, person)).await? {
            let text: String = note.try_get("", "text")?;
            sink.row(&self.table, json!({ "text": text })).await?;
        }
        Ok(())
    }

    async fn erase_person(
        &self,
        _: &ModuleContext,
        txn: &TenantTxn,
        person: &OnePerson,
    ) -> Result<Erasing, PlanError> {
        let step = format!("{} erase person", self.id);
        if self.course.is_never_done(&step) {
            return Ok(Erasing::More);
        }
        self.course.step(step).await?;
        if self.id == "books" {
            let mut limits = self.course.limits.lock().expect("the limits");
            limits.push(person.before);
        }
        let note = self.notes_about(txn, person).limit(1).to_owned();
        let Some(note) = txn.conn().query_one(&note).await? else {
            return Ok(Erasing::Done);
        };
        let id: Uuid = note.try_get("", "id")?;
        let erase = Query::delete()
            .from_table(Alias::new(self.table.as_str()))
            .and_where(Expr::col("id").eq(id))
            .to_owned();
        txn.conn().execute(&erase).await?;
        Ok(Erasing::More)
    }

    /// The pages of a note lie beside the shelf.
    async fn erase_outside(
        &self,
        _: &ModuleContext,
        _: &TenantScope,
        _: &OnePerson,
    ) -> Result<Erasing, PlanError> {
        let step = format!("{} erase pages", self.id);
        self.course.step(step).await?;
        Ok(Erasing::Done)
    }

    async fn is_back(
        &self,
        _: &ModuleContext,
        _: &TenantTxn,
        _: &OnePerson,
    ) -> Result<bool, PlanError> {
        Ok(self.id == "authors" && self.course.is_back.load(Ordering::SeqCst))
    }

    fn look_as_well(&self) -> Option<&'static str> {
        (self.says == Says::ItFindsAPart).then_some(LOOK)
    }
}

/// The module books needs it.
pub fn authors(course: &Arc<Course>) -> Keeper {
    let made: fn() -> _ = || vec![notes("authors_notes")];
    let keeper = keeper("authors", "authors_notes", made, course);
    Keeper {
        manifest: keeper.manifest.provides::<dyn Authors>(),
        ..keeper
    }
}

pub fn books(course: &Arc<Course>) -> Keeper {
    let made: fn() -> _ = || vec![notes("books_notes")];
    let keeper = keeper("books", "books_notes", made, course);
    Keeper {
        manifest: keeper.manifest.requires::<dyn Authors>(),
        ..keeper
    }
}

/// Nothing needs it, and it needs nothing.
pub fn shelves(course: &Arc<Course>) -> Keeper {
    let made: fn() -> _ = || vec![notes("shelves_notes")];
    keeper("shelves", "shelves_notes", made, course)
}

/// The module shelves in a later version, whose second migration gives every note a shelf.
pub fn later_shelves(course: &Arc<Course>) -> Keeper {
    let made: fn() -> Vec<Box<dyn MigrationTrait>> =
        || vec![notes("shelves_notes"), Box::new(AddShelf)];
    keeper("shelves", "shelves_notes", made, course)
}

struct AddShelf;

impl MigrationName for AddShelf {
    fn name(&self) -> &'static str {
        "m0002_shelf"
    }
}

#[async_trait]
impl MigrationTrait for AddShelf {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let column = ColumnDef::new(Alias::new("shelf")).text().null().to_owned();
        let notes = Table::alter()
            .table(Alias::new("shelves_notes"))
            .add_column(column)
            .to_owned();
        manager.alter_table(notes).await
    }
}

impl Module for Keeper {
    fn id(&self) -> ModuleId {
        ModuleId::from_static(self.id)
    }

    fn manifest(&self) -> Manifest {
        self.manifest.clone()
    }

    fn migrations(&self) -> Option<MigrationSet> {
        let tables = vec![TableDecl::workspace(self.table.clone())];
        Some(MigrationSet::of_module(&self.id(), self.migrations, tables))
    }

    fn services(&self, registrar: &mut ServiceRegistrar) {
        if !self.manifest.provides.is_empty() {
            registrar.provide::<dyn Authors>(|_| Arc::new(Voice));
        }
    }

    fn data_plan(&self) -> Option<Arc<dyn DataPlan>> {
        Some(Arc::new(self.clone()))
    }
}

struct CreateNotes(&'static str);

fn notes(table: &'static str) -> Box<dyn MigrationTrait> {
    Box::new(CreateNotes(table))
}

impl MigrationName for CreateNotes {
    fn name(&self) -> &'static str {
        "m0001_notes"
    }
}

#[async_trait]
impl MigrationTrait for CreateNotes {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let notes = Table::create()
            .table(Alias::new(self.0))
            .col(pk_uuid("id"))
            .col(text("text"))
            .col(var_binary_null("sealed", 1000))
            .to_owned();
        create_workspace_table(manager, notes).await
    }
}

#[async_trait]
impl DataPlan for Keeper {
    fn tables(&self) -> Vec<TableName> {
        vec![self.table.clone()]
    }

    fn personal(&self) -> Personal {
        match self.says {
            Says::NothingAboutPeople => Personal::Nothing("Its notes are about books."),
            Says::CannotBeAsked => Personal::NotAsked(LOOK),
            Says::ItsNotesAreAboutPeople | Says::ItFindsAPart => {
                Personal::Held(Arc::new(self.clone()))
            }
        }
    }

    async fn export(
        &self,
        _: &ModuleContext,
        txn: &Txn,
        workspace: WorkspaceId,
        sink: &mut dyn ExportSink,
    ) -> Result<(), PlanError> {
        for mut row in page_of(txn, &self.table, workspace, "id", 0).await? {
            row.as_object_mut().expect("a row").remove("sealed");
            sink.row(&self.table, row).await?;
        }
        Ok(())
    }

    async fn erase(
        &self,
        _: &ModuleContext,
        txn: &Txn,
        workspace: WorkspaceId,
    ) -> Result<(), PlanError> {
        erase_rows(txn, &self.table, workspace).await?;
        self.course.step(format!("{} erase", self.id)).await
    }

    async fn relocate(
        &self,
        cx: &ModuleContext,
        txn: &Txn,
        from: WorkspaceId,
        to: WorkspaceId,
    ) -> Result<(), PlanError> {
        let table = Alias::new(self.table.as_str());
        let sealed = Query::select()
            .columns(["id", "sealed"])
            .from(table.clone())
            .and_where(Expr::col("workspace_id").eq(from.uuid()))
            .and_where(Expr::col("sealed").is_not_null())
            .to_owned();
        for row in txn.conn().query_all(&sealed).await? {
            let id: Uuid = row.try_get("", "id")?;
            let sealed = Sealed(row.try_get("", "sealed")?);
            let for_target = SealedFor::workspace(to, NOTE);
            let again =
                cx.vault()
                    .reseal(&sealed, &SealedFor::workspace(from, NOTE), &for_target)?;
            let reseal = Query::update()
                .table(table.clone())
                .value("sealed", again.0)
                .and_where(Expr::col("id").eq(id))
                .to_owned();
            txn.conn().execute(&reseal).await?;
        }
        move_rows(txn, &self.table, from, to).await?;
        let erased = self.course.erased_before.lock().expect("who").clone();
        if let Some(person) = erased.filter(|_| self.id == "authors") {
            cx.person_data().erase_moved(txn, to, person).await?;
        }
        self.course.step(format!("{} move", self.id)).await
    }

    async fn demo(
        &self,
        cx: &ModuleContext,
        txn: &Txn,
        workspace: &Workspace,
    ) -> Result<(), PlanError> {
        let sealed = seal(cx.vault(), workspace.id, NOTE, "a demo secret");
        let note = json!({
            "id": cx.ids().next(),
            "workspace_id": workspace.id,
            "text": "a demo note",
            "sealed": sealed,
        });
        add(txn, self.table.as_str(), &note).await?;
        self.course.step(format!("{} demo", self.id)).await
    }
}

/// Adds a row as JSON. A column it does not name stays empty.
pub async fn add(txn: &Txn, table: &str, row: &Value) -> Result<(), DbErr> {
    let insert =
        format!("INSERT INTO {table} SELECT * FROM jsonb_populate_record(NULL::{table}, $1)");
    let insert =
        Statement::from_sql_and_values(DatabaseBackend::Postgres, insert, [row.clone().into()]);
    txn.conn().execute_raw(insert).await.map(drop)
}

/// A sealed value the way JSON writes bytes for Postgres.
fn seal(vault: &dyn Vault, workspace: WorkspaceId, purpose: &'static str, secret: &str) -> String {
    let sealed_for = SealedFor::workspace(workspace, purpose);
    let sealed = vault
        .seal(&sealed_for, &Secret::new(secret))
        .expect("a seal");
    let bytes = sealed.0.iter().map(|byte| format!("{byte:02x}"));
    format!("\\x{}", bytes.collect::<String>())
}

fn opened(
    vault: &dyn Vault,
    workspace: WorkspaceId,
    purpose: &'static str,
    sealed: &Value,
) -> String {
    let digits = sealed
        .as_str()
        .expect("a sealed value")
        .trim_start_matches("\\x");
    let digits = digits.as_bytes().chunks(2);
    let bytes = digits.map(|two| {
        let two = std::str::from_utf8(two).expect("two digits");
        u8::from_str_radix(two, 16).expect("a byte")
    });
    let sealed = Sealed(bytes.collect());
    let secret = vault.open(&SealedFor::workspace(workspace, purpose), &sealed);
    secret.map_or_else(
        |error| error.to_string(),
        |secret| secret.reveal().to_owned(),
    )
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

/// The tables of the host.
pub fn host_sets() -> Vec<MigrationSet> {
    vec![
        ever_pinler_plugin_host::migration_set(),
        ever_pinler_jobs::migration_set(),
        ever_pinler_events::migration_set(),
        request_key_migrations(),
    ]
}

pub fn vault() -> Arc<dyn Vault> {
    let secret = ("PINLER_CREDENTIALS_SECRET".to_owned(), "7a".repeat(32));
    let env: Env<HashMap<String, String>> = Env::from_source(HashMap::from([secret]));
    let declared = env.declared(&MasterKeyVault::variables());
    let vault = MasterKeyVault::read(&declared.expect("its variables"));
    Arc::new(vault.expect("a key"))
}

/// A server of these modules on a database, as `product` puts it together.
pub struct Server {
    pub life: Arc<LifeCycle>,
    pub host: Arc<Host>,
    pub clock: Arc<FixedClock>,
}

/// The modules a server has, and which of them the operator wants. None: all.
pub struct Build<'a> {
    pub modules: Vec<Keeper>,
    pub wanted: Option<&'a str>,
    pub plans: Vec<Arc<dyn HostPlan>>,
    /// How long a module may take to erase a person.
    pub time: Option<Duration>,
}

impl Build<'_> {
    pub fn of(modules: Vec<Keeper>) -> Self {
        Self {
            modules,
            wanted: None,
            plans: host_plans(vault()),
            time: None,
        }
    }

    /// Starts it, after its tables were brought up to date.
    pub async fn start(self, database: &TestDatabase, role: Role) -> Result<Server, Vec<String>> {
        let mut registry = Registry::default();
        for module in self.modules {
            registry = registry.module(module);
        }
        let wanted = self.wanted.map(|wanted| ("PINLER_MODULES", wanted));
        let variables = wanted.map(|(name, value)| (name.to_owned(), value.to_owned()));
        let env: Env<HashMap<String, String>> = Env::from_source(variables.into_iter().collect());
        let installation = Installation::of(&registry, &env, &VERSION).expect("a sound build");
        let migrator = Migrator::new(sets(&installation));
        let clock = Arc::new(test_clock());
        let migrated = migrator.up(&database.settings(), clock.as_ref()).await;
        migrated.expect("the tables");

        let connections = database.connections().await;
        let db = database.app_as(role).await;
        let host = Arc::new(host(installation, &db, &clock));
        let life = LifeCycle::new(LifeParts {
            owner: connections.owner,
            host: Arc::clone(&host),
            sets: migrator.sets().to_vec(),
            plans: self.plans,
            audit: Arc::new(AuditTable::new(clock.clone(), Arc::new(SystemIds))),
            clock: clock.clone(),
        })?;
        let life = life.with_limits(EraseLimits {
            time: self.time.unwrap_or(Duration::from_mins(5)),
            steps: 20,
        });
        Ok(Server {
            life: Arc::new(life),
            host,
            clock,
        })
    }
}

fn sets(installation: &Installation) -> Vec<MigrationSet> {
    let running = installation.modules().iter();
    let running = running.filter_map(|module| module.module.migrations());
    let resting = installation.resting().iter();
    let resting = resting.filter_map(|module| module.module.migrations());
    let of_modules = running.chain(resting.map(MigrationSet::left_out));
    host_sets().into_iter().chain(of_modules).collect()
}

fn host(installation: Installation, db: &Db, clock: &Arc<FixedClock>) -> Host {
    let ids: Arc<dyn IdGenerator> = Arc::new(SystemIds);
    let queue = JobTable::new(db.clone(), clock.clone(), Arc::clone(&ids));
    let parts = HostParts {
        db: db.clone(),
        clock: clock.clone(),
        ids: Arc::clone(&ids),
        public_url: None,
        jobs: Arc::new(queue.clone()),
        outbox: Arc::new(EventTable::new(Arc::new(queue))),
        audit: Arc::new(AuditTable::new(clock.clone(), Arc::clone(&ids))),
        vault: vault(),
        outbound: Arc::new(Offline),
        wires: Arc::new(NoWires),
        metrics: Arc::new(NoMetrics),
        workspaces: Arc::new(WorkspaceList::new(db.clone(), clock.clone(), ids)),
        records: Arc::new(PartTable::new(db.clone())),
    };
    Host::start(installation, &parts).expect("a host")
}

impl Server {
    /// Places an order the way a module does, in a transaction of its own.
    pub async fn order(&self, order: WorkspaceOrder) {
        let authors = self.host.context(&ModuleId::from_static("authors"));
        let cx = authors.expect("the module runs");
        let txn = cx.db().plain_txn().await.expect("a transaction");
        let placed = cx.workspaces().order(&txn, order).await;
        placed.expect("an order");
        txn.commit().await.expect("an order");
    }

    pub async fn finish_orders(&self) {
        self.life.finish_orders().await.expect("a turn");
    }

    /// What the module that keeps the people works with.
    pub fn authors(&self) -> &ModuleContext {
        let authors = self.host.context(&ModuleId::from_static("authors"));
        authors.expect("the module runs")
    }

    /// Orders that a person is erased, in a transaction of the module that keeps them.
    pub async fn erase_person(&self, workspace: WorkspaceId, person: OnePerson) -> Uuid {
        let scope = TenantScope::for_workspace(workspace);
        let cx = self.authors();
        let txn = cx.txn(&scope).await.expect("a transaction");
        let order = cx.person_data().erase(&txn, person).await;
        txn.commit().await.expect("an order");
        order.expect("an order")
    }

    pub async fn finish_person_erases(&self) {
        self.life.finish_person_erases().await.expect("a turn");
    }

    /// How far an order is, as this workspace sees it.
    pub async fn progress(&self, workspace: WorkspaceId, order: Uuid) -> Option<EraseProgress> {
        let scope = TenantScope::for_workspace(workspace);
        let cx = self.authors();
        let txn = cx.txn(&scope).await.expect("a transaction");
        let progress = cx.person_data().progress(&txn, order).await;
        progress.expect("an answer")
    }
}

/// Everything in a database, as JSON: the rows of each table in the order of their text.
pub type Contents = BTreeMap<String, Vec<Value>>;

/// What a test sees behind the back of the code, as the owner of the tables.
pub struct Tables {
    connections: Connections,
}

impl Tables {
    pub async fn of(database: &TestDatabase) -> Self {
        Self {
            connections: database.connections().await,
        }
    }

    pub async fn txn(&self) -> Txn {
        self.connections.owner.txn().await.expect("a transaction")
    }

    /// The tables with a column for the workspace.
    async fn of_workspaces(txn: &Txn) -> Vec<String> {
        let names = "SELECT table_name::text AS name FROM information_schema.columns \
             WHERE table_schema = 'pinler' AND column_name = 'workspace_id' ORDER BY table_name";
        let names = Statement::from_string(DatabaseBackend::Postgres, names);
        let names = txn.conn().query_all_raw(names).await.expect("the tables");
        let names = names.iter().map(|row| row.try_get("", "name"));
        names.collect::<Result<_, _>>().expect("the names")
    }

    /// Every row that belongs to a workspace, by table. A table without one is there too, with nothing in it.
    pub async fn rows_of(&self, workspace: WorkspaceId) -> Contents {
        let txn = self.txn().await;
        let mut contents = Contents::new();
        for table in Self::of_workspaces(&txn).await {
            let rows = format!(
                "SELECT to_jsonb(one) AS one FROM {table} one WHERE workspace_id = $1 ORDER BY one::text"
            );
            let of_workspace = [workspace.uuid().into()];
            let rows =
                Statement::from_sql_and_values(DatabaseBackend::Postgres, rows, of_workspace);
            let rows = txn.conn().query_all_raw(rows).await.expect("the rows");
            let rows = rows.iter().map(|row| row.try_get("", "one"));
            contents.insert(table, rows.collect::<Result<_, _>>().expect("JSON"));
        }
        contents
    }

    /// Every row of one table.
    pub async fn all(&self, table: &str) -> Vec<Value> {
        let txn = self.txn().await;
        let rows = format!("SELECT to_jsonb(one) AS one FROM {table} one ORDER BY one::text");
        let rows = Statement::from_string(DatabaseBackend::Postgres, rows);
        let rows = txn.conn().query_all_raw(rows).await.expect("the rows");
        let rows = rows.iter().map(|row| row.try_get("", "one"));
        rows.collect::<Result<_, _>>().expect("JSON")
    }

    pub async fn is_listed(&self, workspace: WorkspaceId) -> bool {
        let txn = self.txn().await;
        let found = workspaces::by_id(&txn, workspace).await;
        found.expect("the list").is_some()
    }
}

/// Puts a row of both workspaces into every table there is. A table that gets none fails the test: whoever adds one says
/// here what a row of it looks like, and then sees whether its plan holds.
pub async fn fill(database: &TestDatabase) -> Tables {
    let tables = Tables::of(database).await;
    let txn = tables.txn().await;
    for workspace in two_workspaces() {
        for (table, row) in rows(&workspace) {
            let name = table.split('_').next().expect("an owner");
            let is_there = Tables::of_workspaces(&txn).await.contains(&table);
            assert!(is_there || name != "host", "there is no table {table}");
            if is_there {
                let added = add(&txn, &table, &row).await;
                added.expect(&table);
            }
        }
    }
    txn.commit().await.expect("the rows");
    for workspace in two_workspaces() {
        let empty = tables.rows_of(workspace.id).await;
        let empty: Vec<_> = empty.iter().filter(|(_, rows)| rows.is_empty()).collect();
        assert!(
            empty.is_empty(),
            "no row of {} in {empty:?}",
            workspace.name
        );
    }
    tables
}

/// The id of a project that both workspaces chose something for. Nothing makes one, and a move must not stop at it.
pub const PROJECT_OF_BOTH: Uuid = Uuid::from_u128(0xB07);

/// The project of one workspace alone.
pub fn project_of(workspace: &Workspace) -> Uuid {
    Uuid::from_u128(workspace.id.uuid().as_u128() ^ 0xA110)
}

/// What a workspace chose for one of its projects. The answer names the workspace.
pub fn choices(workspace: &Workspace, project: Uuid) -> [(String, Value); 3] {
    let row = |table: &str, more: Value| {
        let mut row = json!({ "workspace_id": workspace.id, "project_id": project });
        let more = more.as_object().expect("a row").clone();
        row.as_object_mut().expect("a row").extend(more);
        (table.to_owned(), row)
    };
    let at = "2026-03-01T09:00:00Z";
    let is_acme = workspace.name.as_str() == "acme";
    [
        row(
            "host_project_menus",
            json!({ "answers": [workspace.name], "chosen_at": at, "made_at": at }),
        ),
        row(
            "host_project_areas",
            json!({ "area": "press", "in_menu": is_acme, "changed_at": at }),
        ),
        row(
            "host_project_parts",
            json!({ "part": "books", "is_on": is_acme, "changed_at": at }),
        ),
    ]
}

/// The account of `example.search` a workspace saved beside the first one.
fn second_account(workspace: &Workspace) -> (String, Value) {
    let label = format!("the second account of {}", workspace.name);
    let row = json!({
        "workspace_id": workspace.id,
        "part": "example.search",
        "account_id": SystemIds.next(),
        "label": label,
        "sealed": seal(vault().as_ref(), workspace.id, ACCOUNT, &label),
        "saved_at": "2026-03-02T09:00:00Z",
    });
    ("host_part_accounts".to_owned(), row)
}

/// One row for each table. Both workspaces chose something about the part `books`, only Acme about `example.search`, and
/// each saved a second account of `example.search`. Each chose for a project of its own and for [`PROJECT_OF_BOTH`].
fn rows(workspace: &Workspace) -> Vec<(String, Value)> {
    let (id, name) = (workspace.id, workspace.name.as_str());
    let vault = vault();
    let account = seal(
        vault.as_ref(),
        id,
        ACCOUNT,
        &format!("the account of {name}"),
    );
    let note = seal(vault.as_ref(), id, NOTE, &format!("the secret of {name}"));
    let part = |part: &str, settings: Value, account: Option<&str>| {
        let row = json!({
            "workspace_id": id,
            "part": part,
            "is_on": true,
            "settings": settings,
            "sealed_account": account,
            "account_saved_at": account.map(|_| "2026-03-01T09:00:00Z"),
            "changed_at": "2026-03-01T09:00:00Z",
        });
        ("host_parts".to_owned(), row)
    };
    let key = |key: &str| {
        let row = json!({
            "workspace_id": id,
            "operation": "addWord",
            "key": key,
            "digest": "\\x00ff",
            "status": 201,
            "answer": name,
            "created_at": "2026-03-01T09:00:00Z",
        });
        ("host_request_keys".to_owned(), row)
    };
    let job = |key: &str| {
        let row = json!({
            "id": SystemIds.next(),
            "module": "books",
            "kind": "measure",
            "workspace_id": id,
            "record": null,
            "only_one": format!("books/measure/{id}/{key}"),
            "state": "queued",
            "available_at": "2026-03-02T09:00:00Z",
            "turn": 0,
            "attempt": 0,
            "told": 0,
            "queued_at": "2026-03-01T09:00:00Z",
        });
        ("host_jobs".to_owned(), row)
    };
    let mut rows = vec![
        part("books", json!({ "from": name }), Some(&account)),
        key("both"),
        key(name),
        job("both"),
        job(name),
        second_account(workspace),
    ];
    rows.extend(noted(workspace));
    rows.extend(choices(workspace, project_of(workspace)));
    rows.extend(choices(workspace, PROJECT_OF_BOTH));
    rows.extend(erased(id));
    if name == "acme" {
        rows.push(part("example.search", json!({}), Some(&account)));
    }
    for table in ["authors_notes", "books_notes", "shelves_notes"] {
        let row = json!({
            "id": SystemIds.next(),
            "workspace_id": id,
            "text": name,
            "sealed": note,
        });
        rows.push((table.to_owned(), row));
    }
    rows
}

/// An event of the part `books` that may leave and was read by somebody, so it has a number in the list of its workspace, and
/// its line in the history.
fn noted(workspace: &Workspace) -> [(String, Value); 3] {
    let (id, name) = (workspace.id, workspace.name.as_str());
    let event = json!({
        "id": SystemIds.next(),
        "event_type": "books.note.added.v1",
        "workspace_id": id,
        "record": null,
        "occurred_at": "2026-03-01T09:00:00Z",
        "data": { "from": name },
        "place": 3,
    });
    let end = json!({ "workspace_id": id, "last": 3 });
    let entry = json!({
        "id": SystemIds.next(),
        "workspace_id": id,
        "module": "books",
        "entry_type": "books.note.added",
        "happened_at": "2026-03-01T09:00:00Z",
        "actor": "platform",
        "door": "platform",
        "details": { "from": name },
    });
    [
        ("host_events".to_owned(), event),
        ("host_event_ends".to_owned(), end),
        ("host_audit".to_owned(), entry),
    ]
}

/// The erase of a person that ended, with the one module that was asked.
fn erased(workspace: WorkspaceId) -> [(String, Value); 2] {
    let erase = SystemIds.next();
    let order = json!({
        "id": erase,
        "workspace_id": workspace,
        "person": [],
        "project_id": null,
        "ordered_at": "2026-02-01T09:00:00Z",
        "done_at": "2026-02-02T09:00:00Z",
    });
    let in_books = json!({
        "erase_id": erase,
        "module": "books",
        "workspace_id": workspace,
        "gone_at": "2026-02-01T09:00:00Z",
        "is_over": true,
        "failed": 0,
        "problem": null,
        "next_at": null,
    });
    [
        ("host_person_erases".to_owned(), order),
        ("host_person_erase_modules".to_owned(), in_books),
    ]
}

/// What an account or a note opens to in a workspace, or why it does not.
pub fn account_in(workspace: WorkspaceId, sealed: &Value) -> String {
    opened(vault().as_ref(), workspace, ACCOUNT, sealed)
}

pub fn note_in(workspace: WorkspaceId, sealed: &Value) -> String {
    opened(vault().as_ref(), workspace, NOTE, sealed)
}

/// Adds the workspace of the public demo.
pub async fn demo_workspace(tables: &Tables) -> Workspace {
    listed(tables, "demo", WorkspaceKind::Demo).await
}

/// Adds a workspace of a kind to the list.
pub async fn listed(tables: &Tables, name: &'static str, kind: WorkspaceKind) -> Workspace {
    let workspace = Workspace {
        id: WorkspaceId::new(&SystemIds),
        name: WorkspaceName::from_static(name),
        kind,
    };
    let txn = tables.txn().await;
    let added = workspaces::add(&txn, &workspace, TEST_NOW).await;
    assert!(added.expect("a workspace"));
    txn.commit().await.expect("a workspace");
    workspace
}

/// Keeps what an export writes.
#[derive(Default)]
pub struct Collected(pub BTreeMap<String, Vec<Value>>);

#[async_trait]
impl ExportSink for Collected {
    async fn row(&mut self, table: &TableName, row: Value) -> Result<(), PlanError> {
        self.0.entry(table.to_string()).or_default().push(row);
        Ok(())
    }
}
