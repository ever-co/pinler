// SPDX-License-Identifier: Apache-2.0
//! Building a plugin: whose account it works with, and the handle with exactly what it was granted.

use std::collections::BTreeSet;
use std::sync::{Arc, Weak};

use ever_pinler_core::contract::{AnyContract, CallWorkspace, ContractRef, Failure};
use ever_pinler_core::env::DeclaredEnv;
use ever_pinler_core::principal::{Workspace, WorkspaceKind};
use ever_pinler_core::secret::Secret;
use ever_pinler_module_api::Unavailable;
use ever_pinler_plugin_api::Capability;
use ever_pinler_plugin_api::host::{Credentials, HostHandle};
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::Registration;
use ever_pinler_plugin_api::settings::SettingsSchema;
use serde_json::{Map, Value};

use crate::account::{self, Account};
use crate::contracts::PluginContracts;
use crate::folder::DiskFolder;
use crate::given_secrets::GivenSecrets;
use crate::host::Core;
use crate::installation::InstalledPlugin;
use crate::mail_ways::may_send_mail;
use crate::outbound::{ChosenBy, GrantedHosts, GrantedOutbound, NamedValue};
use crate::records::SavedParts;
use crate::wires::{GrantedServers, GrantedWires};

/// Why a plugin was not built.
pub(crate) enum NotBuilt {
    /// It is not set up, which is no mistake as long as nobody named it.
    NotSetUp(String),
    /// A value that is set is of no use to it.
    SetUpWrong(String),
    /// It is set up and failed.
    Broken(String),
}

/// A workspace with what it saved. None stands for the whole installation.
pub(crate) type OneWorkspace<'a> = Option<(&'a Workspace, &'a SavedParts)>;

impl Core {
    /// Builds a plugin for the installation or for one workspace.
    pub(crate) fn build(
        &self,
        plugin: &InstalledPlugin,
        registration: &Registration,
        workspace: OneWorkspace<'_>,
    ) -> Result<AnyContract, NotBuilt> {
        let lack = plugin.lacks().filter(|_| workspace.is_none());
        if let Some(lack) = lack {
            return Err(NotBuilt::NotSetUp(lack));
        }
        let handle = self
            .handle(plugin, workspace)
            .map_err(|error| NotBuilt::Broken(error.to_string()))?;
        let is_set_up = plugin
            .plugin
            .configured_for(&registration.contract, &handle);
        is_set_up.map_err(|error| match error.kind {
            Failure::Halt => NotBuilt::NotSetUp(error.to_string()),
            _ => NotBuilt::SetUpWrong(error.to_string()),
        })?;
        (registration.factory)(handle).map_err(|error| NotBuilt::Broken(error.to_string()))
    }

    /// The account a plugin works with: the one of the workspace, or else the one of the operator where that is allowed.
    /// The two are never mixed.
    pub(crate) fn account(
        &self,
        plugin: &InstalledPlugin,
        workspace: OneWorkspace<'_>,
    ) -> Result<Option<Account>, Unavailable> {
        let Some((workspace, saved)) = workspace else {
            return Ok(plugin.account_of_operator());
        };
        let own = saved
            .get(plugin.id())
            .and_then(|part| part.account.as_ref());
        if let Some(own) = own {
            let vault = self.vault.as_ref();
            let opened = account::open(vault, workspace.id, plugin.id(), &own.sealed);
            return opened.map(Some).map_err(Unavailable::failed);
        }
        if account::may_use_the_operators(workspace.kind) {
            return Ok(plugin.account_of_operator());
        }
        Ok(None)
    }

    /// What a plugin gets: its settings, its account, and the parts of the host it was granted.
    pub(crate) fn handle(
        &self,
        plugin: &InstalledPlugin,
        workspace: OneWorkspace<'_>,
    ) -> Result<HostHandle, Unavailable> {
        let saved = workspace.and_then(|(_, saved)| saved.get(plugin.id()));
        let account = self.account(plugin, workspace)?;
        let is_own_account = saved.is_some_and(|part| part.account.is_some());
        let may_see_operators = workspace.is_none() || (account.is_some() && !is_own_account);
        let env = if may_see_operators {
            plugin.env.clone()
        } else {
            without_the_operators_account(plugin)
        };
        let means = Means {
            env,
            account,
            is_own_account,
            may_go_inside: may_go_inside(workspace),
        };
        Ok(self.handle_with(plugin, workspace, means))
    }

