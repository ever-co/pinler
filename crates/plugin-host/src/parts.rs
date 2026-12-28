// SPDX-License-Identifier: Apache-2.0
//! Changing what a workspace switched, set and connected.

use std::collections::BTreeMap;
use std::sync::{Arc, Weak};

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::SeamKind;
use ever_pinler_core::name::PartId;
use ever_pinler_core::problem::FieldProblem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_core::secret::Secret;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_module_api::{
    AccountView, Installed, Lock, MoreAccountView, PartRefusal, PartView, Parts, Unavailable,
};
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::Registration;
use ever_pinler_vault::VaultError;
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::account::{self, Account};
use crate::build::{OneWorkspace, given_secrets};
use crate::host::Core;
use crate::installation::InstalledPlugin;
use crate::records::SavedAccount;
use crate::tables::accounts;
use crate::tables::parts::{self, Change};

/// The longest value of an account.
const LONGEST_VALUE: usize = 16_384;
/// The longest sentence of a plugin about what it still needs.
const LONGEST_SENTENCE: usize = 300;

/// The parts as a module holds them. It does not keep the host alive.
pub(crate) struct PartsLink(pub(crate) Weak<Core>);

impl PartsLink {
    fn core(&self) -> Result<Arc<Core>, DbErr> {
        let core = self.0.upgrade();
        core.ok_or_else(|| DbErr::Custom("the server stops".to_owned()))
    }
}

#[async_trait]
impl Parts for PartsLink {
    async fn list(&self, scope: &TenantScope) -> Result<Vec<PartView>, Unavailable> {
        let core = self.core()?;
        let (workspace, saved) = core.workspace(scope).await?;
        let workspace = Some((&workspace, &saved));
        let manifests = core.installation.manifests();
        let views = manifests.map(|manifest| core.view(manifest, workspace));
        Ok(views.collect())
    }

    async fn switch(&self, txn: &TenantTxn, part: &PartId, on: bool) -> Result<(), PartRefusal> {
        let core = self.core()?;
        let manifest = core.known(part)?;
        let lock = core.lock(manifest).filter(|_| !on);
        if let Some(lock) = lock {
            return Err(PartRefusal::Locked(lock.sentence(&manifest.title)));
        }
        parts::change(txn, part, Change::Switch(on), core.clock.now()).await?;
        Ok(())
    }

    async fn set(
        &self,
        txn: &TenantTxn,
        part: &PartId,
        values: Map<String, Value>,
    ) -> Result<(), PartRefusal> {
        let core = self.core()?;
        let problems = core.known(part)?.settings.problems(&values);
        if !problems.is_empty() {
            return Err(PartRefusal::Invalid(problems));
        }
        parts::change(txn, part, Change::Settings(values), core.clock.now()).await?;
        Ok(())
    }

    async fn save_account(
        &self,
        txn: &TenantTxn,
        part: &PartId,
        fields: BTreeMap<String, Option<Secret>>,
    ) -> Result<(), PartRefusal> {
        let core = self.core()?;
        let manifest = core.known(part)?;
        if !core.takes_account(part) {
            return Err(PartRefusal::TakesNoAccount(manifest.title.clone()));
        }
        let problems = account_problems(manifest, &fields);
        if !problems.is_empty() {
            return Err(PartRefusal::Invalid(problems));
        }
        let now = core.clock.now();
        let workspace = txn.scope().workspace();
        let vault = core.vault.as_ref();
        let before = parts::held(txn, part, now).await?.account;
        let account = merged(&core, txn, part, before.as_ref(), fields)?;
        let sealed = if account.is_empty() {
            None
        } else {
            Some(account::seal(vault, workspace, part, &account)?)
        };
        parts::change(txn, part, Change::Account(sealed), now).await?;
        Ok(())
    }

    async fn remove_account(&self, txn: &TenantTxn, part: &PartId) -> Result<(), PartRefusal> {
        let core = self.core()?;
        core.known(part)?;
        parts::change(txn, part, Change::Account(None), core.clock.now()).await?;
        Ok(())
    }

