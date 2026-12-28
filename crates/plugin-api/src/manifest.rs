// SPDX-License-Identifier: Apache-2.0
//! The manifest: what a module or a plugin says about itself. It is the same for a crate in this program, a module of
//! an operator and an endpoint on another server, and it is plain data, so it can be read before anything runs.

use std::collections::BTreeSet;

use ever_pinler_core::capability::{Capability, HostRule, TcpRule};
use ever_pinler_core::contract::{ContractRef, SeamKind};
use ever_pinler_core::env::EnvVar;
use ever_pinler_core::name::{ModuleId, PartId, PluginId};
use schemars::JsonSchema;
use semver::{Version, VersionReq};
use serde::{Deserialize, Serialize};

use crate::settings::{CredentialsSchema, Field, SettingsSchema};
use crate::wire::MAIL_PORTS;

/// The version of the manifest's own format.
pub const MANIFEST_FORMAT: u16 = 1;

/// Whether a part is a module or a plugin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PartKind {
    /// It owns tables and routes.
    Module,
    /// It fills contracts and owns no table.
    Plugin,
}

/// How settled a part is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// It may still change.
    Preview,
    /// It is ready to build on.
    #[default]
    Stable,
    /// It works, and something else takes its place.
    Retiring,
}

/// Where the code of a part comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Layer {
    /// It was compiled into this program.
    #[default]
    Compiled,
    /// A file the operator installed.
    OperatorModule,
    /// Another server the operator named.
    Endpoint,
}

/// Who answers for a part.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Trust {
    /// It belongs to Pinler.
    #[default]
    FirstParty,
    /// The operator of this installation chose it.
    Operator,
    /// Somebody else made it.
    ThirdParty,
}

/// How calls reach a part.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Transport {
    /// A function call in this program.
    #[default]
    Builtin,
    /// Over HTTP.
    Http,
    /// Through a tool server.
    Mcp,
    /// Into a sandbox.
    Wasm,
}

/// Which calls of an offer cost money.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Metering {
    /// None.
    #[default]
    Free,
    /// One run counts as one call, however much it does.
    PerRun,
    /// Every call it makes counts. The plugin says before the run how many it plans.
    PerCall,
}

/// One thing a plugin offers within a contract, for example one kind of research with its own form.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Offer {
    /// Its stable key, which saved work names.
    pub key: String,
    /// What a person reads in a list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// What it does.
    pub description: String,
    /// What a person fills in.
    #[serde(default)]
    pub fields: SettingsSchema,
    /// The fields that tell one sample from another when results are compared over time.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sample_fields: Vec<String>,
    /// What it costs.
    #[serde(default)]
    pub metering: Metering,
    /// Whether it runs only when a person chose it, as a page rule that the site audit offers in a list.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub opt_in: bool,
}

impl Offer {
    /// An offer that costs nothing and asks nothing.
    #[must_use]
    pub fn new(key: impl Into<String>, description: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            title: None,
            description: description.into(),
            fields: SettingsSchema::default(),
            sample_fields: Vec::new(),
            metering: Metering::Free,
            opt_in: false,
        }
    }

    /// It runs only when a person chose it.
    #[must_use]
    pub const fn opt_in(mut self) -> Self {
        self.opt_in = true;
        self
    }

    /// With a title.
    #[must_use]
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// With this form.
    #[must_use]
    pub fn fields(mut self, fields: Vec<Field>) -> Self {
        self.fields = SettingsSchema::new(fields);
        self
    }

    /// With the fields that name a sample.
    #[must_use]
    pub fn sample_fields(mut self, names: &[&str]) -> Self {
        self.sample_fields = names.iter().map(|name| (*name).to_owned()).collect();
        self
    }

    /// With what it costs.
    #[must_use]
    pub const fn metering(mut self, metering: Metering) -> Self {
        self.metering = metering;
        self
    }
}

/// A contract a part fills.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Provided {
    /// The contract.
    pub contract: ContractRef,
    /// How many implementations of it work side by side.
    pub seam: SeamKind,
    /// What it offers within the contract, when the contract has such a list.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub offers: Vec<Offer>,
    /// Sets of credentials that are each enough for this contract alone, where it needs less than the whole account:
    /// the list of the properties of an account needs its sign-in, and not yet the property a person takes from it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub enough: Vec<Vec<String>>,
}

