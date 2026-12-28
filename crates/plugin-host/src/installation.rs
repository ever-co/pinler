// SPDX-License-Identifier: Apache-2.0
//! What runs in this installation: the parts of the build, the operator's choice among them, and the order in which
//! they start. No database and no network is needed to find out, so a command line can ask as well.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use ever_pinler_core::contract::{ContractRef, SeamKind};
use ever_pinler_core::env::{ConfigError, DeclaredEnv, Env, Source};
use ever_pinler_core::name::{ModuleId, PartId};
use ever_pinler_core::secret::Secret;
use ever_pinler_module_api::{Module, Report, ServiceRegistrar, ServiceRegistration};
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar, Registration};
use ever_pinler_plugin_api::{Capability, Version};

use crate::order::{activation_order, service_owners};
use crate::registry::{Grant, RegisteredPlugin, Registry};
use crate::report::report_of;

/// The variable that lists the modules of a deployment.
pub const MODULES_VARIABLE: &str = "PINLER_MODULES";

/// Why the server does not start: one line for each reason, all of them at once.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{}", .0.join("\n"))]
pub struct Refusal(pub Vec<String>);

/// A module that runs.
#[derive(Clone)]
pub struct InstalledModule {
    /// Its id.
    pub id: ModuleId,
    /// What it says about itself.
    pub manifest: Arc<Manifest>,
    /// The module.
    pub module: Arc<dyn Module>,
    /// The values of its variables.
    pub env: DeclaredEnv,
}

impl InstalledModule {
    pub(crate) fn services(&self) -> Vec<ServiceRegistration> {
        let mut registrar = ServiceRegistrar::default();
        self.module.services(&mut registrar);
        registrar.into_registrations()
    }
}

impl std::fmt::Debug for InstalledModule {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "InstalledModule({})", self.id)
    }
}

/// A plugin of this installation.
#[derive(Clone)]
pub struct InstalledPlugin {
    /// What it says about itself.
    pub manifest: Arc<Manifest>,
    /// The plugin.
    pub plugin: Arc<dyn Plugin>,
    /// The values of its variables. Empty while one it needs is missing.
    pub env: DeclaredEnv,
    /// The variables it needs and does not have.
    pub missing: Vec<String>,
    /// What it may do.
    pub capabilities: Vec<Capability>,
    /// What it asked for and did not get.
    pub refused: Vec<Capability>,
    registrations: Vec<Registration>,
}

impl InstalledPlugin {
    fn new<S: Source>(entry: &RegisteredPlugin, env: &Env<S>) -> Result<Self, Vec<ConfigError>> {
        let manifest = entry.plugin.manifest();
        let (values, missing) = match env.declared(&manifest.env) {
            Ok(values) => (values, Vec::new()),
            Err(problems) => (DeclaredEnv::default(), only_missing(problems)?),
        };
        let is_granted = |capability: &Capability| match &entry.grant {
            Grant::Everything => true,
            Grant::Only(allowed) => allowed.contains(capability),
        };
        let asked = manifest.capabilities.iter().cloned();
        let (capabilities, refused) = asked.partition(is_granted);
        let mut registrar = Registrar::default();
        entry.plugin.register(&mut registrar);
        Ok(Self {
            manifest: Arc::new(manifest),
            plugin: Arc::clone(&entry.plugin),
            env: values,
            missing,
            capabilities,
            refused,
            registrations: registrar.into_registrations(),
        })
    }

    /// Its id.
    #[must_use]
    pub fn id(&self) -> &PartId {
        &self.manifest.id
    }

    pub(crate) fn registrations(&self) -> &[Registration] {
        &self.registrations
    }

    pub(crate) fn registration(&self, contract: &ContractRef) -> Option<&Registration> {
        let mut registrations = self.registrations.iter();
        registrations.find(|registration| registration.contract == *contract)
    }

    /// The account the operator set in the environment, by the names of its fields. None when no field has a value.
    pub(crate) fn account_of_operator(&self) -> Option<BTreeMap<String, Secret>> {
        let mut account = BTreeMap::new();
        for field in &self.manifest.credentials.fields {
            let Some(variable) = &field.variable else {
                continue;
            };
            let plain = self.env.get(variable).map(Secret::new);
            if let Some(value) = self.env.secret(variable).cloned().or(plain) {
                account.insert(field.name.clone(), value);
            }
        }
        (!account.is_empty()).then_some(account)
    }

