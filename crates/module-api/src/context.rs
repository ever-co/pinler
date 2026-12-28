// SPDX-License-Identifier: Apache-2.0
//! What a module works with.

use std::collections::BTreeMap;
use std::sync::Arc;

use ever_pinler_core::clock::Clock;
use ever_pinler_core::contract::{Call, Contract};
use ever_pinler_core::env::DeclaredEnv;
use ever_pinler_core::id::{CallId, IdGenerator};
use ever_pinler_core::name::{ModuleId, PartId};
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_core::secret::Secret;
use ever_pinler_db::{Db, DbErr, TenantTxn};
use ever_pinler_events::{ModuleAudit, ModuleEvents};
use ever_pinler_jobs::ModuleJobs;
use ever_pinler_metrics::Metrics;
use ever_pinler_plugin_api::outbound::Outbound;
use ever_pinler_plugin_api::plugin::Verified;
use ever_pinler_vault::Vault;
use serde::de::DeserializeOwned;
use serde_json::Value;
use time::{Duration, OffsetDateTime};
use url::Url;
use uuid::Uuid;

use crate::directory::{Directory, Found, PartState, Question, Unavailable};
use crate::outbound::WorkspaceOutbound;
use crate::parts::Parts;
use crate::personal::PersonErases;
use crate::workspaces::Workspaces;

/// How long a module waits for a service of another one while it answers a request.
const SERVICE_WAIT: Duration = Duration::seconds(15);

/// The parts of a [`ModuleContext`]. The host fills them in, and the test of a module.
#[expect(
    missing_debug_implementations,
    reason = "its parts are services, not values"
)]
pub struct ContextParts {
    /// The module it is for.
    pub module: ModuleId,
    /// The database.
    pub db: Db,
    /// The time.
    pub clock: Arc<dyn Clock>,
    /// New ids.
    pub ids: Arc<dyn IdGenerator>,
    /// The variables the manifest declares.
    pub env: DeclaredEnv,
    /// The address people open Pinler at, when the operator set one.
    pub public_url: Option<Url>,
    /// The queue, with the kinds of this module.
    pub jobs: ModuleJobs,
    /// The outbox, with the events of this module.
    pub events: ModuleEvents,
    /// The audit record, with the entries of this module.
    pub audit: ModuleAudit,
    /// Sealing.
    pub vault: Arc<dyn Vault>,
    /// Calls to other servers.
    pub outbound: Arc<dyn Outbound>,
    /// Measurements.
    pub metrics: Arc<dyn Metrics>,
    /// The list of workspaces.
    pub workspaces: Arc<dyn Workspaces>,
    /// Other modules, and plugins.
    pub directory: Arc<dyn Directory>,
    /// What workspaces switch, set and connect.
    pub parts: Arc<dyn Parts>,
    /// The people who are erased in every module.
    pub erases: Arc<dyn PersonErases>,
}

/// What a module works with: in a handler of a route, a job, a task, an event and a service. A copy is cheap and shares
/// the same parts.
///
/// It never leads to the context of another module. What that one declared for others runs here and answers:
///
/// ```compile_fail,E0624
/// # use ever_pinler_core::scope::TenantScope;
/// # use ever_pinler_module_api::ModuleContext;
/// # async fn reach(cx: &ModuleContext, scope: &TenantScope) {
/// let theirs = cx.neighbours(scope).await;
/// # }
/// ```
///
/// ```compile_fail,E0616
/// # use ever_pinler_module_api::{ModuleContext, Neighbour};
/// # fn reach(neighbour: Neighbour) -> ModuleContext {
/// neighbour.cx
/// # }
/// ```
#[derive(Clone)]
pub struct ModuleContext(Arc<ContextParts>);

impl ModuleContext {
    /// A context of these parts.
    #[must_use]
    pub fn new(parts: ContextParts) -> Self {
        Self(Arc::new(parts))
    }

    /// The module it is for.
    #[must_use]
    pub fn module(&self) -> &ModuleId {
        &self.0.module
    }

    /// The database.
    #[must_use]
    pub fn db(&self) -> &Db {
        &self.0.db
    }

    /// Begins a transaction for the data of one workspace.
    pub async fn txn(&self, scope: &TenantScope) -> Result<TenantTxn, DbErr> {
        self.0.db.tenant_txn(scope).await
    }