/// What a module or a plugin says about itself.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Manifest {
    /// The version of this format.
    pub format: u16,
    /// Module or plugin.
    pub kind: PartKind,
    /// Its id, unique in an installation.
    pub id: PartId,
    /// The id saved data names it by, when that one is older than `id`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stored_id: Option<String>,
    /// Its name for people.
    pub title: String,
    /// What it does, in a sentence.
    pub summary: String,
    /// Its own version.
    pub version: Version,
    /// The versions of the platform it was built for.
    #[schemars(with = "String")]
    pub platform: VersionReq,
    /// How settled it is.
    #[serde(default)]
    pub phase: Phase,
    /// Where its code comes from.
    #[serde(default)]
    pub layer: Layer,
    /// Who answers for it.
    #[serde(default)]
    pub trust: Trust,
    /// How calls reach it.
    #[serde(default)]
    pub transport: Transport,
    /// Whether it only pretends, for tests and demonstrations.
    #[serde(default)]
    pub fake: bool,
    /// Whether no workspace can switch it off, because the page that switches things on is its own.
    #[serde(default)]
    pub always_on: bool,
    /// The contracts it fills.
    #[serde(default)]
    pub provides: Vec<Provided>,
    /// The contracts it does not work without. The server refuses to start when one has no implementation.
    #[serde(default)]
    pub requires: Vec<ContractRef>,
    /// The contracts it uses when they are there.
    #[serde(default)]
    pub uses: Vec<ContractRef>,
    /// The contracts of a module that other parts may fill.
    #[serde(default)]
    pub extensible_contracts: Vec<ContractRef>,
    /// What it declares for features that work with every module, such as the starts of automations.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub declares: Vec<ContractRef>,
    /// What it asks to be allowed.
    #[serde(default)]
    pub capabilities: Vec<Capability>,
    /// The variables it reads.
    #[serde(default)]
    pub env: Vec<EnvVar>,
    /// What an owner of a workspace can set.
    #[serde(default)]
    pub settings: SettingsSchema,
    /// The credentials of an account it works with.
    #[serde(default)]
    pub credentials: CredentialsSchema,
    /// The named places of the web app it adds something to.
    #[serde(default)]
    pub slots: Vec<String>,
    /// Whether the plugin says itself whether an account is enough, through the operation `configured` of its contract.
    /// Without it the host decides from the sets of credentials alone. For a rule that reads more than whether fields are
    /// filled, such as an address the operator must have set or a property that must cover the site of the project.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub answers_configured: bool,
    /// The servers this plugin calls, each with the declared variable that sends its calls to a stand-in in tests: one
    /// entry for a plugin with one server, one for each host of a supplier with several, such as a token service and the
    /// interfaces behind it. A variable whose name starts with `PINLER_TEST_` stops a hosted server from starting.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub base_addresses: Vec<BaseAddress>,
}

/// A server a plugin calls, and the declared variable that holds the address of its stand-in in tests.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BaseAddress {
    /// The host of the supplier, such as `api.example.com`.
    pub host: String,
    /// The declared variable.
    pub variable: String,
}

impl Manifest {
    /// The manifest of a module that ships with this version of the platform.
    #[must_use]
    pub fn module(
        id: ModuleId,
        title: impl Into<String>,
        summary: impl Into<String>,
        version: Version,
    ) -> Self {
        Self::new(
            PartKind::Module,
            id.into(),
            title.into(),
            summary.into(),
            version,
        )
    }

    /// The manifest of a plugin that ships with this version of the platform.
    #[must_use]
    pub fn plugin(
        id: PluginId,
        title: impl Into<String>,
        summary: impl Into<String>,
        version: Version,
    ) -> Self {
        Self::new(
            PartKind::Plugin,
            id.into(),
            title.into(),
            summary.into(),
            version,
        )
    }