    /// Whether what it offers is built once and shared by everybody. A connection works with the account of a workspace,
    /// and a contribution with a form works with what the workspace filled in, so each is built for one use.
    pub(crate) fn is_shared(&self, seam: SeamKind) -> bool {
        match seam {
            SeamKind::Connection => false,
            SeamKind::Contribution => self.manifest.settings.is_empty(),
            SeamKind::Provider | SeamKind::Service => true,
        }
    }

    /// Whether anything it offers would use the account of a workspace.
    pub(crate) fn takes_account(&self) -> bool {
        let has_fields = !self.manifest.credentials.fields.is_empty();
        let mut offered = self.registrations.iter();
        has_fields && offered.any(|one| !self.is_shared(one.seam))
    }

    /// The variables without which it works for nobody, in words that follow its name.
    fn lacks_variables(&self) -> Option<String> {
        if self.missing.is_empty() {
            return None;
        }
        Some(format!("needs {}", self.missing.join(", ")))
    }

    /// What keeps it from working for the whole installation, in words that follow its name.
    pub(crate) fn lacks(&self) -> Option<String> {
        if let Some(lack) = self.lacks_variables() {
            return Some(lack);
        }
        let account = self.account_of_operator().unwrap_or_default();
        let filled: BTreeSet<&str> = account.keys().map(String::as_str).collect();
        if self.manifest.credentials.is_complete(&filled) {
            return None;
        }
        let fields = self.manifest.credentials.fields.iter();
        let empty = fields.filter(|field| !filled.contains(field.name.as_str()));
        let variables: Vec<&str> = empty
            .filter_map(|field| field.variable.as_deref())
            .collect();
        if variables.is_empty() {
            return Some("has no account".to_owned());
        }
        Some(format!("has no account; set {}", variables.join(", ")))
    }
}

impl std::fmt::Debug for InstalledPlugin {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "InstalledPlugin({})", self.manifest.id)
    }
}

fn only_missing(problems: Vec<ConfigError>) -> Result<Vec<String>, Vec<ConfigError>> {
    let names = problems.iter().filter_map(|problem| match problem {
        ConfigError::Missing(name) => Some(name.clone()),
        _ => None,
    });
    let names: Vec<String> = names.collect();
    if names.len() == problems.len() {
        return Ok(names);
    }
    Err(problems)
}

/// The parts that run, and how they fit together.
#[derive(Debug, Clone)]
pub struct Installation {
    modules: Vec<InstalledModule>,
    plugins: Vec<InstalledPlugin>,
    chosen: BTreeMap<ContractRef, PartId>,
    /// The contracts whose plugin the operator named, instead of leaving the choice to the host.
    named: BTreeSet<ContractRef>,
    left_out: Vec<Arc<Manifest>>,
    resting: Vec<InstalledModule>,
    /// What the operator trusts beside the public authorities, each as DER.
    certificates: Arc<[Vec<u8>]>,
}

impl Installation {
    /// Reads the operator's choice and checks that everything that runs has what it needs.
    pub fn of<S: Source>(
        registry: &Registry,
        env: &Env<S>,
        platform: &Version,
    ) -> Result<Self, Refusal> {
        refuse(registry.problems(platform))?;
        let mut problems = Vec::new();
        let (modules, resting) = modules(registry, env, &mut problems);
        let plugins = plugins(registry, env, &mut problems);
        let chosen = providers(&plugins, env, &mut problems);
        let is_named = |contract: &&ContractRef| {
            let named = env.optional(&contract.provider_variable());
            named.is_ok_and(|name| name.is_some())
        };
        let named = chosen.keys().filter(is_named).cloned().collect();
        let installation = Self {
            modules,
            plugins,
            chosen,
            named,
            left_out: resting.iter().map(|one| one.manifest.clone()).collect(),
            resting,
            certificates: Arc::default(),
        };
        problems.extend(installation.contested_services());
        problems.extend(installation.unmet_requirements());
        refuse(problems)?;
        installation.in_order()
    }

