// SPDX-License-Identifier: Apache-2.0
//! How modules find other modules and plugins.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Weak};

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{AnyContract, ContractRef, SeamKind};
use ever_pinler_core::name::PartId;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_core::secret::Secret;
use ever_pinler_module_api::{Directory, Found, NamedAccount, Neighbour, PartState, Unavailable};
use ever_pinler_plugin_api::plugin::{Registration, Verified};
use ever_pinler_vault::VaultError;
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::account::{self, Account};
use crate::build::{NotBuilt, OneWorkspace, given_secrets};
use crate::given_secrets::GivenSecrets;
use crate::host::Core;
use crate::installation::InstalledPlugin;
use crate::parts::account_problems;
use crate::records::{SavedAccount, SavedParts};

/// The directory as a module holds it. It does not keep the host alive, so a server that stops is gone.
pub(crate) struct DirectoryLink(pub(crate) Weak<Core>);

impl DirectoryLink {
    fn core(&self) -> Result<Arc<Core>, Unavailable> {
        let core = self.0.upgrade();
        core.ok_or_else(|| Unavailable::failed("the server stops"))
    }
}

#[async_trait]
impl Directory for DirectoryLink {
    async fn one(
        &self,
        contract: &ContractRef,
        scope: Option<&TenantScope>,
    ) -> Result<AnyContract, Unavailable> {
        self.core()?.one(contract, scope).await
    }

    async fn every(
        &self,
        contract: &ContractRef,
        scope: &TenantScope,
    ) -> Result<Vec<Found>, Unavailable> {
        self.core()?.every(contract, scope).await
    }

    async fn installed(&self, contract: &ContractRef) -> Result<Vec<Found>, Unavailable> {
        Ok(self.core()?.built_for(contract))
    }

    async fn of_the_operator(&self, contract: &ContractRef) -> Result<Vec<Found>, Unavailable> {
        Ok(self.core()?.of_the_operator(contract))
    }

    async fn without_account(
        &self,
        contract: &ContractRef,
        part: &PartId,
    ) -> Result<AnyContract, Unavailable> {
        self.core()?.without_account(contract, part)
    }

    async fn connected(
        &self,
        contract: &ContractRef,
        scope: &TenantScope,
        part: &PartId,
    ) -> Result<AnyContract, Unavailable> {
        self.core()?.connected(contract, scope, part).await
    }

    async fn connected_with(
        &self,
        contract: &ContractRef,
        scope: &TenantScope,
        part: &PartId,
        fields: BTreeMap<String, Option<Secret>>,
    ) -> Result<AnyContract, Unavailable> {
        let core = self.core()?;
        core.connected_with(contract, scope, part, fields).await
    }

    async fn connected_as(
        &self,
        contract: &ContractRef,
        scope: &TenantScope,
        part: &PartId,
        account: Uuid,
    ) -> Result<AnyContract, Unavailable> {
        self.core()?
            .connected_as(contract, scope, part, account)
            .await
    }

    async fn states(
        &self,
        contract: &ContractRef,
        scope: &TenantScope,
    ) -> Result<Vec<PartState>, Unavailable> {
        self.core()?.states(contract, scope).await
    }

    async fn settings(
        &self,
        part: &PartId,
        scope: &TenantScope,
    ) -> Result<Map<String, Value>, Unavailable> {
        self.core()?.settings(part, scope).await
    }

    async fn neighbours(&self, scope: &TenantScope) -> Result<Vec<Neighbour>, Unavailable> {
        self.core()?.neighbours(scope).await
    }

    async fn everyone(&self) -> Result<Vec<Neighbour>, Unavailable> {
        Ok(self.core()?.everyone())
    }

    async fn verify(&self, part: &PartId, scope: &TenantScope) -> Result<Verified, Unavailable> {
        self.core()?.verify(part, scope).await
    }
}