    fn new(kind: PartKind, id: PartId, title: String, summary: String, version: Version) -> Self {
        Self {
            format: MANIFEST_FORMAT,
            kind,
            id,
            stored_id: None,
            title,
            summary,
            version,
            platform: VersionReq::STAR,
            phase: Phase::default(),
            layer: Layer::default(),
            trust: Trust::default(),
            transport: Transport::default(),
            fake: false,
            always_on: false,
            provides: Vec::new(),
            requires: Vec::new(),
            uses: Vec::new(),
            extensible_contracts: Vec::new(),
            declares: Vec::new(),
            capabilities: Vec::new(),
            env: Vec::new(),
            settings: SettingsSchema::default(),
            credentials: CredentialsSchema::default(),
            slots: Vec::new(),
            answers_configured: false,
            base_addresses: Vec::new(),
        }
    }

    /// It says itself whether an account is enough.
    #[must_use]
    pub const fn answers_configured(mut self) -> Self {
        self.answers_configured = true;
        self
    }

    /// Tests send the calls to `host` to the address in this declared variable. Each call adds one server.
    #[must_use]
    pub fn base_address(mut self, host: impl Into<String>, variable: impl Into<String>) -> Self {
        self.base_addresses.push(BaseAddress {
            host: host.into(),
            variable: variable.into(),
        });
        self
    }

    /// The id saved data names it by.
    #[must_use]
    pub fn stored_as(mut self, id: impl Into<String>) -> Self {
        self.stored_id = Some(id.into());
        self
    }

    /// How settled it is.
    #[must_use]
    pub const fn phase(mut self, phase: Phase) -> Self {
        self.phase = phase;
        self
    }

    /// It only pretends.
    #[must_use]
    pub const fn fake(mut self) -> Self {
        self.fake = true;
        self
    }

    /// No workspace can switch it off.
    #[must_use]
    pub const fn always_on(mut self) -> Self {
        self.always_on = true;
        self
    }

    /// It fills `C`.
    #[must_use]
    pub fn provides<C: ever_pinler_core::contract::Contract + ?Sized>(self) -> Self {
        self.offers::<C>(Vec::new())
    }

    /// It fills `C`, with these offers.
    #[must_use]
    pub fn offers<C: ever_pinler_core::contract::Contract + ?Sized>(
        mut self,
        offers: Vec<Offer>,
    ) -> Self {
        self.provides.push(Provided {
            contract: C::CONTRACT,
            seam: C::SEAM,
            offers,
            enough: Vec::new(),
        });
        self
    }

    /// It fills `C` with less than the whole account: each of these sets of credentials is enough for it alone. Said
    /// after `C` is provided.
    #[must_use]
    pub fn enough_for<C: ever_pinler_core::contract::Contract + ?Sized>(
        mut self,
        sets: &[&[&str]],
    ) -> Self {
        let named = |set: &&[&str]| set.iter().map(|name| (*name).to_owned()).collect();
        let mut provided = self.provides.iter_mut();
        if let Some(one) = provided.find(|one| one.contract == C::CONTRACT) {
            one.enough = sets.iter().map(named).collect();
        }
        self
    }

    /// Whether it fills a contract with less than the whole account.
    #[must_use]
    pub fn needs_less_for(&self, contract: &ContractRef) -> bool {
        !self.enough_sets(contract).is_empty()
    }

    fn enough_sets(&self, contract: &ContractRef) -> &[Vec<String>] {
        let mut provided = self.provides.iter();
        let found = provided.find(|one| one.contract == *contract);
        found.map_or(&[], |one| one.enough.as_slice())
    }

    /// Whether an account that has these fields filled in can be used for a contract.
    #[must_use]
    pub fn is_enough_for(&self, contract: &ContractRef, filled: &BTreeSet<&str>) -> bool {
        let sets = self.enough_sets(contract);
        if sets.is_empty() {
            return self.credentials.is_complete(filled);
        }
        let is_filled = |set: &Vec<String>| set.iter().all(|name| filled.contains(name.as_str()));
        sets.iter().any(is_filled)
    }

    /// It does not work without `C`.
    #[must_use]
    pub fn requires<C: ever_pinler_core::contract::Contract + ?Sized>(mut self) -> Self {
        self.requires.push(C::CONTRACT);
        self
    }

    /// It uses `C` when it is there.
    #[must_use]
    pub fn uses<C: ever_pinler_core::contract::Contract + ?Sized>(mut self) -> Self {
        self.uses.push(C::CONTRACT);
        self
    }

    /// Other parts may fill `C` for it.
    #[must_use]
    pub fn extensible_by<C: ever_pinler_core::contract::Contract + ?Sized>(mut self) -> Self {
        self.extensible_contracts.push(C::CONTRACT);
        self
    }