    /// The current time.
    #[must_use]
    pub fn now(&self) -> OffsetDateTime {
        self.0.clock.now()
    }

    /// New ids.
    #[must_use]
    pub fn ids(&self) -> &dyn IdGenerator {
        self.0.ids.as_ref()
    }

    /// The values of the variables the manifest declares.
    #[must_use]
    pub fn env(&self) -> &DeclaredEnv {
        &self.0.env
    }

    /// The address people open Pinler at, when the operator set one.
    #[must_use]
    pub fn public_url(&self) -> Option<&Url> {
        self.0.public_url.as_ref()
    }

    /// Queues jobs of this module.
    #[must_use]
    pub fn jobs(&self) -> &ModuleJobs {
        &self.0.jobs
    }

    /// Sends events of this module.
    #[must_use]
    pub fn events(&self) -> &ModuleEvents {
        &self.0.events
    }

    /// Writes down who changed what.
    #[must_use]
    pub fn audit(&self) -> &ModuleAudit {
        &self.0.audit
    }

    /// Seals and opens credentials.
    #[must_use]
    pub fn vault(&self) -> &dyn Vault {
        self.0.vault.as_ref()
    }

    /// Calls other servers for the installation itself, or for a visitor without a workspace. Whatever is done for a
    /// workspace calls through [`outbound_for`](Self::outbound_for).
    #[must_use]
    pub fn outbound(&self) -> &dyn Outbound {
        self.0.outbound.as_ref()
    }

    /// Calls other servers for this workspace, within its share.
    #[must_use]
    pub fn outbound_for(&self, scope: &TenantScope) -> WorkspaceOutbound {
        WorkspaceOutbound::new(Arc::clone(&self.0.outbound), scope.workspace())
    }

    /// Takes measurements.
    #[must_use]
    pub fn metrics(&self) -> &dyn Metrics {
        self.0.metrics.as_ref()
    }

    /// The list of workspaces.
    #[must_use]
    pub fn workspaces(&self) -> &dyn Workspaces {
        self.0.workspaces.as_ref()
    }

    /// What workspaces switch, set and connect. For the modules that show it to an owner; every other module asks for
    /// its own [`settings`](Self::settings).
    #[must_use]
    pub fn parts(&self) -> &dyn Parts {
        self.0.parts.as_ref()
    }

    pub(crate) fn directory(&self) -> &dyn Directory {
        self.0.directory.as_ref()
    }

    pub(crate) fn erases(&self) -> &dyn PersonErases {
        self.0.erases.as_ref()
    }

    /// What the workspace set for this module, checked against the manifest and with every default filled in.
    pub async fn settings<T: DeserializeOwned>(
        &self,
        scope: &TenantScope,
    ) -> Result<T, Unavailable> {
        let part = PartId::from(self.0.module.clone());
        let values = self.0.directory.settings(&part, scope).await?;
        serde_json::from_value(Value::Object(values)).map_err(Unavailable::failed)
    }

    /// A call to a service of another module, for this workspace.
    #[must_use]
    pub fn call(&self, workspace: &Workspace) -> Call {
        self.installation_call()
            .in_workspace(workspace.id, workspace.kind)
    }

    /// A call to a service of another module before a workspace is known, such as who signed in.
    #[must_use]
    pub fn installation_call(&self) -> Call {
        let deadline = self.now() + SERVICE_WAIT;
        Call::new(CallId::new(self.ids()), deadline)
    }

    /// A service of another module, when that module is there and on for this workspace.
    pub async fn service<C: Contract + ?Sized>(
        &self,
        scope: &TenantScope,
    ) -> Result<Arc<C>, Unavailable> {
        const {
            assert!(
                Question::Service.fits(C::SEAM),
                "only another module offers a service"
            );
        };
        let directory = &self.0.directory;
        let found = directory.one(&C::CONTRACT, Some(scope)).await?;
        found.get::<C>().ok_or_else(Unavailable::other_contract)
    }

    /// The one implementation of a contract the installation works with, such as mail, or a service another module
    /// offers before there is a workspace.
    pub async fn provider<C: Contract + ?Sized>(&self) -> Result<Arc<C>, Unavailable> {
        const {
            assert!(
                Question::Provider.fits(C::SEAM),
                "the installation has many of them"
            );
        };
        let found = self.0.directory.one(&C::CONTRACT, None).await?;
        found.get::<C>().ok_or_else(Unavailable::other_contract)
    }

