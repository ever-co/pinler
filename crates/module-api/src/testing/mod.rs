// SPDX-License-Identifier: Apache-2.0
//! The smallest host a module can run in, for its tests: the database of the test, lists in memory where the real host has
//! tables of its own, and the services of other modules as fakes.
//!
//! ```ignore
//! let host = TestHost::new(database.app().await).offer::<dyn Visitors>(Arc::new(identity));
//! let projects = host.service::<dyn Projects>(&ProjectsModule);
//! let answer = host.send(&ProjectsModule, Some(&caller), request).await;
//! ```
#![expect(
    clippy::expect_used,
    clippy::missing_panics_doc,
    reason = "only tests use this module, and a test stops where it fails"
)]

mod guarded;
mod kept;
mod nowhere;
mod persons;
mod services;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use axum::Router;
use axum::body::Body;
use axum::http::{Request, Response, Uri};
use axum::middleware::{self, Next};
use ever_pinler_auth::Grants;
use ever_pinler_core::clock::Clock as _;
use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::contract::{AnyContract, Contract, ContractRef};
use ever_pinler_core::env::DeclaredEnv;
use ever_pinler_core::id::{EventId, SystemIds};
use ever_pinler_core::name::{ModuleId, PartId};
use ever_pinler_core::principal::{Principal, Workspace};
use ever_pinler_db::Db;
use ever_pinler_events::{AuditEntry, Event as _, EventEnvelope, ModuleAudit, ModuleEvents};
use ever_pinler_http::Operations;
use ever_pinler_jobs::{Job, ModuleJobs};
use ever_pinler_metrics::NoMetrics;
use ever_pinler_platform_api::ModuleSwitched;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::outbound::Outbound;
use ever_pinler_plugin_api::plugin::Verified;
use ever_pinler_test_utils::TEST_NOW;
use ever_pinler_vault::Vault;
use tower::ServiceExt as _;
use url::Url;
use uuid::Uuid;

use crate::context::{ContextParts, ModuleContext};
use crate::directory::Unavailable;
use crate::module::{Module, ServiceRegistrar};
use crate::others::Neighbour;
use crate::parts::Parts;
use crate::personal::{ModuleErase, PersonErase};
use crate::workspaces::WorkspaceOrder;
use kept::Kept;
use nowhere::Nowhere;
use persons::Erases;
use services::{Checks, OfferedPlugin, Services, WorkspaceTable};

/// A host for the modules of one test. Its clock shows [`TEST_NOW`] until the test moves it.
pub struct TestHost {
    db: Db,
    clock: Arc<FixedClock>,
    kept: Arc<Kept>,
    workspaces: Arc<WorkspaceTable>,
    erases: Arc<Erases>,
    offered: Vec<AnyContract>,
    switched_off: Vec<ContractRef>,
    offered_as: Vec<(Uuid, AnyContract)>,
    beside: Vec<Arc<dyn Module>>,
    plugins: Vec<OfferedPlugin>,
    env: DeclaredEnv,
    public_url: Option<Url>,
    vault: Arc<dyn Vault>,
    outbound: Arc<dyn Outbound>,
    parts: Arc<dyn Parts>,
    checks: Arc<Checks>,
    reached: Arc<Mutex<Option<Uri>>>,
}

impl TestHost {
    /// Over the connections a module works with. No other module is there, nothing is sealed, and no call leaves.
    #[must_use]
    pub fn new(db: Db) -> Self {
        let clock = Arc::new(FixedClock::at(TEST_NOW));
        let workspaces = Arc::new(WorkspaceTable::new(db.clone(), clock.clone()));
        Self {
            db,
            clock,
            kept: Arc::default(),
            workspaces,
            erases: Arc::default(),
            offered: Vec::new(),
            switched_off: Vec::new(),
            offered_as: Vec::new(),
            beside: Vec::new(),
            plugins: Vec::new(),
            env: DeclaredEnv::default(),
            public_url: None,
            vault: Arc::new(Nowhere),
            outbound: Arc::new(Nowhere),
            parts: Arc::new(Nowhere),
            checks: Arc::default(),
            reached: Arc::default(),
        }
    }

    /// With this service of another module, or this plugin.
    #[must_use]
    pub fn offer<C: Contract + ?Sized>(mut self, service: Arc<C>) -> Self {
        self.offered.push(AnyContract::new::<C>(service));
        self
    }

    /// With the module that offers this service switched off in every workspace.
    #[must_use]
    pub fn switched_off<C: Contract + ?Sized>(mut self) -> Self {
        self.switched_off.push(C::CONTRACT);
        self
    }