    /// It declares one or more `D` for the feature that reads them.
    #[must_use]
    pub fn declares<D: ever_pinler_core::declaration::Declaration>(mut self) -> Self {
        self.declares.push(D::DECLARATION);
        self
    }

    /// It asks for this.
    #[must_use]
    pub fn capability(mut self, capability: Capability) -> Self {
        self.capabilities.push(capability);
        self
    }

    /// It reads this variable.
    #[must_use]
    pub fn env(mut self, variable: EnvVar) -> Self {
        self.env.push(variable);
        self
    }

    /// An owner can set these.
    #[must_use]
    pub fn settings(mut self, fields: Vec<Field>) -> Self {
        self.settings = SettingsSchema::new(fields);
        self
    }

    /// It works with an account that has these credentials.
    #[must_use]
    pub fn credentials(mut self, credentials: CredentialsSchema) -> Self {
        self.credentials = credentials;
        self
    }

    /// It adds something to this place of the web app.
    #[must_use]
    pub fn slot(mut self, name: impl Into<String>) -> Self {
        self.slots.push(name.into());
        self
    }

    /// The id saved data names it by, or else its own.
    #[must_use]
    pub fn saved_id(&self) -> &str {
        self.stored_id.as_deref().unwrap_or(self.id.as_str())
    }

    /// Everything in this manifest that contradicts itself. The server starts with none of these.
    #[must_use]
    pub fn problems(&self, platform: &Version) -> Vec<String> {
        let mut problems = Vec::new();
        if self.format != MANIFEST_FORMAT {
            problems.push(format!("format {} is not known", self.format));
        }
        if !self.platform.matches(platform) {
            let needs = &self.platform;
            problems.push(format!(
                "it was built for platform {needs}, this is {platform}"
            ));
        }
        problems.extend(self.id_problem());
        problems.extend(self.repeated());
        problems.extend(self.dangling_names());
        problems.extend(self.secrets_without_a_right());
        problems.extend(self.settings_nobody_reads());
        problems.extend(self.connections_out_of_reach());
        problems
    }

    /// A connection that is no HTTP goes to servers that are named, at the ports of mail servers, and only from a plugin
    /// of the build: another one could carry anything over it.
    fn connections_out_of_reach(&self) -> Vec<String> {
        let mut problems = Vec::new();
        for capability in &self.capabilities {
            let Capability::Tcp(rules) = capability else {
                continue;
            };
            if self.layer != Layer::Compiled {
                problems
                    .push("only a plugin of the build opens connections with `net.tcp`".to_owned());
            }
            if rules.is_empty() {
                problems.push("`net.tcp` names no server".to_owned());
            }
            problems.extend(rules.iter().flat_map(problems_of_rule));
        }
        problems
    }

    /// A provider is built once for everybody, so it would never see what a workspace set.
    fn settings_nobody_reads(&self) -> Option<String> {
        if self.kind == PartKind::Module || self.settings.is_empty() {
            return None;
        }
        let mut offered = self.provides.iter();
        let shared = offered.find(|one| one.seam == SeamKind::Provider)?;
        let contract = &shared.contract;
        Some(format!(
            "it fills {contract} for the whole installation, so its values are variables and no settings of a workspace"
        ))
    }

    /// A plugin reads a secret only when its capabilities name it: a field of its account, or a variable that stands in
    /// for no field.
    fn secrets_without_a_right(&self) -> Vec<String> {
        if self.kind == PartKind::Module {
            return Vec::new();
        }
        let named: BTreeSet<&str> = self.capabilities.iter().flat_map(named_secrets).collect();
        let fields = &self.credentials.fields;
        let stands_in = |variable: &EnvVar| {
            let name = Some(variable.name.as_str());
            fields.iter().any(|field| field.variable.as_deref() == name)
        };
        let secret_fields = fields.iter().filter(|field| field.secret);
        let alone = self.env.iter().filter(|one| one.secret && !stands_in(one));
        secret_fields
            .map(|field| field.name.as_str())
            .chain(alone.map(|variable| variable.name.as_str()))
            .filter(|name| !named.contains(name))
            .map(|name| format!("{name} is a secret and `secrets.read` does not name it"))
            .collect()
    }