impl Core {
    pub(crate) async fn one(
        &self,
        contract: &ContractRef,
        scope: Option<&TenantScope>,
    ) -> Result<AnyContract, Unavailable> {
        let mut offered = self.offered().iter();
        let offered = offered
            .find(|one| one.built.contract() == contract)
            .ok_or(Unavailable::NotInstalled)?;
        if offered.seam == SeamKind::Contribution {
            let log = format!("{contract} is filled by many parts; ask for all of them");
            return Err(Unavailable::Failed(log));
        }
        if let Some(scope) = scope
            && !self.is_on(scope, &offered.part).await?
        {
            return Err(Unavailable::SwitchedOff);
        }
        Ok(offered.built.clone())
    }

    async fn every(
        &self,
        contract: &ContractRef,
        scope: &TenantScope,
    ) -> Result<Vec<Found>, Unavailable> {
        let (workspace, saved) = self.workspace(scope).await?;
        let mut found = Vec::new();
        for offered in self.offered() {
            let manifest = self.installation.manifest(&offered.part);
            let is_on = manifest.is_some_and(|manifest| self.is_on_with(manifest, &saved));
            if is_on && offered.built.contract() == contract {
                found.push(Found {
                    part: offered.part.clone(),
                    built: Ok(offered.built.clone()),
                });
            }
        }
        for (plugin, registration) in self.built_for_each_use(contract) {
            let built = self.connect(plugin, registration, &workspace, &saved);
            let is_not_in_use = matches!(
                built,
                Err(Unavailable::SwitchedOff | Unavailable::NotConnected)
            );
            if !is_not_in_use {
                let part = plugin.id().clone();
                found.push(Found { part, built });
            }
        }
        found.sort_by(|a, b| a.part.cmp(&b.part));
        Ok(found)
    }

    /// What the installation built for a contract, whatever a workspace switched on. A plugin built for each use needs a
    /// workspace, so it is not among them.
    fn built_for(&self, contract: &ContractRef) -> Vec<Found> {
        let offered = self.offered().iter();
        let filling = offered.filter(|offered| offered.built.contract() == contract);
        let found = filling.map(|offered| Found {
            part: offered.part.clone(),
            built: Ok(offered.built.clone()),
        });
        let mut found: Vec<Found> = found.collect();
        found.sort_by(|a, b| a.part.cmp(&b.part));
        found
    }

    /// The plugins built for each use, with the settings by default and the account of the operator. One he did not set
    /// up is left out, and one that is broken says why.
    fn of_the_operator(&self, contract: &ContractRef) -> Vec<Found> {
        let mut found = Vec::new();
        for (plugin, registration) in self.built_for_each_use(contract) {
            let built = match self.build(plugin, registration, None) {
                Ok(built) => Ok(built),
                Err(NotBuilt::NotSetUp(_) | NotBuilt::SetUpWrong(_)) => continue,
                Err(NotBuilt::Broken(why)) => Err(Unavailable::Failed(why)),
            };
            let part = plugin.id().clone();
            found.push(Found { part, built });
        }
        found.sort_by(|a, b| a.part.cmp(&b.part));
        found
    }

    /// A plugin with neither the account of a workspace nor the one of the operator.
    fn without_account(
        &self,
        contract: &ContractRef,
        part: &PartId,
    ) -> Result<AnyContract, Unavailable> {
        let plugin = self.installation.plugin(part);
        let plugin = plugin.ok_or(Unavailable::NotInstalled)?;
        let registration = plugin.registration(contract);
        let registration = registration.ok_or(Unavailable::NotInstalled)?;
        let handle = self.handle_without_account(plugin);
        (registration.factory)(handle).map_err(Unavailable::failed)
    }

    async fn connected(
        &self,
        contract: &ContractRef,
        scope: &TenantScope,
        part: &PartId,
    ) -> Result<AnyContract, Unavailable> {
        let plugin = self.installation.plugin(part);
        let plugin = plugin.ok_or(Unavailable::NotInstalled)?;
        let registration = plugin.registration(contract);
        let registration = registration.ok_or(Unavailable::NotInstalled)?;
        let (workspace, saved) = self.workspace(scope).await?;
        self.connect(plugin, registration, &workspace, &saved)
    }