    /// With the certificates the operator trusts beside the public ones, each as DER. The guarded client trusts them by
    /// itself; the plugins that open an encrypted connection of their own get them from here.
    #[must_use]
    pub fn trusting(mut self, certificates: impl Into<Arc<[Vec<u8>]>>) -> Self {
        self.certificates = certificates.into();
        self
    }

    /// See [`Installation::trusting`].
    pub(crate) fn certificates(&self) -> Arc<[Vec<u8>]> {
        Arc::clone(&self.certificates)
    }

    /// The modules that run, each after the ones it requires.
    #[must_use]
    pub fn modules(&self) -> &[InstalledModule] {
        &self.modules
    }

    /// The plugins of the build.
    #[must_use]
    pub fn plugins(&self) -> &[InstalledPlugin] {
        &self.plugins
    }

    /// The modules of the build the operator left out.
    #[must_use]
    pub fn left_out(&self) -> &[Arc<Manifest>] {
        &self.left_out
    }

    /// The same modules. None of them runs. What they kept while they did can still be exported, moved and erased.
    #[must_use]
    pub fn resting(&self) -> &[InstalledModule] {
        &self.resting
    }

    /// Every module of the build: first those that run, each after the ones it requires, then those the operator left out.
    pub(crate) fn every_module(&self) -> impl DoubleEndedIterator<Item = &InstalledModule> {
        self.modules.iter().chain(&self.resting)
    }

    /// The plugin that fills a contract of which an installation has one.
    #[must_use]
    pub fn chosen(&self, contract: &ContractRef) -> Option<&PartId> {
        self.chosen.get(contract)
    }

    /// Whether this installation does not start without its plugin for this contract: the operator named one, or a
    /// running part requires the contract.
    pub(crate) fn is_needed(&self, contract: &ContractRef) -> bool {
        let mut parts = self.parts_in_use();
        self.named.contains(contract) || parts.any(|part| part.requires.contains(contract))
    }

    /// The modules that run, and the plugins that do something for them.
    fn parts_in_use(&self) -> impl Iterator<Item = &Arc<Manifest>> {
        let modules = self.modules.iter().map(|module| &module.manifest);
        let plugins = self.plugins.iter().filter(|plugin| self.is_used(plugin));
        modules.chain(plugins.map(|plugin| &plugin.manifest))
    }

    /// The manifest of a module or a plugin of this installation.
    #[must_use]
    pub fn manifest(&self, part: &PartId) -> Option<&Arc<Manifest>> {
        self.manifests().find(|manifest| manifest.id == *part)
    }

    /// The manifests of everything that is there, modules first.
    pub fn manifests(&self) -> impl Iterator<Item = &Arc<Manifest>> {
        let modules = self.modules.iter().map(|module| &module.manifest);
        modules.chain(self.plugins.iter().map(|plugin| &plugin.manifest))
    }

    /// What runs here, as far as it is known without starting it.
    #[must_use]
    pub fn report(&self) -> Report {
        report_of(self, |plugin, contract, seam| {
            self.why_idle(plugin, contract, seam)
        })
    }

    /// Why a plugin does nothing for a contract it offers.
    pub(crate) fn why_idle(
        &self,
        plugin: &InstalledPlugin,
        contract: &ContractRef,
        seam: SeamKind,
    ) -> Option<String> {
        match seam {
            SeamKind::Contribution if plugin.is_shared(seam) => plugin.lacks(),
            SeamKind::Contribution => plugin.lacks_variables(),
            SeamKind::Provider if self.chosen(contract) != Some(plugin.id()) => {
                let variable = contract.provider_variable();
                let lack = plugin.lacks();
                Some(lack.unwrap_or_else(|| format!("{variable} does not name it")))
            }
            SeamKind::Provider | SeamKind::Connection | SeamKind::Service => None,
        }
    }

    pub(crate) fn plugin(&self, id: &PartId) -> Option<&InstalledPlugin> {
        self.plugins.iter().find(|plugin| plugin.id() == id)
    }

