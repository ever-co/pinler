// SPDX-License-Identifier: Apache-2.0
//! The trait a plugin implements.

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, AnyContract, CallError, Contract, ContractRef, SeamKind};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::host::HostHandle;
use crate::manifest::Manifest;

/// Builds an implementation of one contract for one use.
pub type Factory = Arc<dyn Fn(HostHandle) -> Answer<AnyContract> + Send + Sync>;

/// A contract with the factory that builds it.
#[derive(Clone)]
pub struct Registration {
    /// The contract.
    pub contract: ContractRef,
    /// How many implementations of it work side by side.
    pub seam: SeamKind,
    /// Builds an implementation.
    pub factory: Factory,
}

impl std::fmt::Debug for Registration {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "Registration({})", self.contract)
    }
}

/// Takes what a plugin provides.
#[derive(Debug, Default)]
pub struct Registrar {
    registrations: Vec<Registration>,
}

impl Registrar {
    /// Registers how `C` is built. The host calls the factory once for a provider or a contribution, and once per use
    /// for a connection, each time with a handle that holds what was granted and the opened credentials.
    pub fn provide<C: Contract + ?Sized>(
        &mut self,
        factory: impl Fn(HostHandle) -> Answer<Arc<C>> + Send + Sync + 'static,
    ) {
        self.registrations.push(Registration {
            contract: C::CONTRACT,
            seam: C::SEAM,
            factory: Arc::new(move |host| factory(host).map(AnyContract::new::<C>)),
        });
    }

    /// What was registered.
    #[must_use]
    pub fn into_registrations(self) -> Vec<Registration> {
        self.registrations
    }
}

/// What a check of saved credentials found. It is advice for a person and never refuses a saved account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Verified {
    /// The other service accepted them.
    Works {
        /// A sentence about the account.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        note: Option<String>,
    },
    /// The other service refused them.
    Refused {
        /// What a person can do.
        sentence: String,
    },
    /// This plugin cannot check without using the account.
    NotSupported,
}

/// A plugin. It declares itself and hands out factories; it does nothing on its own.
#[async_trait]
pub trait Plugin: Send + Sync {
    /// What it is and what it asks for. The answer never changes while the program runs.
    fn manifest(&self) -> Manifest;

    /// Registers an implementation for every contract the manifest provides.
    fn register(&self, registrar: &mut Registrar);

    /// Whether it can work with the settings in this handle. The host has already checked that the variables and
    /// credentials the manifest asks for are there; a plugin with a richer rule adds it here.
    ///
    /// A halt says that something is not set. The server then starts without a plugin nobody named, and its log says
    /// why. Any other error says that a value is set and of no use, which stops the start when the plugin is the one
    /// the installation works with.
    fn configured(&self, host: &HostHandle) -> Answer<()> {
        let _ = host;
        Ok(())
    }

    /// The same for one of its contracts. A plugin that fills one of them with less than the whole account, as its
    /// manifest says with `enough_for`, answers here for that one.
    fn configured_for(&self, contract: &ContractRef, host: &HostHandle) -> Answer<()> {
        let _ = contract;
        self.configured(host)
    }

    /// What the operator should know although the plugin works, as one line for the log of the server: that a setting
    /// turned a check off, for example. The host asks once, at the start, a plugin that works for the whole
    /// installation. The line names a variable and never repeats its value.
    fn advice(&self, host: &HostHandle) -> Option<String> {
        let _ = host;
        None
    }

    /// Asks the other service whether the saved credentials work. A person starts this, never the host.
    async fn verify(&self, host: HostHandle) -> Answer<Verified> {
        let _ = host;
        Ok(Verified::NotSupported)
    }
}

/// What differs between the manifest of a plugin and what it registers.
#[must_use]
pub fn registration_problems(plugin: &dyn Plugin) -> Vec<String> {
    let manifest = plugin.manifest();
    let mut registrar = Registrar::default();
    plugin.register(&mut registrar);
    let registered = registrar.into_registrations();
    let mut problems = Vec::new();
    for provided in &manifest.provides {
        let built = registered
            .iter()
            .any(|registration| registration.contract == provided.contract);
        if !built {
            problems.push(format!(
                "{} is in the manifest and not registered",
                provided.contract
            ));
        }
    }
    for registration in &registered {
        let declared = manifest
            .provides
            .iter()
            .any(|provided| provided.contract == registration.contract);
        if !declared {
            problems.push(format!(
                "{} is registered and not in the manifest",
                registration.contract
            ));
        }
    }
    problems
}

/// The error for a part of a contract a plugin does not fill.
#[must_use]
pub fn not_offered(what: &str) -> CallError {
    CallError::permanent("not_offered", format!("this plugin does not offer {what}"))
}