    /// A plugin with an account the workspace saved beside its first one. It stands where the first one would, so the
    /// plugin is built exactly as with that one; the operator's account never stands in for it.
    async fn connected_as(
        &self,
        contract: &ContractRef,
        scope: &TenantScope,
        part: &PartId,
        account: Uuid,
    ) -> Result<AnyContract, Unavailable> {
        let plugin = self.installation.plugin(part);
        let plugin = plugin.ok_or(Unavailable::NotInstalled)?;
        let registration = plugin.registration(contract);
        let registration = registration.ok_or(Unavailable::NotInstalled)?;
        let (workspace, mut saved) = self.workspace(scope).await?;
        let saved_part = saved.get_mut(part).ok_or(Unavailable::NotConnected)?;
        let chosen = saved_part.more.iter().find(|more| more.id == account);
        let chosen = chosen.ok_or(Unavailable::NotConnected)?;
        saved_part.account = Some(chosen.account.clone());
        self.connect(plugin, registration, &workspace, &saved)
    }

    /// A plugin with the account of a workspace as it would be after saving these fields. They are sealed in memory
    /// only, the way a saved account is, so nothing is written; a failure that would repeat one of their values names
    /// it no more.
    async fn connected_with(
        &self,
        contract: &ContractRef,
        scope: &TenantScope,
        part: &PartId,
        fields: BTreeMap<String, Option<Secret>>,
    ) -> Result<AnyContract, Unavailable> {
        let plugin = self.installation.plugin(part);
        let plugin = plugin.ok_or(Unavailable::NotInstalled)?;
        let registration = plugin.registration(contract);
        let registration = registration.ok_or(Unavailable::NotInstalled)?;
        if !plugin.takes_account() {
            return Err(Unavailable::failed("it takes no account of a workspace"));
        }
        let problems = account_problems(&plugin.manifest, &fields);
        if !problems.is_empty() {
            let named: Vec<String> = problems.iter().map(|one| one.path.clone()).collect();
            let log = format!("these fields do not fit its account: {}", named.join(", "));
            return Err(Unavailable::Failed(log));
        }
        let given: Vec<Secret> = fields.values().flatten().cloned().collect();
        let (workspace, mut saved) = self.workspace(scope).await?;
        let mut account = self.own_account(part, &workspace, &saved)?;
        for (name, value) in fields {
            match value {
                Some(value) => account.insert(name, value),
                None => account.remove(&name),
            };
        }
        let sealed = if account.is_empty() {
            None
        } else {
            let sealed = account::seal(self.vault.as_ref(), workspace.id, part, &account);
            let sealed = sealed.map_err(Unavailable::failed)?;
            let saved_at = self.clock.now();
            Some(SavedAccount { sealed, saved_at })
        };
        saved.entry(part.clone()).or_default().account = sealed;
        let built = self.connect(plugin, registration, &workspace, &saved);
        built.map_err(|unavailable| without_given(&given, unavailable))
    }

    /// The account a workspace saved for a part itself, opened. One that no longer opens counts as none, as when it is
    /// saved again.
    fn own_account(
        &self,
        part: &PartId,
        workspace: &Workspace,
        saved: &SavedParts,
    ) -> Result<Account, Unavailable> {
        let own = saved.get(part).and_then(|one| one.account.as_ref());
        let Some(own) = own else {
            return Ok(Account::new());
        };
        match account::open(self.vault.as_ref(), workspace.id, part, &own.sealed) {
            Ok(opened) => Ok(opened),
            Err(VaultError::DoesNotOpen) => Ok(Account::new()),
            Err(error) => Err(Unavailable::failed(error)),
        }
    }

    async fn states(
        &self,
        contract: &ContractRef,
        scope: &TenantScope,
    ) -> Result<Vec<PartState>, Unavailable> {
        let (workspace, saved) = self.workspace(scope).await?;
        let plugins = self.installation.plugins().iter();
        let filling = plugins.filter_map(|plugin| Some((plugin, plugin.registration(contract)?)));
        let mut states: Vec<PartState> = filling
            .map(|(plugin, registration)| PartState {
                manifest: Arc::clone(&plugin.manifest),
                on: self.is_on_with(&plugin.manifest, &saved),
                configured: self.is_set_up(plugin, registration, Some((&workspace, &saved))),
                more_accounts: more_accounts(&saved, plugin.id()),
            })
            .collect();
        states.sort_by(|a, b| a.manifest.id.cmp(&b.manifest.id));
        Ok(states)
    }