    /// What a plugin gets without an account: every setting by default, and the values of the operator
    /// without the fields of an account.
    pub(crate) fn handle_without_account(&self, plugin: &InstalledPlugin) -> HostHandle {
        let means = Means {
            env: without_the_operators_account(plugin),
            account: None,
            is_own_account: false,
            may_go_inside: false,
        };
        self.handle_with(plugin, None, means)
    }

    fn handle_with(
        &self,
        plugin: &InstalledPlugin,
        workspace: OneWorkspace<'_>,
        means: Means,
    ) -> HostHandle {
        let Means {
            env,
            account,
            is_own_account,
            may_go_inside,
        } = means;
        let saved = workspace.and_then(|(_, saved)| saved.get(plugin.id()));
        let chosen = saved.map_or_default(|part| part.settings.clone());
        let holds_operators_secret = env.secrets().next().is_some()
            || (!is_own_account && holds_a_secret(&plugin.manifest, account.as_ref()));
        let readable = account.clone().map(|account| readable(plugin, account));
        let values = Values {
            env: &env,
            schema: &plugin.manifest.settings,
            settings: plugin.manifest.settings.with_defaults(chosen),
            account,
            is_own_account,
        };

        let mut builder = HostHandle::builder(plugin.id().clone(), Arc::clone(&self.clock));
        for capability in &plugin.capabilities {
            builder = match capability {
                Capability::Http(rules) => builder.outbound(Arc::new(GrantedOutbound {
                    part: plugin.id().clone(),
                    secrets: given_secrets(&plugin.manifest, &env, readable.as_ref()),
                    client: Arc::clone(&self.outbound),
                    may_send_mail: may_send_mail(&plugin.manifest),
                    hosts: GrantedHosts::of(rules, holds_operators_secret, |name| {
                        values.named(name)
                    }),
                    workspace: workspace.map(|(one, _)| one.id),
                })),
                Capability::Tcp(rules) => builder.wires(Arc::new(GrantedWires {
                    part: plugin.id().clone(),
                    client: Arc::clone(&self.wires),
                    servers: GrantedServers::of(rules, holds_operators_secret, |name| {
                        values.named(name)
                    }),
                    may_go_inside,
                    workspace: workspace.map(|(one, _)| one.id),
                })),
                Capability::Folder(variable) => match env.get(variable) {
                    Some(folder) => builder.folder(Arc::new(DiskFolder(folder.into()))),
                    None => builder,
                },
                _ => builder,
            };
        }
        if let Some((workspace, _)) = workspace {
            builder = builder.workspace(CallWorkspace {
                id: workspace.id,
                kind: workspace.kind,
            });
        }
        let wanted = wanted_contracts(&plugin.manifest);
        if !wanted.is_empty() {
            builder = builder.contracts(Arc::new(PluginContracts {
                core: Weak::clone(&self.link),
                wanted,
                workspace: workspace.map(|(one, saved)| (one.clone(), saved.clone())),
            }));
        }
        if let Some(readable) = readable {
            builder = builder.credentials(Credentials::new(readable));
        }
        let certificates = self.installation.certificates();
        let builder = builder.certificates(certificates);
        builder.settings(values.settings).env(env).build()
    }

    /// What plugins ask for and this host cannot give.
    pub(crate) fn unknown_wishes(&self) -> Vec<String> {
        let mut problems = Vec::new();
        for plugin in self.installation.plugins() {
            let wishes = plugin.capabilities.iter().filter(|wish| !is_given(wish));
            problems.extend(wishes.map(|wish| {
                let (id, wish) = (plugin.id(), wish.name());
                format!("{id}: this host does not give {wish} to plugins yet")
            }));
        }
        problems
    }
}

/// What a plugin works with: the values of the operator it may see, and an account.
struct Means {
    env: DeclaredEnv,
    account: Option<Account>,
    is_own_account: bool,
    may_go_inside: bool,
}