    /// The running modules that do not work without this one.
    pub(crate) fn needed_by(&self, part: &PartId) -> Vec<&Manifest> {
        let owners = service_owners(self.modules.iter().map(|module| module.manifest.as_ref()));
        let needs_it = |manifest: &&Manifest| {
            let mut required = manifest.requires.iter();
            manifest.id != *part && required.any(|contract| owners.get(contract) == Some(part))
        };
        let manifests = self.modules.iter().map(|module| module.manifest.as_ref());
        manifests.filter(needs_it).collect()
    }

    fn contested_services(&self) -> Vec<String> {
        let mut owners: BTreeMap<&ContractRef, Vec<&str>> = BTreeMap::new();
        for module in &self.modules {
            for provided in &module.manifest.provides {
                if provided.seam == SeamKind::Service {
                    let owners = owners.entry(&provided.contract).or_default();
                    owners.push(module.id.as_str());
                }
            }
        }
        let contested = owners.into_iter().filter(|(_, owners)| owners.len() > 1);
        contested
            .map(|(contract, owners)| format!("{} all offer {contract}", owners.join(", ")))
            .collect()
    }

    /// What the running parts require and nobody offers.
    fn unmet_requirements(&self) -> Vec<String> {
        let mut problems = Vec::new();
        for manifest in self.parts_in_use() {
            for contract in &manifest.requires {
                if !self.offers(contract) {
                    let hint = self.who_could_offer(contract);
                    problems.push(format!("{} requires {contract}{hint}", manifest.id));
                }
            }
        }
        problems
    }

    /// A plugin nobody chose needs nothing.
    fn is_used(&self, plugin: &InstalledPlugin) -> bool {
        let mut provided = plugin.manifest.provides.iter();
        provided.any(|provided| match provided.seam {
            SeamKind::Provider => self.chosen(&provided.contract) == Some(plugin.id()),
            _ => true,
        })
    }

    fn offers(&self, contract: &ContractRef) -> bool {
        if self.chosen.contains_key(contract) {
            return true;
        }
        self.manifests().any(|manifest| {
            let mut provided = manifest.provides.iter();
            provided.any(|provided| {
                provided.contract == *contract && provided.seam != SeamKind::Provider
            })
        })
    }

    fn who_could_offer(&self, contract: &ContractRef) -> String {
        let offers = |manifest: &Manifest| {
            let mut provided = manifest.provides.iter();
            provided.any(|provided| provided.contract == *contract)
        };
        if let Some(module) = self.left_out.iter().find(|manifest| offers(manifest)) {
            let id = &module.id;
            return format!(", which the module {id} offers and {MODULES_VARIABLE} leaves out");
        }
        let plugins = self
            .plugins
            .iter()
            .filter(|plugin| offers(&plugin.manifest));
        let names: Vec<&str> = plugins.map(|plugin| plugin.id().as_str()).collect();
        if names.is_empty() {
            return ", which nothing in this build offers".to_owned();
        }
        let variable = contract.provider_variable();
        let names = names.join(", ");
        format!(", and no plugin is set up for it; choose one with {variable}: {names}")
    }

    fn in_order(mut self) -> Result<Self, Refusal> {
        let manifests: Vec<&Manifest> = self
            .modules
            .iter()
            .map(|module| module.manifest.as_ref())
            .collect();
        let order = activation_order(&manifests).map_err(|circle| {
            let names: Vec<&str> = circle.iter().map(PartId::as_str).collect();
            let names = names.join(", ");
            Refusal(vec![format!("these modules require each other: {names}")])
        })?;
        self.modules = order
            .into_iter()
            .map(|place| self.modules[place].clone())
            .collect();
        Ok(self)
    }
}

pub(crate) fn refuse(problems: Vec<String>) -> Result<(), Refusal> {
    if problems.is_empty() {
        return Ok(());
    }
    Err(Refusal(problems))
}