    async fn settings(
        &self,
        part: &PartId,
        scope: &TenantScope,
    ) -> Result<Map<String, Value>, Unavailable> {
        let manifest = self.installation.manifest(part);
        let manifest = manifest.ok_or(Unavailable::NotInstalled)?;
        let mut saved = self.records.saved(scope).await?;
        let chosen = saved.remove(part).unwrap_or_default().settings;
        Ok(manifest.settings.with_defaults(chosen))
    }

    async fn verify(&self, part: &PartId, scope: &TenantScope) -> Result<Verified, Unavailable> {
        let plugin = self.installation.plugin(part);
        let plugin = plugin.ok_or(Unavailable::NotInstalled)?;
        let (workspace, saved) = self.workspace(scope).await?;
        let workspace = Some((&workspace, &saved));
        let offered = plugin.registrations().iter().map(|one| &one.contract);
        if !self.has_account_for(plugin, offered, workspace)? {
            return Err(Unavailable::NotConnected);
        }
        let handle = self.handle(plugin, workspace)?;
        let account = self.account(plugin, workspace)?;
        let secrets = given_secrets(&plugin.manifest, &plugin.env, account.as_ref());
        match plugin.plugin.verify(handle).await {
            Ok(Verified::Works { note }) => Ok(Verified::Works {
                note: note.filter(|note| !secrets.are_in(note.as_bytes())),
            }),
            Ok(Verified::Refused { sentence }) => Ok(Verified::Refused {
                sentence: without(&secrets, sentence, "The service refused what was saved."),
            }),
            Ok(Verified::NotSupported) => Ok(Verified::NotSupported),
            Err(error) => {
                let log = without(&secrets, error.to_string(), "its error holds a secret");
                Err(Unavailable::Failed(log))
            }
        }
    }

    pub(crate) async fn workspace(
        &self,
        scope: &TenantScope,
    ) -> Result<(Workspace, SavedParts), Unavailable> {
        let found = self.records.workspace(scope).await?;
        found.ok_or_else(|| Unavailable::failed("there is no such workspace"))
    }

    /// The plugins that fill a contract with something that depends on a workspace.
    pub(crate) fn built_for_each_use(
        &self,
        contract: &ContractRef,
    ) -> impl Iterator<Item = (&InstalledPlugin, &Registration)> {
        let plugins = self.installation.plugins().iter();
        let filling = plugins.filter_map(|plugin| Some((plugin, plugin.registration(contract)?)));
        filling.filter(|(plugin, registration)| !plugin.is_shared(registration.seam))
    }

    /// A plugin with the settings and the account of a workspace. One that is shared by all is given as it is.
    pub(crate) fn connect(
        &self,
        plugin: &InstalledPlugin,
        registration: &Registration,
        workspace: &Workspace,
        saved: &SavedParts,
    ) -> Result<AnyContract, Unavailable> {
        if !self.is_on_with(&plugin.manifest, saved) {
            return Err(Unavailable::SwitchedOff);
        }
        if plugin.is_shared(registration.seam) {
            let shared = self.shared(plugin.id(), &registration.contract);
            return shared.cloned().ok_or(Unavailable::NotConnected);
        }
        let workspace = Some((workspace, saved));
        if !self.has_account_for(plugin, [&registration.contract], workspace)? {
            return Err(Unavailable::NotConnected);
        }
        let built = self.build(plugin, registration, workspace);
        built.map_err(|error| match error {
            NotBuilt::NotSetUp(_) | NotBuilt::SetUpWrong(_) => Unavailable::NotConnected,
            NotBuilt::Broken(why) => Unavailable::Failed(why),
        })
    }

    fn shared(&self, part: &PartId, contract: &ContractRef) -> Option<&AnyContract> {
        let mut offered = self.offered().iter();
        let found = offered.find(|one| one.part == *part && one.built.contract() == contract);
        found.map(|one| &one.built)
    }