    async fn save_more_account(
        &self,
        txn: &TenantTxn,
        part: &PartId,
        id: Uuid,
        label: &str,
        fields: BTreeMap<String, Option<Secret>>,
    ) -> Result<(), PartRefusal> {
        let core = self.core()?;
        let manifest = core.known(part)?;
        if !core.takes_account(part) {
            return Err(PartRefusal::TakesNoAccount(manifest.title.clone()));
        }
        let mut problems = account_problems(manifest, &fields);
        problems.extend(label_problem(label));
        if !problems.is_empty() {
            return Err(PartRefusal::Invalid(problems));
        }
        let before = accounts::one(txn, part, id).await?;
        let before = before.map(|more| more.account);
        let account = merged(&core, txn, part, before.as_ref(), fields)?;
        if account.is_empty() {
            accounts::remove(txn, part, id).await?;
            return Ok(());
        }
        let sealed = account::seal(core.vault.as_ref(), txn.scope().workspace(), part, &account)?;
        accounts::save(txn, part, id, label.trim(), sealed, core.clock.now()).await?;
        Ok(())
    }

    async fn remove_more_account(
        &self,
        txn: &TenantTxn,
        part: &PartId,
        id: Uuid,
    ) -> Result<(), PartRefusal> {
        self.core()?.known(part)?;
        accounts::remove(txn, part, id).await?;
        Ok(())
    }

    fn installed(&self) -> Arc<Installed> {
        self.core().map_or_default(|core| core.installed())
    }
}

/// The longest label of an account.
const LONGEST_LABEL: usize = 200;

/// What is wrong with the label of an account saved beside the first one.
fn label_problem(label: &str) -> Option<FieldProblem> {
    let label = label.trim();
    let message = if label.is_empty() {
        "It must be filled in."
    } else if label.chars().count() > LONGEST_LABEL {
        "It is too long."
    } else if label.chars().any(char::is_control) {
        "It holds a character that cannot be part of it."
    } else {
        return None;
    };
    Some(FieldProblem {
        path: "label".to_owned(),
        message: message.to_owned(),
    })
}

/// A saved account with these fields changed: a named field takes its value, and `None` empties it. After the sealing
/// key changed nobody can use the old values, so the new ones start afresh.
fn merged(
    core: &Core,
    txn: &TenantTxn,
    part: &PartId,
    before: Option<&SavedAccount>,
    fields: BTreeMap<String, Option<Secret>>,
) -> Result<Account, PartRefusal> {
    let workspace = txn.scope().workspace();
    let vault = core.vault.as_ref();
    let before = before.map(|saved| account::open(vault, workspace, part, &saved.sealed));
    let mut account = match before {
        None | Some(Err(VaultError::DoesNotOpen)) => Account::new(),
        Some(opened) => opened?,
    };
    for (name, value) in fields {
        match value {
            Some(value) => account.insert(name, value),
            None => account.remove(&name),
        };
    }
    Ok(account)
}

pub(crate) fn account_problems(
    manifest: &Manifest,
    fields: &BTreeMap<String, Option<Secret>>,
) -> Vec<FieldProblem> {
    let problems = fields.iter().filter_map(|(name, value)| {
        let message = value_problem(manifest, name, value.as_ref())?;
        Some(FieldProblem {
            path: name.clone(),
            message: message.to_owned(),
        })
    });
    problems.collect()
}

fn value_problem(manifest: &Manifest, name: &str, value: Option<&Secret>) -> Option<&'static str> {
    let mut known = manifest.credentials.fields.iter();
    if !known.any(|field| field.name == name) {
        return Some("There is no such field.");
    }
    let value = value?.reveal();
    if value.trim().is_empty() {
        return Some("It must be filled in.");
    }
    if value.chars().count() > LONGEST_VALUE {
        return Some("It is too long.");
    }
    if value.chars().any(char::is_control) {
        return Some("It holds a character that cannot be part of it.");
    }
    None
}

impl Core {
    fn known(&self, part: &PartId) -> Result<&Manifest, PartRefusal> {
        let manifest = self.installation.manifest(part);
        manifest.map(AsRef::as_ref).ok_or(PartRefusal::Unknown)
    }

    fn takes_account(&self, part: &PartId) -> bool {
        let plugin = self.installation.plugin(part);
        plugin.is_some_and(InstalledPlugin::takes_account)
    }