fn modules<S: Source>(
    registry: &Registry,
    env: &Env<S>,
    problems: &mut Vec<String>,
) -> (Vec<InstalledModule>, Vec<InstalledModule>) {
    let wanted = env.list(MODULES_VARIABLE).unwrap_or_default();
    let all = registry.modules();
    for name in &wanted {
        if !all.iter().any(|module| module.id().as_str() == name) {
            let problem = format!("{MODULES_VARIABLE} names {name}, which is not in this build");
            problems.push(problem);
        }
    }
    let mut running = Vec::new();
    let mut resting = Vec::new();
    for module in all {
        let manifest = Arc::new(module.manifest());
        let id = module.id();
        let is_wanted = wanted.is_empty() || wanted.iter().any(|name| name == id.as_str());
        let values = env.declared(&manifest.env).unwrap_or_else(|errors| {
            if is_wanted {
                problems.extend(errors.iter().map(|error| format!("{id}: {error}")));
            }
            DeclaredEnv::default()
        });
        if is_wanted {
            let refused = module.settings_problems(&values).into_iter();
            problems.extend(refused.map(|problem| format!("{id}: {problem}")));
        }
        let installed = InstalledModule {
            id,
            manifest,
            module: Arc::clone(module),
            env: values,
        };
        if is_wanted {
            running.push(installed);
        } else {
            resting.push(installed);
        }
    }
    (running, resting)
}

fn plugins<S: Source>(
    registry: &Registry,
    env: &Env<S>,
    problems: &mut Vec<String>,
) -> Vec<InstalledPlugin> {
    let mut plugins = Vec::new();
    for entry in registry.plugins() {
        match InstalledPlugin::new(entry, env) {
            Ok(plugin) => plugins.push(plugin),
            Err(errors) => {
                let id = entry.plugin.manifest().id;
                problems.extend(errors.iter().map(|error| format!("{id}: {error}")));
            }
        }
    }
    plugins
}

/// The plugin for every contract of which an installation has one.
fn providers<S: Source>(
    plugins: &[InstalledPlugin],
    env: &Env<S>,
    problems: &mut Vec<String>,
) -> BTreeMap<ContractRef, PartId> {
    let mut candidates: BTreeMap<&ContractRef, Vec<&InstalledPlugin>> = BTreeMap::new();
    for plugin in plugins {
        for provided in &plugin.manifest.provides {
            if provided.seam == SeamKind::Provider {
                candidates
                    .entry(&provided.contract)
                    .or_default()
                    .push(plugin);
            }
        }
    }
    let mut chosen = BTreeMap::new();
    for (contract, candidates) in candidates {
        match provider(contract, &candidates, env) {
            Ok(Some(plugin)) => {
                chosen.insert(contract.clone(), plugin.id().clone());
            }
            Ok(None) => {}
            Err(problem) => problems.push(problem),
        }
    }
    chosen
}

/// The plugin the operator named, or the only one that is set up. One that only pretends is never taken unnamed.
fn provider<'a, S: Source>(
    contract: &ContractRef,
    candidates: &[&'a InstalledPlugin],
    env: &Env<S>,
) -> Result<Option<&'a InstalledPlugin>, String> {
    let variable = contract.provider_variable();
    let names = |plugins: &[&InstalledPlugin]| {
        let names: Vec<&str> = plugins.iter().map(|plugin| plugin.id().as_str()).collect();
        names.join(", ")
    };
    let wanted = env.optional(&variable).map_err(|error| error.to_string())?;
    if let Some(wanted) = wanted {
        let is_wanted = |plugin: &&&InstalledPlugin| {
            let manifest = &plugin.manifest;
            manifest.id.as_str() == wanted || manifest.saved_id() == wanted
        };
        let Some(plugin) = candidates.iter().find(is_wanted) else {
            let names = names(candidates);
            return Err(format!(
                "{variable} names {wanted}, which does not offer {contract}; these do: {names}"
            ));
        };
        if let Some(lack) = plugin.lacks() {
            return Err(format!("{variable} names {}, which {lack}", plugin.id()));
        }
        return Ok(Some(plugin));
    }
    let is_ready = |plugin: &&&InstalledPlugin| !plugin.manifest.fake && plugin.lacks().is_none();
    let ready: Vec<&InstalledPlugin> = candidates.iter().filter(is_ready).copied().collect();
    match ready.as_slice() {
        [] => Ok(None),
        [plugin] => Ok(Some(plugin)),
        _ => Err(format!(
            "several plugins offer {contract}: {}; choose one with {variable}",
            names(&ready)
        )),
    }
}
