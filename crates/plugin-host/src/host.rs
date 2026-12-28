// SPDX-License-Identifier: Apache-2.0
//! The running host: it builds what plugins and modules offer, hands each part what it may have, and answers for every
//! workspace what is on.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, OnceLock, Weak};

use ever_pinler_core::async_trait;
use ever_pinler_core::clock::Clock;
use ever_pinler_core::contract::{AnyContract, Contract, ContractRef, SeamKind};
use ever_pinler_core::id::IdGenerator;
use ever_pinler_core::name::{ModuleId, PartId};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::{Db, DbErr};
use ever_pinler_events::{Audience, AuditLog, ModuleAudit, ModuleEvents, Outbox};
use ever_pinler_http::{ApiResult, ModuleSwitches};
use ever_pinler_jobs::{JobQueue, ModuleJobs, Switches};
use ever_pinler_metrics::Metrics;
use ever_pinler_module_api::{
    ContextParts, Installed, Module, ModuleContext, Neighbour, Report, Unavailable, Workspaces,
    tools_of,
};
use ever_pinler_plugin_api::manifest::{Layer, Manifest};
use ever_pinler_plugin_api::outbound::Outbound;
use ever_pinler_plugin_api::wire::Wires;
use ever_pinler_vault::Vault;
use url::Url;

use crate::build::NotBuilt;
use crate::directory::DirectoryLink;
use crate::erases::ErasesLink;
use crate::installation::{Installation, InstalledModule, InstalledPlugin, Refusal, refuse};
use crate::parts::PartsLink;
use crate::records::{PartRecords, SavedParts};
use crate::report::report_of;

/// What the host works with.
#[expect(
    missing_debug_implementations,
    reason = "its parts are services, not values"
)]
pub struct HostParts {
    /// The database.
    pub db: Db,
    /// The time.
    pub clock: Arc<dyn Clock>,
    /// New ids.
    pub ids: Arc<dyn IdGenerator>,
    /// The address people open Pinler at, when the operator set one.
    pub public_url: Option<Url>,
    /// The table of jobs.
    pub jobs: Arc<dyn JobQueue>,
    /// The table of events.
    pub outbox: Arc<dyn Outbox>,
    /// The table of audit entries.
    pub audit: Arc<dyn AuditLog>,
    /// Sealing.
    pub vault: Arc<dyn Vault>,
    /// The guarded client.
    pub outbound: Arc<dyn Outbound>,
    /// Encrypted connections that carry no HTTP. Plugins alone get them, with `net.tcp`; no module does.
    pub wires: Arc<dyn Wires>,
    /// Measurements.
    pub metrics: Arc<dyn Metrics>,
    /// The list of workspaces.
    pub workspaces: Arc<dyn Workspaces>,
    /// What workspaces saved about parts.
    pub records: Arc<dyn PartRecords>,
}

/// An implementation the host built once and shares.
pub(crate) struct Offered {
    pub(crate) part: PartId,
    pub(crate) seam: SeamKind,
    pub(crate) built: AnyContract,
}

/// Everything the directory and the handles of plugins need. The host holds it; modules and plugins only point at it,
/// so it goes away with the server.
pub(crate) struct Core {
    pub(crate) installation: Installation,
    pub(crate) records: Arc<dyn PartRecords>,
    pub(crate) vault: Arc<dyn Vault>,
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) outbound: Arc<dyn Outbound>,
    pub(crate) wires: Arc<dyn Wires>,
    pub(crate) link: Weak<Self>,
    /// Parts no workspace can switch off.
    locked: BTreeSet<PartId>,
    offered: OnceLock<Vec<Offered>>,
    installed: OnceLock<Arc<Installed>>,
    /// What the running modules work with. They hold the core weakly, so nothing keeps itself alive here.
    contexts: OnceLock<BTreeMap<ModuleId, ModuleContext>>,
    /// Of the modules the operator left out.
    resting: OnceLock<BTreeMap<ModuleId, ModuleContext>>,
}

/// The host of a running server.
pub struct Host {
    core: Arc<Core>,
    contexts: BTreeMap<ModuleId, ModuleContext>,
    /// Of the modules the operator left out.
    resting: BTreeMap<ModuleId, ModuleContext>,
}

/// Why plugins do nothing for contracts they offer.
type Idle = BTreeMap<(PartId, ContractRef), String>;