    /// Every implementation of a contract that is on for this workspace, such as page rules, in a stable order, and
    /// beside them those that could not be built.
    pub async fn contributions<C: Contract + ?Sized>(
        &self,
        scope: &TenantScope,
    ) -> Result<Contributions<C>, Unavailable> {
        const {
            assert!(
                Question::OfWorkspace.fits(C::SEAM),
                "there is one of them, so ask for it"
            );
        };
        let found = self.0.directory.every(&C::CONTRACT, scope).await?;
        Ok(sorted_out(found))
    }

    /// Every implementation of a contribution contract the installation built, whatever a workspace switched on, in a
    /// stable order. It is for work before anybody is in a workspace, such as signing in with the account of another
    /// server. A plugin with settings of a workspace is built for each use, so it is not among them.
    ///
    /// A connection is built for the account it works with, so it is asked for with
    /// [`operator_connections`](Self::operator_connections) or with [`connected`](Self::connected). Asked for here it does
    /// not compile:
    ///
    /// ```compile_fail,E0080
    /// # use std::pin::Pin;
    /// # use ever_pinler_core::contract::Nothing;
    /// # use ever_pinler_module_api::ModuleContext;
    /// ever_pinler_core::contract! {
    ///     /// A supplier with an account.
    ///     pub trait Supplier = "example.supplier" @ 1, Connection {
    ///         /// Whether it answers.
    ///         fn answers(Nothing) -> bool as "answers", resend Safe;
    ///     }
    /// }
    /// async fn ask(cx: &ModuleContext) {
    ///     let _ = cx.installation_contributions::<dyn Supplier>().await;
    /// }
    /// # let _: fn(&ModuleContext) -> Pin<Box<dyn Future<Output = ()> + '_>> = |cx| Box::pin(ask(cx));
    /// ```
    ///
    /// ```
    /// # use std::pin::Pin;
    /// # use ever_pinler_core::contract::Nothing;
    /// # use ever_pinler_module_api::ModuleContext;
    /// # ever_pinler_core::contract! {
    /// #     /// A supplier with an account.
    /// #     pub trait Supplier = "example.supplier" @ 1, Connection {
    /// #         /// Whether it answers.
    /// #         fn answers(Nothing) -> bool as "answers", resend Safe;
    /// #     }
    /// # }
    /// async fn ask(cx: &ModuleContext) {
    ///     let _ = cx.operator_connections::<dyn Supplier>().await;
    /// }
    /// # let _: fn(&ModuleContext) -> Pin<Box<dyn Future<Output = ()> + '_>> = |cx| Box::pin(ask(cx));
    /// ```
    pub async fn installation_contributions<C: Contract + ?Sized>(
        &self,
    ) -> Result<Contributions<C>, Unavailable> {
        const {
            assert!(
                Question::OfInstallation.fits(C::SEAM),
                "the installation builds none of them by itself"
            );
        };
        let found = self.0.directory.installed(&C::CONTRACT).await?;
        Ok(sorted_out(found))
    }

    /// Every plugin of a connection contract with the account of the operator, in a stable order. It is for what the
    /// installation does for itself and the operator pays for, such as a daily test of each supplier.
    ///
    /// Nothing a workspace asked for may use it. [`Self::connected`] gives a workspace the account of the operator where
    /// it may spend it, and nowhere else.
    pub async fn operator_connections<C: Contract + ?Sized>(
        &self,
    ) -> Result<Contributions<C>, Unavailable> {
        const {
            assert!(
                Question::WithAccount.fits(C::SEAM),
                "it works with no account"
            );
        };
        let found = self.0.directory.of_the_operator(&C::CONTRACT).await?;
        Ok(sorted_out(found))
    }

    /// A plugin of a connection contract with nobody's account, for what reads only its input and spends nothing, such as
    /// the plan of a run. It answers for a plugin that is off or not connected too.
    pub async fn without_account<C: Contract + ?Sized>(
        &self,
        part: &PartId,
    ) -> Result<Arc<C>, Unavailable> {
        const {
            assert!(
                Question::WithAccount.fits(C::SEAM),
                "it works with no account"
            );
        };
        let directory = &self.0.directory;
        let found = directory.without_account(&C::CONTRACT, part).await?;
        found.get::<C>().ok_or_else(Unavailable::other_contract)
    }

