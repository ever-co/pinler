// SPDX-License-Identifier: Apache-2.0
//! Small modules, plugins and a host without a database.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use ever_pinler_core::async_trait;
use ever_pinler_core::contract;
use ever_pinler_core::contract::{Answer, Call, Nothing};
use ever_pinler_core::env::Env;
use ever_pinler_core::id::{JobId, SystemIds, WorkspaceId};
use ever_pinler_core::name::{JobKind, ModuleId, PartId, PluginId, WorkspaceName};
use ever_pinler_core::principal::{Workspace, WorkspaceKind};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_core::secret::Secret;
use ever_pinler_db::{Db, DbErr, Txn};
use ever_pinler_events::{AuditEntry, AuditLog, EventEnvelope, Outbox};
use ever_pinler_jobs::{JobQueue, NewJob};
use ever_pinler_metrics::NoMetrics;
use ever_pinler_module_api::{Module, ServiceRegistrar, WorkspaceOrder, Workspaces};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::outbound::{
    AllowedHost, HttpRequest, HttpStream, Outbound, OutboundError, Reason,
};
use ever_pinler_plugin_api::plugin::{Plugin, Registrar, Verified};
use ever_pinler_plugin_api::wire::{PlainWire, Wire, WireTarget, Wires};
use ever_pinler_plugin_host::{
    Host, HostParts, Installation, PartRecords, PartTable, Refusal, Registry, SavedAccount,
    SavedPart, SavedParts,
};
use ever_pinler_test_utils::test_clock;
use ever_pinler_vault::{Sealed, SealedFor, Vault, VaultError};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;
use time::OffsetDateTime;
use uuid::Uuid;

pub const VERSION: Version = Version::new(0, 1, 0);

/// Who answered, and with what.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Said {
    pub text: String,
}

contract! {
    /// One for each installation.
    pub trait Mail = "mail" @ 1, Provider {
        /// Says who it is.
        fn say(Nothing) -> Said as "say", resend Safe;
    }
}
contract! {
    /// Many side by side.
    pub trait Rule = "rule" @ 1, Contribution {
        /// Says who it is.
        fn say(Nothing) -> Said as "say", resend Safe;
    }
}
contract! {
    /// With the account of a workspace.
    pub trait Search = "search" @ 1, Connection {
        /// Says what it was given.
        fn say(Nothing) -> Said as "say", resend Safe;
    }
}
contract! {
    /// With the account of a workspace too, for a plugin that fills two contracts with it.
    pub trait Sites = "sites" @ 1, Connection {
        /// Says what it was given.
        fn say(Nothing) -> Said as "say", resend Safe;
    }
}
contract! {
    /// Offered by a module.
    pub trait Notes = "notes" @ 1, Service {
        /// Says who it is.
        fn say(Nothing) -> Said as "say", resend Safe;
    }
}

/// Answers for every contract.
pub struct Voice(pub String);

impl Voice {
    fn said(&self) -> Said {
        Said {
            text: self.0.clone(),
        }
    }
}

#[async_trait]
impl Mail for Voice {
    async fn say(&self, _: &Call, _: Nothing) -> Answer<Said> {
        Ok(self.said())
    }
}
#[async_trait]
impl Rule for Voice {
    async fn say(&self, _: &Call, _: Nothing) -> Answer<Said> {
        Ok(self.said())
    }
}
#[async_trait]
impl Search for Voice {
    async fn say(&self, _: &Call, _: Nothing) -> Answer<Said> {
        Ok(self.said())
    }
}
#[async_trait]
impl Sites for Voice {
    async fn say(&self, _: &Call, _: Nothing) -> Answer<Said> {
        Ok(self.said())
    }
}
#[async_trait]
impl Notes for Voice {
    async fn say(&self, _: &Call, _: Nothing) -> Answer<Said> {
        Ok(self.said())
    }
}

pub fn call() -> Call {
    let id = ever_pinler_core::id::CallId(Uuid::nil());
    Call::new(id, OffsetDateTime::UNIX_EPOCH)
}

/// A plugin made of its manifest and what it registers.
pub struct TestPlugin {
    pub manifest: Manifest,
    pub register: fn(&mut Registrar),
}

#[async_trait]
impl Plugin for TestPlugin {
    fn manifest(&self) -> Manifest {
        self.manifest.clone()
    }

    fn register(&self, registrar: &mut Registrar) {
        (self.register)(registrar);
    }

    fn configured(&self, host: &HostHandle) -> Answer<()> {
        use ever_pinler_core::contract::CallError;
        if let Some(why) = host.env().get("PINLER_TEST_LACKING") {
            return Err(CallError::halt("not_set_up", why).person(why));
        }
        match host.env().get("PINLER_TEST_BROKEN") {
            Some(why) => Err(CallError::permanent("not_set_up", why).person(why)),
            None => Ok(()),
        }
    }