impl Host {
    /// Builds every provider, contribution and service. It refuses when a plugin the operator named, or one that a
    /// module does not work without, is not set up, when a value of the plugin that fills a contract is of no use, or
    /// when a part fails while it is built.
    pub fn start(installation: Installation, parts: &HostParts) -> Result<Self, Refusal> {
        let locked = locked_parts(&installation);
        let core = Arc::new_cyclic(|link| Core {
            installation,
            records: Arc::clone(&parts.records),
            vault: Arc::clone(&parts.vault),
            clock: Arc::clone(&parts.clock),
            outbound: Arc::clone(&parts.outbound),
            wires: Arc::clone(&parts.wires),
            link: Weak::clone(link),
            locked,
            offered: OnceLock::new(),
            installed: OnceLock::new(),
            contexts: OnceLock::new(),
            resting: OnceLock::new(),
        });
        refuse(core.unknown_wishes())?;

        let mut start = Start::default();
        for plugin in core.installation.plugins() {
            start.plugin(&core, plugin);
        }
        let mut contexts = BTreeMap::new();
        for module in core.installation.modules() {
            let context = context_of(module, parts, &core);
            start.module(module, &context);
            contexts.insert(module.id.clone(), context);
        }
        let resting = core.installation.resting().iter();
        let resting = resting.map(|module| (module.id.clone(), context_of(module, parts, &core)));
        let resting: BTreeMap<_, _> = resting.collect();
        refuse(start.problems)?;
        core.offered.get_or_init(|| start.offered);
        let installed = installed(&core.installation, &start.idle);
        core.installed.get_or_init(|| Arc::new(installed));
        core.contexts.get_or_init(|| contexts.clone());
        core.resting.get_or_init(|| resting.clone());
        Ok(Self {
            core,
            contexts,
            resting,
        })
    }

    /// Asks every module that runs what else stops the start, now that every part is there. The server calls it before it
    /// takes a request or a job.
    pub async fn check_start(&self) -> Result<(), Refusal> {
        let mut problems = Vec::new();
        for module in self.core.installation.modules() {
            let Some(context) = self.contexts.get(&module.id) else {
                continue;
            };
            let found = module.module.start_problems(context).await.into_iter();
            problems.extend(found.map(|problem| format!("{}: {problem}", module.id)));
        }
        refuse(problems)
    }

    /// What the operator should know about the plugins that work for the whole installation, one line for each that has
    /// something to say. The server writes it into its log at the start.
    #[must_use]
    pub fn advice(&self) -> Vec<String> {
        let offered = self.core.offered().iter();
        let working: BTreeSet<&PartId> = offered.map(|one| &one.part).collect();
        let plugins = self.core.installation.plugins().iter();
        let plugins = plugins.filter(|plugin| working.contains(plugin.id()));
        let advice = plugins.filter_map(|plugin| {
            let handle = self.core.handle(plugin, None).ok()?;
            let advice = plugin.plugin.advice(&handle)?;
            Some(format!("{}: {advice}", plugin.id()))
        });
        advice.collect()
    }

    /// What runs.
    #[must_use]
    pub fn installation(&self) -> &Installation {
        &self.core.installation
    }

    /// What a module works with.
    #[must_use]
    pub fn context(&self, module: &ModuleId) -> Option<&ModuleContext> {
        self.contexts.get(module)
    }

    /// Every module of the build with its context, for the life of its data: first the modules that run, each after the ones
    /// it requires, then those the operator left out.
    pub fn every_module(&self) -> impl Iterator<Item = (&InstalledModule, &ModuleContext)> {
        let running = self.core.installation.modules().iter();
        let running = running.filter_map(|module| Some((module, self.contexts.get(&module.id)?)));
        let resting = self.core.installation.resting().iter();
        let resting = resting.filter_map(|module| Some((module, self.resting.get(&module.id)?)));
        running.chain(resting)
    }

    /// What runs, who fills each contract, and what does nothing and why.
    #[must_use]
    pub fn report(&self) -> Report {
        self.core.installed().report.clone()
    }

    /// The one implementation of a contract this installation works with, for the parts of a server that are no module.
    pub async fn service<C: Contract + ?Sized>(&self) -> Result<Arc<C>, Unavailable> {
        let found = self.core.one(&C::CONTRACT, None).await?;
        let found = found.get::<C>();
        found.ok_or_else(|| Unavailable::failed("the host answered with another contract"))
    }

    /// Every module that offers a contract filled by many, whether a workspace switched it on or not, for the parts of
    /// a server that are no module. Whoever uses one asks about the switch of its workspace.
    #[must_use]
    pub fn contributions<C: Contract + ?Sized>(&self) -> Vec<(PartId, Arc<C>)> {
        let offered = self.core.offered().iter();
        let of_contract = offered.filter(|one| one.seam == SeamKind::Contribution);
        let found = of_contract.filter_map(|one| Some((one.part.clone(), one.built.get::<C>()?)));
        found.collect()
    }