    fn id_problem(&self) -> Option<String> {
        let has_namespace = self.id.as_str().contains('.');
        match self.kind {
            PartKind::Plugin if !has_namespace => {
                Some("the id of a plugin starts with a namespace, for example `ever.`".to_owned())
            }
            PartKind::Module if has_namespace => {
                Some("the id of a module has no namespace".to_owned())
            }
            _ => None,
        }
    }

    fn repeated(&self) -> Vec<String> {
        let settings = self.settings.fields.iter().map(|field| &field.name);
        let credentials = self.credentials.fields.iter().map(|field| &field.name);
        let mut problems = Vec::new();
        problems.extend(repeats("setting", settings.cloned()));
        problems.extend(repeats("credential", credentials.cloned()));
        problems.extend(repeats(
            "variable",
            self.env.iter().map(|one| one.name.clone()),
        ));
        let provided = self.provides.iter().map(|one| one.contract.to_string());
        problems.extend(repeats("provided contract", provided));
        let declares = self.declares.iter().map(ToString::to_string);
        problems.extend(repeats("kind of declaration", declares));
        let capabilities = self.capabilities.iter().map(|one| one.name().to_owned());
        problems.extend(repeats("capability", capabilities));
        for provided in &self.provides {
            let offers = provided.offers.iter().map(|offer| offer.key.clone());
            problems.extend(repeats("offer", offers));
        }
        problems
    }

    fn dangling_names(&self) -> Vec<String> {
        let credentials = self
            .credentials
            .fields
            .iter()
            .map(|field| field.name.as_str());
        let credentials: BTreeSet<&str> = credentials.collect();
        let variables: BTreeSet<&str> = self.env.iter().map(|one| one.name.as_str()).collect();
        let settings = self.settings.fields.iter().map(|field| field.name.as_str());
        let mut anywhere: BTreeSet<&str> = settings.collect();
        anywhere.extend(&credentials);
        anywhere.extend(&variables);

        let mut problems = Vec::new();
        for field in &self.credentials.fields {
            let variable = field.variable.as_deref();
            if let Some(name) = variable.filter(|name| !variables.contains(name)) {
                problems.push(format!(
                    "credential {} names the undeclared variable {name}",
                    field.name
                ));
            }
        }
        let of_contracts = self.provides.iter().flat_map(|one| &one.enough);
        for name in self.credentials.any_of.iter().chain(of_contracts).flatten() {
            if !credentials.contains(name.as_str()) {
                problems.push(format!(
                    "a set of credentials names the unknown field {name}"
                ));
            }
        }
        for name in self.capabilities.iter().flat_map(named_places) {
            if !anywhere.contains(name) {
                problems.push(format!("a capability names the unknown setting {name}"));
            }
        }
        for name in self.capabilities.iter().flat_map(opened_by) {
            if !variables.contains(name) {
                problems.push(format!(
                    "a capability is opened by the undeclared variable {name}"
                ));
            }
        }
        let bases = self.base_addresses.iter();
        for base in bases.filter(|base| !variables.contains(base.variable.as_str())) {
            problems.push(format!(
                "the base address of {} names the undeclared variable {}",
                base.host, base.variable
            ));
        }
        problems.extend(self.fields_both_required_and_optional());
        problems
    }

    fn fields_both_required_and_optional(&self) -> Vec<String> {
        let offers = self.provides.iter().flat_map(|provided| &provided.offers);
        let offered = offers.flat_map(|offer| &offer.fields.fields);
        let fields = self.settings.fields.iter().chain(offered);
        let contradicting = fields.filter(|field| field.required && field.says_optional);
        contradicting
            .map(|field| format!("{} is required and says it may stay empty", field.name))
            .collect()
    }
}

fn problems_of_rule(rule: &TcpRule) -> Vec<String> {
    let mut problems = Vec::new();
    if matches!(
        rule.host,
        HostRule::ProjectSite | HostRule::PrivateSiteWhen(_)
    ) {
        problems.push("`net.tcp` goes to no site of a project".to_owned());
    }
    if rule.ports.is_empty() {
        problems.push("a server of `net.tcp` has no port".to_owned());
    }
    let others = rule.ports.iter().filter(|port| !MAIL_PORTS.contains(port));
    problems.extend(others.map(|port| format!("`net.tcp` does not go to port {port}")));
    problems
}