    /// Why a part cannot be switched off.
    fn lock(&self, manifest: &Manifest) -> Option<Lock> {
        if !self.is_locked(&manifest.id) {
            return None;
        }
        if manifest.always_on {
            return Some(Lock::AlwaysOn);
        }
        let needed_by = self.installation.needed_by(&manifest.id);
        if needed_by.is_empty() {
            return Some(Lock::ChosenByOperator);
        }
        let titles = needed_by.iter().map(|one| one.title.clone());
        Some(Lock::NeededBy(titles.collect()))
    }

    fn view(&self, manifest: &Arc<Manifest>, workspace: OneWorkspace<'_>) -> PartView {
        let saved = workspace.and_then(|(_, saved)| saved.get(&manifest.id));
        let chosen = saved.map_or_default(|part| part.settings.clone());
        let plugin = self.installation.plugin(&manifest.id);
        let account = saved.and_then(|part| part.account.as_ref());
        let view = |account: &SavedAccount| self.account_view(manifest, account, workspace);
        PartView {
            manifest: Arc::clone(manifest),
            on: workspace.is_some_and(|(_, saved)| self.is_on_with(manifest, saved)),
            lock: self.lock(manifest),
            configured: plugin.is_none_or(|plugin| self.fills_something(plugin, workspace)),
            lacks: plugin.and_then(|plugin| self.lack(plugin, workspace)),
            settings: manifest.settings.with_defaults(chosen),
            takes_account: self.takes_account(&manifest.id),
            account: account.map(view),
            more_accounts: saved.map_or_default(|part| {
                let more = part.more.iter().map(|more| MoreAccountView {
                    id: more.id,
                    label: more.label.clone(),
                    account: view(&more.account),
                });
                more.collect()
            }),
            uses_operators_account: account.is_none()
                && plugin.is_some_and(|plugin| self.has_account(plugin, workspace)),
        }
    }

    /// Whether at least one of the things a plugin offers works for a workspace. One that works with less than the whole
    /// account does not say so: a person still has to fill in the rest.
    fn fills_something(&self, plugin: &InstalledPlugin, workspace: OneWorkspace<'_>) -> bool {
        let is_work = |one: &&Registration| {
            one.seam != SeamKind::Service && !plugin.manifest.needs_less_for(&one.contract)
        };
        let mut registrations = plugin.registrations().iter().filter(is_work);
        registrations.any(|one| self.is_set_up(plugin, one, workspace))
    }

    /// What a plugin with a whole account still needs, in its own sentence. One that repeats a secret, or is no short
    /// line, is not shown.
    fn lack(&self, plugin: &InstalledPlugin, workspace: OneWorkspace<'_>) -> Option<String> {
        let is_whole = self.has_whole_account(plugin, workspace).unwrap_or(false);
        if !is_whole || !self.takes_account(plugin.id()) {
            return None;
        }
        let handle = self.handle(plugin, workspace).ok()?;
        let sentence = plugin.plugin.configured(&handle).err()?.person?;
        let account = self.account(plugin, workspace).ok()?;
        let secrets = given_secrets(&plugin.manifest, &plugin.env, account.as_ref());
        let is_shown = is_short_line(&sentence) && !secrets.are_in(sentence.as_bytes());
        is_shown.then_some(sentence)
    }

    fn has_account(&self, plugin: &InstalledPlugin, workspace: OneWorkspace<'_>) -> bool {
        self.account(plugin, workspace)
            .is_ok_and(|account| account.is_some())
    }

    /// An account that does not open, because the sealing key was changed, is shown without its fields.
    fn account_view(
        &self,
        manifest: &Manifest,
        saved: &SavedAccount,
        workspace: OneWorkspace<'_>,
    ) -> AccountView {
        let opened = workspace.and_then(|(workspace, _)| {
            let vault = self.vault.as_ref();
            account::open(vault, workspace.id, &manifest.id, &saved.sealed).ok()
        });
        let opened = opened.unwrap_or_default();
        let fields = manifest.credentials.fields.iter();
        let open_fields = fields.filter(|field| !field.secret);
        let shown = open_fields.filter_map(|field| {
            let value = opened.get(&field.name)?.reveal();
            Some((field.name.clone(), value.to_owned()))
        });
        AccountView {
            filled: opened.keys().cloned().collect(),
            shown: shown.collect(),
            saved_at: saved.saved_at,
        }
    }
}

fn is_short_line(sentence: &str) -> bool {
    sentence.chars().count() <= LONGEST_SENTENCE && !sentence.contains(char::is_control)
}