    /// Whether a part is on for a workspace. The one answer to this question: a route, a job, an event, the list of
    /// tools and a service all ask here. A part that does not run is off for everybody.
    pub async fn is_on(&self, scope: &TenantScope, part: &PartId) -> Result<bool, DbErr> {
        self.core.is_on(scope, part).await
    }
}

#[async_trait]
impl ModuleSwitches for Host {
    async fn is_on(&self, module: &ModuleId, scope: Option<&TenantScope>) -> ApiResult<bool> {
        let part = PartId::from(module.clone());
        match scope {
            Some(scope) => Ok(self.core.is_on(scope, &part).await?),
            None => Ok(self.contexts.contains_key(module)),
        }
    }
}

#[async_trait]
impl Switches for Host {
    async fn is_on(&self, scope: &TenantScope, module: &ModuleId) -> Result<bool, DbErr> {
        self.core.is_on(scope, &PartId::from(module.clone())).await
    }
}

impl std::fmt::Debug for Host {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "Host({:?})", self.contexts.keys())
    }
}

/// What comes together while the host starts.
#[derive(Default)]
struct Start {
    offered: Vec<Offered>,
    idle: Idle,
    problems: Vec<String>,
}

impl Start {
    /// Builds what a plugin offers to the whole installation. What depends on a workspace is built for each use instead.
    fn plugin(&mut self, core: &Core, plugin: &InstalledPlugin) {
        let id = plugin.id();
        for registration in plugin.registrations() {
            let (contract, seam) = (&registration.contract, registration.seam);
            if !matches!(seam, SeamKind::Contribution | SeamKind::Provider) {
                continue;
            }
            let key = (id.clone(), contract.clone());
            if let Some(why) = core.installation.why_idle(plugin, contract, seam) {
                self.idle.insert(key, why);
                continue;
            }
            if !plugin.is_shared(seam) {
                continue;
            }
            let is_provider = seam == SeamKind::Provider;
            let is_needed = is_provider && core.installation.is_needed(contract);
            match core.build(plugin, registration, None) {
                Ok(built) => self.offered.push(Offered {
                    part: id.clone(),
                    seam,
                    built,
                }),
                Err(NotBuilt::NotSetUp(why)) if !is_needed => {
                    self.idle.insert(key, why);
                }
                Err(NotBuilt::SetUpWrong(why)) if !is_provider => {
                    self.idle.insert(key, why);
                }
                Err(
                    NotBuilt::NotSetUp(why) | NotBuilt::SetUpWrong(why) | NotBuilt::Broken(why),
                ) => {
                    self.problems.push(format!("{id}: {why}"));
                }
            }
        }
    }

    fn module(&mut self, module: &InstalledModule, context: &ModuleContext) {
        for registration in module.services() {
            let mut provided = module.manifest.provides.iter();
            let provided = provided.find(|one| one.contract == registration.contract);
            self.offered.push(Offered {
                part: module.manifest.id.clone(),
                seam: provided.map_or(SeamKind::Service, |one| one.seam),
                built: (registration.factory)(context),
            });
        }
    }
}

impl Core {
    /// What was built once and is shared. Empty until the host has started.
    pub(crate) fn offered(&self) -> &[Offered] {
        self.offered.get().map_or(&[], Vec::as_slice)
    }

    /// What runs here. Empty until the host has started.
    pub(crate) fn installed(&self) -> Arc<Installed> {
        self.installed.get().cloned().unwrap_or_default()
    }

    /// Every module that runs, and whether it is on for the workspace.
    pub(crate) async fn neighbours(
        &self,
        scope: &TenantScope,
    ) -> Result<Vec<Neighbour>, Unavailable> {
        let saved = self.records.saved(scope).await?;
        let contexts = self.contexts.get();
        let modules = self.installation.modules().iter();
        let neighbours = modules.filter_map(|one| {
            let cx = contexts?.get(&one.id)?.clone();
            let on = self.is_on_with(&one.manifest, &saved);
            Some(Neighbour::new(Arc::clone(&one.module), cx, on))
        });
        Ok(neighbours.collect())
    }