    fn advice(&self, host: &HostHandle) -> Option<String> {
        host.env().get("PINLER_TEST_ADVICE").map(str::to_owned)
    }

    async fn verify(&self, host: HostHandle) -> Answer<Verified> {
        let key = host.secret("key")?.reveal().to_owned();
        Ok(Verified::Works { note: Some(key) })
    }
}

pub fn plugin(id: &'static str) -> Manifest {
    Manifest::plugin(PluginId::from_static(id), "A plugin", "It.", VERSION)
}

pub fn mail(manifest: Manifest) -> TestPlugin {
    TestPlugin {
        manifest: manifest.provides::<dyn Mail>(),
        register: |registrar| registrar.provide::<dyn Mail>(|host| Ok(voice(&host))),
    }
}

pub fn rule(manifest: Manifest) -> TestPlugin {
    TestPlugin {
        manifest: manifest.provides::<dyn Rule>(),
        register: |registrar| registrar.provide::<dyn Rule>(|host| Ok(voice(&host))),
    }
}

/// Says its id and, when it has one, the key it was given.
fn voice(host: &HostHandle) -> Arc<Voice> {
    let key = host.credentials().and_then(|_| host.secret("key").ok());
    let key = key.map(|key| format!(" with {}", key.reveal()));
    Arc::new(Voice(format!("{}{}", host.part(), key.unwrap_or_default())))
}

pub fn search(manifest: Manifest) -> TestPlugin {
    TestPlugin {
        manifest: manifest.provides::<dyn Search>(),
        register: |registrar| registrar.provide::<dyn Search>(|host| Ok(voice(&host))),
    }
}

/// Searches with the whole account, and lists its sites with the key alone.
pub fn search_and_sites(manifest: Manifest) -> TestPlugin {
    TestPlugin {
        manifest: manifest
            .provides::<dyn Search>()
            .provides::<dyn Sites>()
            .enough_for::<dyn Sites>(&[&["key"]]),
        register: |registrar| {
            registrar.provide::<dyn Search>(|host| Ok(voice(&host)));
            registrar.provide::<dyn Sites>(|host| Ok(voice(&host)));
        },
    }
}

/// A module made of its manifest and the services it registers.
pub struct TestModule {
    pub manifest: Manifest,
    pub services: fn(&mut ServiceRegistrar),
}

impl Module for TestModule {
    fn id(&self) -> ModuleId {
        ModuleId::parse(self.manifest.id.as_str()).expect("the id of a module")
    }

    fn manifest(&self) -> Manifest {
        self.manifest.clone()
    }

    fn services(&self, registrar: &mut ServiceRegistrar) {
        (self.services)(registrar);
    }
}

pub fn module(id: &'static str) -> TestModule {
    TestModule {
        manifest: Manifest::module(ModuleId::from_static(id), "A module", "It.", VERSION),
        services: |_| (),
    }
}

pub fn notes_module() -> TestModule {
    let notes = module("notes");
    TestModule {
        manifest: notes.manifest.provides::<dyn Notes>(),
        services: |registrar| {
            registrar.provide::<dyn Notes>(|cx| Arc::new(Voice(cx.module().to_string())));
        },
    }
}

pub fn env(pairs: &[(&str, &str)]) -> Env<HashMap<String, String>> {
    let pairs = pairs.iter();
    Env::from_source(
        pairs
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect(),
    )
}

pub fn install(
    registry: &Registry,
    variables: &[(&str, &str)],
) -> Result<Installation, Vec<String>> {
    Installation::of(registry, &env(variables), &VERSION).map_err(|Refusal(problems)| problems)
}

/// Keeps the records of every workspace in memory.
#[derive(Default)]
pub struct Records(Mutex<BTreeMap<WorkspaceId, (Workspace, SavedParts)>>);

impl Records {
    pub fn add(&self, kind: WorkspaceKind) -> TenantScope {
        let id = WorkspaceId::new(&SystemIds);
        let name = WorkspaceName::parse(format!("ws-{}", id.uuid().simple())).expect("a name");
        let workspace = Workspace { id, name, kind };
        let mut all = self.0.lock().expect("the records");
        all.insert(id, (workspace, SavedParts::new()));
        TenantScope::for_workspace(id)
    }

    pub fn change(&self, scope: &TenantScope, part: &str, change: impl FnOnce(&mut SavedPart)) {
        let mut all = self.0.lock().expect("the records");
        let (_, parts) = all.get_mut(&scope.workspace()).expect("the workspace");
        change(parts.entry(part_id(part)).or_default());
    }
}

pub fn part_id(id: &str) -> PartId {
    PartId::parse(id).expect("the id of a part")
}