    /// Offers a contract as a plugin with this manifest does, switched on for every workspace.
    #[must_use]
    pub fn plugin<C: Contract + ?Sized>(mut self, manifest: Manifest, contract: Arc<C>) -> Self {
        self.plugins.push(OfferedPlugin {
            manifest: Arc::new(manifest),
            on: Arc::new(AtomicBool::new(true)),
            contract: AnyContract::new::<C>(contract),
        });
        self
    }

    /// Switches an offered plugin on or off for every workspace.
    pub fn switch(&self, plugin: &PartId, on: bool) {
        for offered in &self.plugins {
            if &offered.manifest.id == plugin {
                offered.on.store(on, Ordering::Relaxed);
            }
        }
    }

    /// With this plugin as it works with an account the workspace saved beside its first one.
    #[must_use]
    pub fn offer_as<C: Contract + ?Sized>(mut self, account: Uuid, service: Arc<C>) -> Self {
        self.offered_as
            .push((account, AnyContract::new::<C>(service)));
        self
    }

    /// With this module beside the one under test, on for every workspace. What it declares for others can be asked for
    /// then, also what the module under test declares itself.
    #[must_use]
    pub fn beside(mut self, module: impl Module) -> Self {
        self.beside.push(Arc::new(module));
        self
    }

    /// With these values of the variables the module declares.
    #[must_use]
    pub fn env(mut self, env: DeclaredEnv) -> Self {
        self.env = env;
        self
    }

    /// With the address people open Pinler at.
    #[must_use]
    pub fn public_url(mut self, url: Url) -> Self {
        self.public_url = Some(url);
        self
    }

    /// With a vault that seals.
    #[must_use]
    pub fn vault(mut self, vault: Arc<dyn Vault>) -> Self {
        self.vault = vault;
        self
    }

    /// With other servers to call.
    #[must_use]
    pub fn outbound(mut self, outbound: Arc<dyn Outbound>) -> Self {
        self.outbound = outbound;
        self
    }

    /// With these modules and plugins, as a workspace sees them in its list.
    #[must_use]
    pub fn parts(mut self, parts: Arc<dyn Parts>) -> Self {
        self.parts = parts;
        self
    }

    /// The clock, to move it.
    #[must_use]
    pub fn clock(&self) -> &FixedClock {
        &self.clock
    }

    /// The jobs that were queued, the oldest first. A second one with the key of one that is there is not queued.
    #[must_use]
    pub fn jobs(&self) -> Vec<Job> {
        self.kept.jobs()
    }

    /// The events that were sent, the oldest first.
    #[must_use]
    pub fn events(&self) -> Vec<EventEnvelope> {
        self.kept.events()
    }

    /// The audit entries, the oldest first.
    #[must_use]
    pub fn audit(&self) -> Vec<AuditEntry> {
        self.kept.audit()
    }

    /// The orders to erase or to move a workspace. One that makes sure a workspace exists is carried out at once, as the
    /// real host does it.
    #[must_use]
    pub fn orders(&self) -> Vec<WorkspaceOrder> {
        self.workspaces.orders()
    }

    /// The people who are to be erased in every module, in the order somebody asked for it.
    #[must_use]
    pub fn erases(&self) -> Vec<PersonErase> {
        self.erases.orders()
    }

    /// How far every erase is from now on. Before this no module holds anything about anybody, so each one is done.
    pub fn erases_are(&self, modules: Vec<ModuleErase>) {
        self.erases.are(modules);
    }

    /// What the check of the account of a plugin finds from now, in every workspace. A plugin the test names nothing for
    /// cannot check.
    pub fn check_finds(&self, part: PartId, found: Result<Verified, Unavailable>) {
        locked(&self.checks).insert(part, found);
    }

    /// Tells this module that a workspace switched a module on or off, itself or another one, as the host delivers it.
    pub async fn switched(
        &self,
        module: &dyn Module,
        workspace: &Workspace,
        other: &ModuleId,
        on: bool,
    ) {
        let event = ModuleSwitched {
            module: other.clone(),
            on,
        };
        let id = EventId(Uuid::from_u128(1));
        let envelope = EventEnvelope::wrap(id, self.clock.now(), Some(workspace.id), &event);
        let envelope = envelope.expect("an envelope");
        let cx = self.context(module);
        let consumers = module.consumers().into_iter();
        for consumer in consumers.filter(|consumer| consumer.event == ModuleSwitched::TYPE) {
            let taken = consumer.handler.handle(&cx, &envelope).await;
            taken.expect("the module takes the event");
        }
    }

    /// The context the host would give this module.
    #[must_use]
    pub fn context(&self, module: &dyn Module) -> ModuleContext {
        let beside = self.beside.iter().map(|other| {
            let cx = self.context_beside(other.as_ref(), Vec::new());
            Neighbour::new(Arc::clone(other), cx, true)
        });
        self.context_beside(module, beside.collect())
    }