fn named_places(capability: &Capability) -> Vec<&str> {
    match capability {
        Capability::Http(hosts) => hosts.iter().filter_map(setting_of).collect(),
        Capability::Tcp(rules) => {
            let hosts = rules.iter().map(|rule| &rule.host);
            hosts.filter_map(setting_of).collect()
        }
        Capability::Secrets(names) => names.iter().map(String::as_str).collect(),
        Capability::Folder(name) => vec![name.as_str()],
        _ => Vec::new(),
    }
}

fn setting_of(host: &HostRule) -> Option<&str> {
    match host {
        HostRule::InSetting(name) => Some(name.as_str()),
        _ => None,
    }
}

/// The variables that open the private network. A setting of a workspace cannot do that, so its name is none.
fn opened_by(capability: &Capability) -> Vec<&str> {
    let Capability::Http(hosts) = capability else {
        return Vec::new();
    };
    let variables = hosts.iter().filter_map(|host| match host {
        HostRule::PrivateSiteWhen(name) => Some(name.as_str()),
        _ => None,
    });
    variables.collect()
}

fn named_secrets(capability: &Capability) -> Vec<&str> {
    match capability {
        Capability::Secrets(names) => names.iter().map(String::as_str).collect(),
        _ => Vec::new(),
    }
}