    /// Whether a workspace can use a plugin as soon as it is on.
    pub(crate) fn is_set_up(
        &self,
        plugin: &InstalledPlugin,
        registration: &Registration,
        workspace: OneWorkspace<'_>,
    ) -> bool {
        if plugin.is_shared(registration.seam) {
            let shared = self.shared(plugin.id(), &registration.contract);
            return shared.is_some();
        }
        let contract = &registration.contract;
        let has_account = self.has_account_for(plugin, [contract], workspace);
        let is_ready = |handle| plugin.plugin.configured_for(contract, &handle).is_ok();
        has_account.unwrap_or(false) && self.handle(plugin, workspace).is_ok_and(is_ready)
    }

    /// Whether every variable has a value, and every field the plugin needs for at least one of these contracts. A
    /// plugin without fields needs no account.
    fn has_account_for<'a>(
        &self,
        plugin: &InstalledPlugin,
        contracts: impl IntoIterator<Item = &'a ContractRef>,
        workspace: OneWorkspace<'_>,
    ) -> Result<bool, Unavailable> {
        let manifest = &plugin.manifest;
        self.has_fields(plugin, workspace, |filled| {
            let mut contracts = contracts.into_iter();
            contracts.any(|contract| manifest.is_enough_for(contract, filled))
        })
    }

    /// Whether every variable and every field the plugin needs has a value, whatever a contract of it can do without.
    pub(crate) fn has_whole_account(
        &self,
        plugin: &InstalledPlugin,
        workspace: OneWorkspace<'_>,
    ) -> Result<bool, Unavailable> {
        let fields = &plugin.manifest.credentials;
        self.has_fields(plugin, workspace, |filled| fields.is_complete(filled))
    }

    fn has_fields(
        &self,
        plugin: &InstalledPlugin,
        workspace: OneWorkspace<'_>,
        is_enough: impl FnOnce(&BTreeSet<&str>) -> bool,
    ) -> Result<bool, Unavailable> {
        if !plugin.missing.is_empty() {
            return Ok(false);
        }
        let account = self.account(plugin, workspace)?.unwrap_or_default();
        let filled = account.keys().map(String::as_str).collect();
        Ok(is_enough(&filled))
    }
}

/// A failure that repeats a given value names it no more: the fields were only tried.
fn without_given(given: &[Secret], unavailable: Unavailable) -> Unavailable {
    let Unavailable::Failed(log) = unavailable else {
        return unavailable;
    };
    let repeats = given.iter().map(Secret::reveal);
    let holds_one = repeats
        .filter(|value| !value.is_empty())
        .any(|value| log.contains(value));
    if holds_one {
        return Unavailable::failed("its error holds a value it was given");
    }
    Unavailable::Failed(log)
}

/// A text of a plugin. Services repeat the key they refuse, and what is said here is saved and shown, so a text with a
/// secret gives way to `instead`.
fn without(secrets: &GivenSecrets, text: String, instead: &str) -> String {
    if secrets.are_in(text.as_bytes()) {
        return instead.to_owned();
    }
    text
}

/// The accounts a workspace saved for a plugin beside its first one.
fn more_accounts(saved: &SavedParts, part: &PartId) -> Vec<NamedAccount> {
    let more = saved.get(part).map(|saved| saved.more.as_slice());
    let named = more.unwrap_or_default().iter().map(|more| NamedAccount {
        id: more.id,
        label: more.label.clone(),
    });
    named.collect()
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::secret::Secret;
    use ever_pinler_module_api::Unavailable;

    use super::without_given;

    #[test]
    fn a_failure_that_repeats_a_given_value_names_it_no_more() {
        let given = [Secret::new("tried-key"), Secret::new("")];
        let repeated = Unavailable::failed("the service refused tried-key");
        let hidden = Unavailable::failed("its error holds a value it was given");
        assert_eq!(without_given(&given, repeated), hidden);
        let other = Unavailable::failed("the service is down");
        assert_eq!(without_given(&given, other.clone()), other);
        let not_connected = without_given(&given, Unavailable::NotConnected);
        assert_eq!(not_connected, Unavailable::NotConnected);
    }
}