    /// A plugin with the account this workspace connected, built for this one use.
    pub async fn connected<C: Contract + ?Sized>(
        &self,
        scope: &TenantScope,
        part: &PartId,
    ) -> Result<Arc<C>, Unavailable> {
        const {
            assert!(
                Question::WithAccount.fits(C::SEAM),
                "it works with no account"
            );
        };
        let directory = &self.0.directory;
        let found = directory.connected(&C::CONTRACT, scope, part).await?;
        found.get::<C>().ok_or_else(Unavailable::other_contract)
    }

    /// A plugin with the account of this workspace as it would be after saving these fields, built for this one use
    /// without saving them, so values can be tried before they are kept. A field named here takes this value, and `None`
    /// empties it.
    pub async fn connected_with<C: Contract + ?Sized>(
        &self,
        scope: &TenantScope,
        part: &PartId,
        fields: BTreeMap<String, Option<Secret>>,
    ) -> Result<Arc<C>, Unavailable> {
        const {
            assert!(
                Question::WithAccount.fits(C::SEAM),
                "it works with no account"
            );
        };
        let directory = &self.0.directory;
        let found = directory
            .connected_with(&C::CONTRACT, scope, part, fields)
            .await?;
        found.get::<C>().ok_or_else(Unavailable::other_contract)
    }

    /// A plugin with the account a connection names: one the workspace saved beside its first, or the first when it
    /// names none. Built for this one use.
    pub async fn connected_as<C: Contract + ?Sized>(
        &self,
        scope: &TenantScope,
        part: &PartId,
        account: Option<Uuid>,
    ) -> Result<Arc<C>, Unavailable> {
        let Some(account) = account else {
            return self.connected::<C>(scope, part).await;
        };
        const {
            assert!(
                Question::WithAccount.fits(C::SEAM),
                "it works with no account"
            );
        };
        let directory = &self.0.directory;
        let found = directory
            .connected_as(&C::CONTRACT, scope, part, account)
            .await?;
        found.get::<C>().ok_or_else(Unavailable::other_contract)
    }

    /// Asks the service behind a plugin whether the account of this workspace works. A person starts this.
    pub async fn verify(
        &self,
        scope: &TenantScope,
        part: &PartId,
    ) -> Result<Verified, Unavailable> {
        self.0.directory.verify(part, scope).await
    }

    /// Every plugin that fills a contract with its state in this workspace, for a list a person chooses from.
    pub async fn plugins<C: Contract + ?Sized>(
        &self,
        scope: &TenantScope,
    ) -> Result<Vec<PartState>, Unavailable> {
        const {
            assert!(Question::States.fits(C::SEAM), "no plugin offers a service");
        };
        self.0.directory.states(&C::CONTRACT, scope).await
    }
}

impl std::fmt::Debug for ModuleContext {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "ModuleContext({})", self.0.module)
    }
}

/// Every implementation of a contract that is on for a workspace.
#[derive(Debug)]
pub struct Contributions<C: ?Sized> {
    /// Those that can be called.
    pub working: Vec<Contribution<C>>,
    /// Those that are on and could not be built. The others go on without them, and whoever asked says so in its result or
    /// its log, because a person has to mend them.
    pub broken: Vec<BrokenPart>,
}

/// The implementations that work, and beside them those that could not be built.
fn sorted_out<C: Contract + ?Sized>(found: Vec<Found>) -> Contributions<C> {
    let mut contributions = Contributions {
        working: Vec::new(),
        broken: Vec::new(),
    };
    for Found { part, built } in found {
        let contract =
            built.and_then(|built| built.get::<C>().ok_or_else(Unavailable::other_contract));
        match contract {
            Ok(contract) => contributions.working.push(Contribution { part, contract }),
            Err(why) => contributions.broken.push(BrokenPart { part, why }),
        }
    }
    contributions
}

/// A part that is on and could not be built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrokenPart {
    /// The plugin or module.
    pub part: PartId,
    /// What went wrong, for the log.
    pub why: Unavailable,
}

/// One of several implementations of a contract, and whose it is.
pub struct Contribution<C: ?Sized> {
    /// The plugin or module.
    pub part: PartId,
    /// The implementation.
    pub contract: Arc<C>,
}

impl<C: ?Sized> std::fmt::Debug for Contribution<C> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "Contribution({})", self.part)
    }
}