    fn context_beside(&self, module: &dyn Module, beside: Vec<Neighbour>) -> ModuleContext {
        let id = || module.id();
        let kinds = module.jobs().into_iter().map(|job| job.kind);
        let events = module.events().into_iter().map(|event| event.event_type);
        let entries = module.audit_entries().into_iter();
        ModuleContext::new(ContextParts {
            module: id(),
            db: self.db.clone(),
            clock: self.clock.clone(),
            ids: Arc::new(SystemIds),
            env: self.env.clone(),
            public_url: self.public_url.clone(),
            jobs: ModuleJobs::new(self.kept.clone(), id(), kinds.collect()),
            events: ModuleEvents::new(
                self.kept.clone(),
                id(),
                events.collect(),
                self.clock.clone(),
                Arc::new(SystemIds),
            ),
            audit: ModuleAudit::new(
                self.kept.clone(),
                id(),
                entries.map(|entry| entry.entry_type).collect(),
            ),
            vault: self.vault.clone(),
            outbound: self.outbound.clone(),
            metrics: Arc::new(NoMetrics),
            workspaces: self.workspaces.clone(),
            directory: Arc::new(Services::new(
                self.offered.clone(),
                self.switched_off.clone(),
                self.offered_as.clone(),
                self.plugins.clone(),
                self.checks.clone(),
                beside,
            )),
            parts: self.parts.clone(),
            erases: self.erases.clone(),
        })
    }

    /// A service this module registers.
    #[must_use]
    pub fn service<C: Contract + ?Sized>(&self, module: &dyn Module) -> Arc<C> {
        let mut registrar = ServiceRegistrar::default();
        module.services(&mut registrar);
        let mut registrations = registrar.into_registrations().into_iter();
        let registration = registrations.find(|one| one.contract == C::CONTRACT);
        let registration = registration.expect("the module registers this service");
        let built = (registration.factory)(&self.context(module));
        built.get::<C>().expect("the service of this contract")
    }

    /// Sends a request to an operation of this module as this caller, as the host does after it checked the credential. No
    /// guard stands in front: who may call an operation is declared, and the guard has tests of its own.
    pub async fn send(
        &self,
        module: &dyn Module,
        caller: Option<&Principal>,
        mut request: Request<Body>,
    ) -> Response<Body> {
        if let Some(caller) = caller {
            request.extensions_mut().insert(caller.clone());
        }
        let (router, _) = self.operations_of(module);
        router.oneshot(request).await.expect("an answer")
    }

    /// Sends a request through the guard of the server, which decides with these scopes and permissions whether this
    /// caller may call the operation, in the order and with the sentences a client over the network gets.
    pub async fn send_guarded(
        &self,
        module: &dyn Module,
        grants: Grants,
        caller: Option<&Principal>,
        request: Request<Body>,
    ) -> Response<Body> {
        let (router, document) = self.operations_of(module);
        let operations = Operations::of(&document, Some(&module.id()));
        let guard = guarded::guard(grants, caller, self.clock.clone());
        let router = guard.around(router, operations);
        router.oneshot(request).await.expect("an answer")
    }

    /// Sends a request as a page of the web app sends it, from the public address of the host, with the session of its
    /// browser, through the guard of the server: an operation that is not for a browser is unknown there.
    pub async fn send_from_page(
        &self,
        module: &dyn Module,
        grants: Grants,
        caller: Option<&Principal>,
        request: Request<Body>,
    ) -> Response<Body> {
        let page = self.public_url.clone();
        let page = page.unwrap_or_else(|| guarded::PAGE.parse().expect("an address"));
        let request = guarded::from_page(request, page);
        self.send_guarded(module, grants, caller, request).await
    }

    /// The address of the last request an operation of a module got, after the guard: what its handler reads. Nothing
    /// while no request reached an operation.
    pub fn reached(&self) -> Option<Uri> {
        locked(&self.reached).clone()
    }

    /// The operations of a module over its context, and its API document. Each one notes the address it got.
    fn operations_of(&self, module: &dyn Module) -> (Router, utoipa::openapi::OpenApi) {
        let (router, document, _) = module.router().into_parts();
        let reached = Arc::clone(&self.reached);
        let note = move |request: Request<Body>, next: Next| {
            *locked(&reached) = Some(request.uri().clone());
            next.run(request)
        };
        let router = router.route_layer(middleware::from_fn(note));
        (router.with_state(self.context(module)), document)
    }
}

impl std::fmt::Debug for TestHost {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "TestHost({:?})", self.offered)
    }
}

/// What a lock holds, also after a test that failed while it held it.
fn locked<T>(values: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    values.lock().unwrap_or_else(PoisonError::into_inner)
}