#[async_trait]
impl PartRecords for Records {
    async fn saved(&self, scope: &TenantScope) -> Result<SavedParts, DbErr> {
        let all = self.0.lock().expect("the records");
        let found = all.get(&scope.workspace());
        Ok(found.map_or_default(|(_, parts)| parts.clone()))
    }

    async fn workspace(
        &self,
        scope: &TenantScope,
    ) -> Result<Option<(Workspace, SavedParts)>, DbErr> {
        let all = self.0.lock().expect("the records");
        Ok(all.get(&scope.workspace()).cloned())
    }
}

/// Seals by writing down whom it is for.
pub struct OpenVault;

impl Vault for OpenVault {
    fn seal(&self, sealed_for: &SealedFor, value: &Secret) -> Result<Sealed, VaultError> {
        let sealed = json!([format!("{sealed_for:?}"), value.reveal()]);
        Ok(Sealed(sealed.to_string().into_bytes()))
    }

    fn open(&self, sealed_for: &SealedFor, value: &Sealed) -> Result<Secret, VaultError> {
        let (whom, text): (String, String) =
            serde_json::from_slice(&value.0).map_err(|_| VaultError::DoesNotOpen)?;
        if whom != format!("{sealed_for:?}") {
            return Err(VaultError::DoesNotOpen);
        }
        Ok(Secret::new(text))
    }
}

pub fn account(scope: &TenantScope, part: &str, key: &str) -> SavedAccount {
    account_of(scope, part, &[("key", key)])
}

pub fn account_of(scope: &TenantScope, part: &str, fields: &[(&str, &str)]) -> SavedAccount {
    let whom = SealedFor::workspace(scope.workspace(), "host.part-account");
    let fields: BTreeMap<_, _> = fields.iter().copied().collect();
    let contents = json!({ "part": part, "fields": fields }).to_string();
    SavedAccount {
        sealed: OpenVault
            .seal(&whom, &Secret::new(contents))
            .expect("a seal"),
        saved_at: OffsetDateTime::UNIX_EPOCH,
    }
}

/// Gets no answer for this reason. It remembers what each call was allowed, and whom the last one was made for.
pub struct Unreachable(
    pub Mutex<Vec<Option<Vec<AllowedHost>>>>,
    pub Reason,
    pub Mutex<Option<WorkspaceId>>,
);

impl Default for Unreachable {
    fn default() -> Self {
        Self(
            Mutex::default(),
            Reason::ConnectionRefused,
            Mutex::default(),
        )
    }
}

#[async_trait]
impl Outbound for Unreachable {
    async fn open(&self, request: HttpRequest) -> Result<HttpStream, OutboundError> {
        let mut seen = self.0.lock().expect("the calls");
        seen.push(request.options.allowed_hosts);
        *self.2.lock().expect("a workspace") = request.options.workspace;
        Err(OutboundError::new(self.1, "no answer"))
    }

    async fn text_records(&self, _: &str) -> Result<Vec<String>, OutboundError> {
        Ok(Vec::new())
    }
}

impl Unreachable {
    /// Remembers what a connection was allowed.
    fn connection<T>(&self, to: WireTarget) -> Result<T, OutboundError> {
        let mut seen = self.0.lock().expect("the calls");
        seen.push(Some(to.options.allowed_hosts));
        let place = if to.options.may_go_inside {
            ", inside or outside"
        } else {
            ""
        };
        let how = format!("no connection{place}, for {:?}", to.options.workspace);
        Err(OutboundError::new(self.1, how))
    }
}

#[async_trait]
impl Wires for Unreachable {
    async fn open(&self, to: WireTarget) -> Result<Box<dyn Wire>, OutboundError> {
        self.connection(to)
    }

    async fn open_plainly(&self, to: WireTarget) -> Result<Box<dyn PlainWire>, OutboundError> {
        self.connection(to)
    }
}

/// The parts of the host these tests never use.
struct Unused;

#[async_trait]
impl JobQueue for Unused {
    async fn add(&self, _: &Txn, _: &ModuleId, _: NewJob) -> Result<Option<JobId>, DbErr> {
        Ok(None)
    }

    async fn withdraw(&self, _: &Txn, _: &ModuleId, _: &JobKind, _: Uuid) -> Result<u64, DbErr> {
        Ok(0)
    }
}

#[async_trait]
impl Outbox for Unused {
    async fn write(&self, _: &Txn, _: EventEnvelope) -> Result<(), DbErr> {
        Ok(())
    }
}

#[async_trait]
impl AuditLog for Unused {
    async fn write(&self, _: &Txn, _: &ModuleId, _: AuditEntry) -> Result<(), DbErr> {
        Ok(())
    }
}