    /// Every module of the build with its context, whoever switched it off. Nobody asks here whether it is on.
    pub(crate) fn everyone(&self) -> Vec<Neighbour> {
        let contexts = [&self.contexts, &self.resting].map(OnceLock::get);
        let everyone = self.installation.every_module().filter_map(|one| {
            let mut contexts = contexts.iter().flatten();
            let cx = contexts.find_map(|contexts| contexts.get(&one.id))?;
            Some(Neighbour::new(Arc::clone(&one.module), cx.clone(), true))
        });
        everyone.collect()
    }

    /// Whether no workspace can switch it off.
    pub(crate) fn is_locked(&self, part: &PartId) -> bool {
        self.locked.contains(part)
    }

    /// Whether it is on, when this is what the workspace saved.
    pub(crate) fn is_on_with(&self, manifest: &Manifest, saved: &SavedParts) -> bool {
        if self.is_locked(&manifest.id) {
            return true;
        }
        let chosen = saved.get(&manifest.id).and_then(|part| part.on);
        chosen.unwrap_or(is_on_unless_changed(manifest.layer))
    }

    pub(crate) async fn is_on(&self, scope: &TenantScope, part: &PartId) -> Result<bool, DbErr> {
        let Some(manifest) = self.installation.manifest(part) else {
            return Ok(false);
        };
        if self.is_locked(part) {
            return Ok(true);
        }
        let saved = self.records.saved(scope).await?;
        Ok(self.is_on_with(manifest, &saved))
    }
}

/// Whether a part is on where nobody chose. A server of somebody else starts switched off.
const fn is_on_unless_changed(layer: Layer) -> bool {
    match layer {
        Layer::Compiled | Layer::OperatorModule => true,
        Layer::Endpoint => false,
    }
}

/// The parts that are on for everybody: those that say so, those a running module does not work without, and the plugins
/// the operator chose for the whole installation.
fn locked_parts(installation: &Installation) -> BTreeSet<PartId> {
    let is_locked = |manifest: &Manifest| {
        let mut provided = manifest.provides.iter();
        let is_chosen =
            provided.any(|one| installation.chosen(&one.contract) == Some(&manifest.id));
        let is_needed = !installation.needed_by(&manifest.id).is_empty();
        manifest.always_on || is_chosen || is_needed
    };
    let manifests = installation.manifests();
    manifests
        .filter(|manifest| is_locked(manifest))
        .map(|manifest| manifest.id.clone())
        .collect()
}

fn installed(installation: &Installation, idle: &Idle) -> Installed {
    let report = report_of(installation, |plugin, contract, _| {
        let key = (plugin.id().clone(), contract.clone());
        idle.get(&key).cloned()
    });
    let modules = || installation.modules().iter().map(|one| one.module.as_ref());
    Installed {
        report,
        tools: modules().flat_map(|module| tools_of(module).0).collect(),
        scopes: modules().flat_map(Module::scopes).collect(),
        permissions: modules().flat_map(Module::permissions).collect(),
    }
}

fn context_of(module: &InstalledModule, parts: &HostParts, core: &Core) -> ModuleContext {
    let id = || module.id.clone();
    let declared = &module.module;
    let kinds = declared.jobs().into_iter().map(|job| job.kind);
    let events = declared.events().into_iter().map(|event| event.event_type);
    let entries = declared.audit_entries().into_iter();
    let sent = ModuleEvents::new(
        Arc::clone(&parts.outbox),
        id(),
        events.collect(),
        Arc::clone(&parts.clock),
        Arc::clone(&parts.ids),
    );
    let mut listeners = declared.listeners().into_iter();
    let hears = listeners.any(|listener| listener.audience == Audience::Webhooks);
    ModuleContext::new(ContextParts {
        module: id(),
        db: parts.db.clone(),
        clock: Arc::clone(&parts.clock),
        ids: Arc::clone(&parts.ids),
        env: module.env.clone(),
        public_url: parts.public_url.clone(),
        jobs: ModuleJobs::new(Arc::clone(&parts.jobs), id(), kinds.collect()),
        events: if hears { sent.hearing() } else { sent },
        audit: ModuleAudit::new(
            Arc::clone(&parts.audit),
            id(),
            entries.map(|entry| entry.entry_type).collect(),
        ),
        vault: Arc::clone(&parts.vault),
        outbound: Arc::clone(&parts.outbound),
        metrics: Arc::clone(&parts.metrics),
        workspaces: Arc::clone(&parts.workspaces),
        directory: Arc::new(DirectoryLink(Weak::clone(&core.link))),
        parts: Arc::new(PartsLink(Weak::clone(&core.link))),
        erases: Arc::new(ErasesLink(Weak::clone(&core.link))),
    })
}