/// Whether connections may go to the mail servers inside the operator's network. Many of these take mail from every
/// computer beside them without a password, so no stranger reaches one: neither who may not use the operator's accounts,
/// nor who tries the public demo and types a server there. None stands for the installation, the operator's own work.
fn may_go_inside(workspace: OneWorkspace<'_>) -> bool {
    workspace.is_none_or(|(Workspace { kind, .. }, _)| {
        account::may_use_the_operators(*kind) && *kind != WorkspaceKind::Demo
    })
}

/// The values a capability can name.
struct Values<'a> {
    env: &'a DeclaredEnv,
    schema: &'a SettingsSchema,
    settings: Map<String, Value>,
    account: Option<Account>,
    is_own_account: bool,
}

impl Values<'_> {
    fn named(&self, name: &str) -> Option<NamedValue> {
        let secret = || self.env.secret(name).map(Secret::reveal);
        if let Some(value) = self.env.get(name).or_else(secret) {
            return Some(NamedValue::new(value, ChosenBy::Operator));
        }
        if let Some(value) = self.settings.get(name) {
            let by = if self.is_default(name, value) {
                ChosenBy::Plugin
            } else {
                ChosenBy::Workspace
            };
            return Some(NamedValue::new(value.as_str()?, by));
        }
        let value = self.account.as_ref()?.get(name).map(Secret::reveal)?;
        let by = if self.is_own_account {
            ChosenBy::Workspace
        } else {
            ChosenBy::Operator
        };
        Some(NamedValue::new(value, by))
    }

    fn is_default(&self, name: &str, value: &Value) -> bool {
        let mut fields = self.schema.fields.iter();
        let field = fields.find(|field| field.name == name);
        field.and_then(|field| field.default.as_ref()) == Some(value)
    }
}

/// Whether this host has what a capability is about.
const fn is_given(capability: &Capability) -> bool {
    match capability {
        Capability::Http(_)
        | Capability::Tcp(_)
        | Capability::Secrets(_)
        | Capability::Folder(_)
        | Capability::Model
        | Capability::Mail => true,
        Capability::Subscribe(_)
        | Capability::Publish(_)
        | Capability::ReadData(_)
        | Capability::WriteData(_)
        | Capability::KeyValue => false,
    }
}

fn wanted_contracts(manifest: &Manifest) -> Vec<ContractRef> {
    let wanted = manifest.uses.iter().chain(&manifest.requires);
    wanted.cloned().collect()
}

/// The variables without those that hold the account of the operator. Beside the account of a workspace, or without any,
/// a plugin must not find them.
fn without_the_operators_account(plugin: &InstalledPlugin) -> DeclaredEnv {
    let fields = plugin.manifest.credentials.fields.iter();
    let variables = fields.filter_map(|field| field.variable.as_deref());
    plugin.env.without(variables)
}

/// The fields of an account without the secrets the plugin was not granted.
fn readable(plugin: &InstalledPlugin, account: Account) -> Account {
    let secrets = plugin
        .capabilities
        .iter()
        .filter_map(|capability| match capability {
            Capability::Secrets(names) => Some(names),
            _ => None,
        });
    let granted: BTreeSet<&String> = secrets.flatten().collect();
    let is_secret = |name: &str| is_secret_field(&plugin.manifest, name);
    let fields = account.into_iter();
    fields
        .filter(|(name, _)| !is_secret(name) || granted.contains(name))
        .collect()
}

/// The secrets a plugin finds in its handle.
pub(crate) fn given_secrets(
    manifest: &Manifest,
    env: &DeclaredEnv,
    account: Option<&Account>,
) -> GivenSecrets {
    let fields = account.into_iter().flatten();
    let fields = fields.filter(|(name, _)| is_secret_field(manifest, name));
    let values = fields.map(|(_, value)| value);
    GivenSecrets::new(values.chain(env.secrets()).cloned())
}

fn holds_a_secret(manifest: &Manifest, account: Option<&Account>) -> bool {
    let mut names = account.into_iter().flat_map(Account::keys);
    names.any(|name| is_secret_field(manifest, name))
}

fn is_secret_field(manifest: &Manifest, name: &str) -> bool {
    let mut fields = manifest.credentials.fields.iter();
    fields.any(|field| field.name == name && field.secret)
}