#[async_trait]
impl Workspaces for Unused {
    async fn named(&self, _: &WorkspaceName) -> Result<Option<Workspace>, DbErr> {
        Ok(None)
    }

    async fn get(&self, _: WorkspaceId) -> Result<Option<Workspace>, DbErr> {
        Ok(None)
    }

    async fn ensure(&self, name: &WorkspaceName, _: WorkspaceKind) -> Result<Workspace, DbErr> {
        Err(DbErr::RecordNotFound(name.to_string()))
    }

    async fn order(&self, _: &Txn, _: WorkspaceOrder) -> Result<(), DbErr> {
        Ok(())
    }
}

/// A started host with its records and its calls.
pub struct Running {
    pub host: Host,
    pub records: Arc<Records>,
    pub calls: Arc<Unreachable>,
}

pub fn start(registry: &Registry, variables: &[(&str, &str)]) -> Result<Running, Vec<String>> {
    start_with(registry, variables, Unreachable::default())
}

pub fn start_with(
    registry: &Registry,
    variables: &[(&str, &str)],
    calls: Unreachable,
) -> Result<Running, Vec<String>> {
    let nowhere = Db::new(sea_orm::DatabaseConnection::default());
    let records = Arc::new(Records::default());
    let parts = host_parts(nowhere, Arc::clone(&records) as Arc<dyn PartRecords>);
    running(registry, variables, records, calls, parts)
}

/// Keeps every event a module sends.
#[derive(Default)]
pub struct Heard(Mutex<Vec<EventEnvelope>>);

impl Heard {
    /// The events so far, which are gone from here then.
    pub fn take(&self) -> Vec<EventEnvelope> {
        std::mem::take(&mut self.0.lock().expect("the events"))
    }
}

#[async_trait]
impl Outbox for Heard {
    async fn write(&self, _: &Txn, event: EventEnvelope) -> Result<(), DbErr> {
        self.0.lock().expect("the events").push(event);
        Ok(())
    }
}

/// Started with the transactions of a database, and with somebody who hears every event.
pub fn start_heard(
    registry: &Registry,
    db: Db,
    heard: &Arc<Heard>,
) -> Result<Running, Vec<String>> {
    let records = Arc::new(Records::default());
    let mut parts = host_parts(db, Arc::clone(&records) as Arc<dyn PartRecords>);
    parts.outbox = Arc::clone(heard) as Arc<dyn Outbox>;
    running(registry, &[], records, Unreachable::default(), parts)
}

/// Started by an operator who trusts these certificates beside the public ones.
pub fn start_trusting(registry: &Registry, certificates: Vec<Vec<u8>>) -> Host {
    let nowhere = Db::new(sea_orm::DatabaseConnection::default());
    let parts = host_parts(nowhere, Arc::new(Records::default()));
    let installation = install(registry, &[]).expect("an installation");
    let installation = installation.trusting(certificates);
    Host::start(installation, &parts).expect("a host")
}

/// Started with the tables of a database. `records` is not used then.
pub fn start_on(
    registry: &Registry,
    variables: &[(&str, &str)],
    db: Db,
) -> Result<Running, Vec<String>> {
    let parts = host_parts(db.clone(), Arc::new(PartTable::new(db)));
    let calls = Unreachable::default();
    running(registry, variables, Arc::default(), calls, parts)
}

fn host_parts(db: Db, records: Arc<dyn PartRecords>) -> HostParts {
    HostParts {
        db,
        clock: Arc::new(test_clock()),
        ids: Arc::new(SystemIds),
        public_url: None,
        jobs: Arc::new(Unused),
        outbox: Arc::new(Unused),
        audit: Arc::new(Unused),
        vault: Arc::new(OpenVault),
        outbound: Arc::new(Unreachable::default()),
        wires: Arc::new(Unreachable::default()),
        metrics: Arc::new(NoMetrics),
        workspaces: Arc::new(Unused),
        records,
    }
}

fn running(
    registry: &Registry,
    variables: &[(&str, &str)],
    records: Arc<Records>,
    calls: Unreachable,
    mut parts: HostParts,
) -> Result<Running, Vec<String>> {
    let installation = install(registry, variables)?;
    let calls = Arc::new(calls);
    parts.outbound = Arc::clone(&calls) as Arc<dyn Outbound>;
    parts.wires = Arc::clone(&calls) as Arc<dyn Wires>;
    let host = Host::start(installation, &parts).map_err(|Refusal(problems)| problems)?;
    Ok(Running {
        host,
        records,
        calls,
    })
}

impl Running {
    pub fn context(&self, module: &'static str) -> &ever_pinler_module_api::ModuleContext {
        let module = ModuleId::from_static(module);
        self.host.context(&module).expect("a running module")
    }
}
