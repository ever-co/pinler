// SPDX-License-Identifier: Apache-2.0
//! How a module finds other modules and plugins. The plugin host implements [`Directory`]; a module uses the typed
//! functions of its context instead.

use std::collections::BTreeMap;
use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{AnyContract, ContractRef, SeamKind};
use ever_pinler_core::name::PartId;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_core::secret::Secret;
use ever_pinler_db::DbErr;
use ever_pinler_http::ApiError;
use ever_pinler_jobs::JobError;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::Verified;
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::others::Neighbour;

/// Why a service or a plugin cannot be used now. A module treats all of them the same way in most places: it goes on
/// without.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Unavailable {
    /// No module and no plugin of this installation offers it.
    #[error("nothing here offers it")]
    NotInstalled,
    /// The workspace switched it off.
    #[error("it is switched off for this workspace")]
    SwitchedOff,
    /// The workspace connected no account, or the account lacks a credential.
    #[error("the workspace connected no account for it")]
    NotConnected,
    /// It was found and could not be built.
    #[error("{0}")]
    Failed(String),
}

impl Unavailable {
    /// It was found and could not be built.
    #[must_use]
    pub fn failed(error: impl std::fmt::Display) -> Self {
        Self::Failed(error.to_string())
    }

    pub(crate) fn other_contract() -> Self {
        Self::failed("the directory answered with another contract")
    }
}

impl From<DbErr> for Unavailable {
    fn from(error: DbErr) -> Self {
        Self::failed(error)
    }
}

impl From<Unavailable> for ApiError {
    fn from(unavailable: Unavailable) -> Self {
        let sentence = "A part of Pinler this needs is not available now.";
        let problem = Problem::unavailable("not_available", sentence);
        Self::from(problem).log(unavailable)
    }
}

impl From<Unavailable> for JobError {
    fn from(unavailable: Unavailable) -> Self {
        Self::retry(unavailable)
    }
}

/// An implementation and whose it is.
#[derive(Debug, Clone)]
pub struct Found {
    /// The plugin or module.
    pub part: PartId,
    /// The implementation, or why it could not be built.
    pub built: Result<AnyContract, Unavailable>,
}

/// A plugin and what a workspace did with it.
#[derive(Debug, Clone)]
pub struct PartState {
    /// What it says about itself.
    pub manifest: Arc<Manifest>,
    /// Whether it is on for the workspace.
    pub on: bool,
    /// Whether it has every setting and credential it needs, from the workspace or from the operator.
    pub configured: bool,
    /// The accounts the workspace saved beside its first one, which a connection may name.
    pub more_accounts: Vec<NamedAccount>,
}

/// An account a workspace saved for a plugin beside its first one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedAccount {
    /// Its id, which a connection keeps.
    pub id: Uuid,
    /// What a person recognises it by.
    pub label: String,
}

/// What a module can ask its host about a contract. Which of them fits follows from how many implementations of the
/// contract work side by side. [`ModuleContext`](crate::ModuleContext) checks it for every host while the server is
/// compiled, so a test host answers no question that a real one would leave without an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Question {
    /// The service of another module, for one workspace.
    Service,
    /// The one implementation the installation works with.
    Provider,
    /// Every implementation that is on for a workspace.
    OfWorkspace,
    /// Every implementation the installation built.
    OfInstallation,
    /// One plugin or all of them with an account: of the workspace, of the operator, or with none.
    WithAccount,
    /// Every plugin of the contract with its state in a workspace.
    States,
}

impl Question {
    /// Whether the question has an answer for contracts of this kind.
    #[must_use]
    pub const fn fits(self, seam: SeamKind) -> bool {
        match self {
            Self::Service => matches!(seam, SeamKind::Service),
            Self::Provider => matches!(seam, SeamKind::Provider | SeamKind::Service),
            Self::OfWorkspace => matches!(seam, SeamKind::Contribution | SeamKind::Connection),
            Self::OfInstallation => matches!(seam, SeamKind::Contribution),
            Self::WithAccount => matches!(seam, SeamKind::Connection),
            Self::States => !matches!(seam, SeamKind::Service),
        }
    }
}

/// Every module and plugin of the installation.
#[async_trait]
pub trait Directory: Send + Sync {
    /// The one implementation of a contract, for a workspace or for the installation.
    async fn one(
        &self,
        contract: &ContractRef,
        scope: Option<&TenantScope>,
    ) -> Result<AnyContract, Unavailable>;

    /// Every implementation that is on for a workspace, in the order of their ids. One that fails stands in the list with
    /// its reason, so it keeps nobody from the others.
    async fn every(
        &self,
        contract: &ContractRef,
        scope: &TenantScope,
    ) -> Result<Vec<Found>, Unavailable>;

    /// Every implementation the installation built, whatever a workspace switched on, in the order of their ids. It is
    /// for work before anybody is in a workspace, such as signing in.
    async fn installed(&self, contract: &ContractRef) -> Result<Vec<Found>, Unavailable>;

    /// Every plugin of a connection contract, built with the account of the operator, in the order of their ids. One
    /// for which the operator set no whole account is not among them.
    async fn of_the_operator(&self, contract: &ContractRef) -> Result<Vec<Found>, Unavailable>;

    /// One plugin of a connection contract with nobody's account, on or off.
    async fn without_account(
        &self,
        contract: &ContractRef,
        part: &PartId,
    ) -> Result<AnyContract, Unavailable>;

    /// One plugin with the account of a workspace.
    async fn connected(
        &self,
        contract: &ContractRef,
        scope: &TenantScope,
        part: &PartId,
    ) -> Result<AnyContract, Unavailable>;

    /// One plugin with the account of a workspace as it would be after saving these fields: a field named here takes
    /// this value, and `None` empties it. Nothing is written. A failure names fields, never their values.
    async fn connected_with(
        &self,
        contract: &ContractRef,
        scope: &TenantScope,
        part: &PartId,
        fields: BTreeMap<String, Option<Secret>>,
    ) -> Result<AnyContract, Unavailable>;

    /// Every plugin that fills a contract, with its state in a workspace.
    async fn states(
        &self,
        contract: &ContractRef,
        scope: &TenantScope,
    ) -> Result<Vec<PartState>, Unavailable>;

    /// What a workspace set for a part, with every default filled in.
    async fn settings(
        &self,
        part: &PartId,
        scope: &TenantScope,
    ) -> Result<Map<String, Value>, Unavailable>;

    /// Asks the service behind a plugin whether the saved account works.
    async fn verify(&self, part: &PartId, scope: &TenantScope) -> Result<Verified, Unavailable>;

    /// Every module that runs with what it works with, and whether it is on for this workspace. This crate runs what they
    /// declared for others and hands none of them on. A host of one module alone has no other.
    async fn neighbours(&self, _scope: &TenantScope) -> Result<Vec<Neighbour>, Unavailable> {
        Ok(Vec::new())
    }

    /// Every module of the build, also those the operator left out, each after the ones it requires. For what modules hold
    /// about one person, which does not depend on a switch. A host of one module alone has no other.
    async fn everyone(&self) -> Result<Vec<Neighbour>, Unavailable> {
        Ok(Vec::new())
    }

    /// One plugin with an account the workspace saved beside its first one. A host that keeps one account per plugin
    /// knows no other.
    async fn connected_as(
        &self,
        _contract: &ContractRef,
        _scope: &TenantScope,
        _part: &PartId,
        _account: Uuid,
    ) -> Result<AnyContract, Unavailable> {
        Err(Unavailable::NotConnected)
    }
}