fn repeats(what: &str, names: impl Iterator<Item = String>) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut problems = Vec::new();
    for name in names {
        if seen.contains(&name) {
            problems.push(format!("{what} {name} is there twice"));
        }
        seen.insert(name);
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::CredentialField;
    use serde_json::json;

    const PLATFORM: Version = Version::new(0, 1, 0);

    fn plugin() -> Manifest {
        Manifest::plugin(
            PluginId::from_static("example.search"),
            "Example search",
            "Looks words up.",
            Version::new(1, 0, 0),
        )
    }

    #[test]
    fn a_sound_manifest_survives_json() {
        let hosts = vec![HostRule::InSetting("EXAMPLE_API_ORIGIN".into())];
        let manifest = plugin()
            .stored_as("example-search")
            .env(
                EnvVar::optional("EXAMPLE_API_KEY", "The key.")
                    .secret()
                    .kept_name(),
            )
            .env(EnvVar::optional("EXAMPLE_API_ORIGIN", "Another address.").kept_name())
            .credentials(CredentialsSchema::new(vec![
                CredentialField::secret("apiKey", "API key").or_variable("EXAMPLE_API_KEY"),
            ]))
            .capability(Capability::Http(hosts))
            .capability(Capability::Secrets(vec!["apiKey".into()]))
            .settings(vec![Field::switch("strict", "Strict")]);
        assert_eq!(manifest.problems(&PLATFORM), Vec::<String>::new());
        assert_eq!(manifest.saved_id(), "example-search");
        let text = serde_json::to_string(&manifest).expect("a manifest");
        let back: Manifest = serde_json::from_str(&text).expect("the same manifest");
        assert_eq!(back, manifest);
    }

    #[test]
    fn a_short_manifest_from_outside_is_enough() {
        let manifest: Manifest = serde_json::from_value(serde_json::json!({
            "format": 1,
            "kind": "plugin",
            "id": "acme.notes",
            "title": "Notes",
            "summary": "Keeps notes.",
            "version": "0.3.0",
            "platform": ">=0.1, <1",
            "layer": "endpoint",
            "trust": "operator",
            "transport": "http",
            "provides": [{ "contract": "alerts.sink@1", "seam": "contribution" }],
        }))
        .expect("a manifest");
        assert_eq!(manifest.problems(&PLATFORM), Vec::<String>::new());
        assert_eq!(manifest.layer, Layer::Endpoint);
    }

    #[test]
    fn contradictions_are_named() {
        let mut manifest = plugin()
            .settings(vec![Field::switch("a", "A"), Field::text("a", "A")])
            .credentials(
                CredentialsSchema::new(vec![
                    CredentialField::secret("key", "Key").or_variable("PINLER_NOT_DECLARED"),
                ])
                .or_enough(&["token"]),
            )
            .capability(Capability::Folder("dir".into()))
            .capability(Capability::Http(vec![HostRule::PrivateSiteWhen(
                "a".into(),
            )]));
        manifest.platform = VersionReq::parse(">=2").expect("a range");
        let problems = manifest.problems(&PLATFORM).join("\n");
        for expected in [
            "built for platform >=2",
            "setting a is there twice",
            "undeclared variable PINLER_NOT_DECLARED",
            "unknown field token",
            "key is a secret and `secrets.read` does not name it",
            "unknown setting dir",
            "opened by the undeclared variable a",
        ] {
            assert!(problems.contains(expected), "{expected} in {problems}");
        }
    }

    #[test]
    fn a_connection_goes_from_the_build_to_a_named_server_at_a_port_of_mail() {
        let rule = |host, ports: &[u16]| TcpRule {
            host,
            ports: ports.to_vec(),
        };
        let asking = |rules| {
            let host = CredentialField::plain("host", "Server");
            let account = CredentialsSchema::new(vec![host]);
            let manifest = plugin().credentials(account);
            manifest.capability(Capability::Tcp(rules))
        };
        let in_setting = |name: &str| HostRule::InSetting(name.into());
        let sound = asking(vec![rule(in_setting("host"), &[465, 587, 2525])]);
        assert_eq!(sound.problems(&PLATFORM), Vec::<String>::new());
        let mut from_outside = sound;
        from_outside.layer = Layer::Endpoint;
        assert_eq!(
            from_outside.problems(&PLATFORM),
            ["only a plugin of the build opens connections with `net.tcp`"]
        );
        for (rules, problem) in [
            (vec![], "`net.tcp` names no server"),
            (
                vec![rule(in_setting("host"), &[])],
                "a server of `net.tcp` has no port",
            ),
            (
                vec![rule(in_setting("host"), &[587, 25])],
                "`net.tcp` does not go to port 25",
            ),
            (
                vec![rule(HostRule::ProjectSite, &[587])],
                "`net.tcp` goes to no site of a project",
            ),
            (
                vec![rule(HostRule::PrivateSiteWhen("PINLER_X".into()), &[587])],
                "`net.tcp` goes to no site of a project",
            ),
            (
                vec![rule(in_setting("server"), &[587])],
                "a capability names the unknown setting server",
            ),
        ] {
            assert_eq!(asking(rules).problems(&PLATFORM), [problem]);
        }
    }

    #[test]
    fn a_contract_can_need_less_than_the_whole_account() {
        let research = ContractRef::from_static("example.research", 1);
        let source = ContractRef::from_static("example.source", 1);
        let provided = |contract: &ContractRef, enough: &[&[&str]]| Provided {
            contract: contract.clone(),
            seam: SeamKind::Connection,
            offers: Vec::new(),
            enough: enough
                .iter()
                .map(|set| set.iter().map(|name| (*name).to_owned()).collect())
                .collect(),
        };
        let mut manifest = plugin()
            .credentials(CredentialsSchema::new(vec![
                CredentialField::plain("site", "Site"),
                CredentialField::secret("token", "Token"),
            ]))
            .capability(Capability::Secrets(vec!["token".into()]));
        manifest.provides = vec![provided(&research, &[]), provided(&source, &[&["token"]])];
        assert_eq!(manifest.problems(&PLATFORM), Vec::<String>::new());
        let signed_in = BTreeSet::from(["token"]);
        assert!(!manifest.is_enough_for(&research, &signed_in));
        assert!(manifest.is_enough_for(&source, &signed_in));
        assert!(!manifest.is_enough_for(&source, &BTreeSet::from(["site"])));
        let whole = BTreeSet::from(["site", "token"]);
        assert!(manifest.is_enough_for(&research, &whole));
        let needs_less = [&research, &source].map(|one| manifest.needs_less_for(one));
        assert_eq!(needs_less, [false, true]);
        let json = serde_json::to_value(&manifest).expect("a manifest");
        assert_eq!(json["provides"][0].get("enough"), None);
        assert_eq!(json["provides"][1]["enough"], json!([["token"]]));

        manifest.provides.push(provided(&source, &[&["password"]]));
        let problems = manifest.problems(&PLATFORM).join("\n");
        assert!(problems.contains("unknown field password"), "{problems}");
    }

    #[test]
    fn what_an_older_provider_list_says_fits_into_a_manifest() {
        use crate::settings::Choices;
        let audit = Offer::new("audit", "Inspect public pages.")
            .fields(vec![
                Field::text("url", "Starting URL").says_optional(),
                Field::whole("maxPages", "Maximum pages (1\u{2013}50)")
                    .at_least(1.0)
                    .at_most(50.0),
                Field::select("discovery", "Page discovery", Choices::plain(&["links"])),
                Field::select(
                    "pageRule",
                    "Optional page rule",
                    Choices::FromHost("page-rules.opt-in".into()),
                ),
            ])
            .sample_fields(&["html"]);
        let rule = Offer::new("structured-page-evidence", "").opt_in();
        let mut manifest = plugin()
            .stored_as("page-audit")
            .answers_configured()
            .env(EnvVar::optional("PINLER_TEST_EXAMPLE_URL", "A stand-in."))
            .base_address("api.example.com", "PINLER_TEST_EXAMPLE_URL");
        manifest.provides.push(Provided {
            contract: ContractRef::from_static("example.research", 1),
            seam: SeamKind::Connection,
            offers: vec![audit, rule],
            enough: Vec::new(),
        });
        assert_eq!(manifest.problems(&PLATFORM), Vec::<String>::new());
        let json = serde_json::to_value(&manifest).expect("a manifest");
        assert_eq!(json["answers_configured"], true);
        let base = json!([{ "host": "api.example.com", "variable": "PINLER_TEST_EXAMPLE_URL" }]);
        assert_eq!(json["base_addresses"], base);
        let offers = &json["provides"][0]["offers"];
        assert_eq!(offers[0]["fields"][0]["says_optional"], true);
        assert_eq!(offers[0]["fields"][1].get("says_optional"), None);
        assert_eq!(offers[1]["opt_in"], true);
        assert_eq!(offers[0].get("opt_in"), None);
        let back: Manifest = serde_json::from_value(json).expect("the same manifest");
        assert_eq!(back, manifest);
    }

    #[test]
    fn a_base_address_and_a_field_that_contradicts_itself_are_named() {
        let mut manifest = plugin().base_address("api.example.com", "PINLER_TEST_NOWHERE_URL");
        let field = Field::text("q", "Query").required().says_optional();
        manifest.settings = SettingsSchema::new(vec![field]);
        let problems = manifest.problems(&PLATFORM).join("\n");
        assert!(
            problems.contains("undeclared variable PINLER_TEST_NOWHERE_URL"),
            "{problems}"
        );
        assert!(
            problems.contains("q is required and says it may stay empty"),
            "{problems}"
        );
    }

    #[test]
    fn a_plugin_that_calls_several_servers_names_a_base_address_for_each() {
        let manifest = plugin()
            .env(EnvVar::optional("PINLER_TEST_TOKENS_URL", "A stand-in."))
            .base_address("tokens.example.com", "PINLER_TEST_TOKENS_URL")
            .base_address("ads.example.com", "PINLER_TEST_ADS_URL")
            .base_address("search.example.com", "PINLER_TEST_SEARCH_URL");
        let json = serde_json::to_value(&manifest).expect("a manifest");
        let named = json!([
            { "host": "tokens.example.com", "variable": "PINLER_TEST_TOKENS_URL" },
            { "host": "ads.example.com", "variable": "PINLER_TEST_ADS_URL" },
            { "host": "search.example.com", "variable": "PINLER_TEST_SEARCH_URL" }
        ]);
        assert_eq!(json["base_addresses"], named);
        let problems = manifest.problems(&PLATFORM).join("\n");
        assert!(
            problems.contains("ads.example.com names the undeclared variable PINLER_TEST_ADS_URL"),
            "{problems}"
        );
        assert!(
            problems.contains(
                "search.example.com names the undeclared variable PINLER_TEST_SEARCH_URL"
            ),
            "{problems}"
        );
        assert!(!problems.contains("PINLER_TEST_TOKENS_URL"), "{problems}");
    }

    #[test]
    fn a_plugin_has_a_namespace_and_a_module_has_none() {
        let mut manifest = plugin();
        manifest.id = PartId::from_static("search");
        assert_eq!(manifest.problems(&PLATFORM).len(), 1);
        manifest.kind = PartKind::Module;
        assert_eq!(manifest.problems(&PLATFORM).len(), 0);
    }
}
