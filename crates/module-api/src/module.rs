// SPDX-License-Identifier: Apache-2.0
//! The trait a module implements.

use std::sync::Arc;

use ever_pinler_core::access::{AccessRule, PermissionDecl, ScopeDecl};
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{AnyContract, Contract, ContractRef};
use ever_pinler_core::env::DeclaredEnv;
use ever_pinler_core::name::{ModuleId, ToolName};
use ever_pinler_db::MigrationSet;
use ever_pinler_events::{AuditDecl, ConsumerDecl, EventDecl, ListenerDecl};
use ever_pinler_http::{ModuleRouter, PublicPages};
use ever_pinler_jobs::{IntervalTask, JobDecl};
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::tool::{ToolHandler, ToolNote};
use schemars::Schema;

use crate::alerts::AlertDecl;
use crate::cards::CardDecl;
use crate::context::ModuleContext;
use crate::data::DataPlan;
use crate::declared::AnyDeclaration;
use crate::holds::HoldsDecl;
use crate::running::RunningDecl;
use crate::turns::TurnDecl;
use crate::uses::UseDecl;

/// A module: one part of what Pinler does, with its tables, routes and jobs. The host learns everything about it from
/// this trait, and nothing is registered anywhere else.
///
/// Every function here only declares. It is also called where there is no database: to write the API document, to list
/// the modules, to check a build. What needs a connection gets a [`ModuleContext`] when it runs.
#[async_trait]
pub trait Module: Send + Sync + 'static {
    /// Its id. Table names, event types and saved settings start with it, so it never changes.
    fn id(&self) -> ModuleId;

    /// What it is, what it provides and what it needs.
    fn manifest(&self) -> Manifest;

    /// Its tables.
    fn migrations(&self) -> Option<MigrationSet> {
        None
    }

    /// Its operations.
    fn router(&self) -> ModuleRouter<ModuleContext> {
        ModuleRouter::new()
    }

    /// Pages the server writes itself.
    fn pages(&self) -> PublicPages<ModuleContext> {
        PublicPages::default()
    }

    /// The permissions it defines.
    fn permissions(&self) -> Vec<PermissionDecl> {
        Vec::new()
    }

    /// The scopes it defines for integration keys.
    fn scopes(&self) -> Vec<ScopeDecl> {
        Vec::new()
    }

    /// Its kinds of background jobs.
    fn jobs(&self) -> Vec<JobDecl<ModuleContext>> {
        Vec::new()
    }

    /// Its tasks that run on a clock.
    fn tasks(&self) -> Vec<IntervalTask<ModuleContext>> {
        Vec::new()
    }

    /// The events it sends.
    fn events(&self) -> Vec<EventDecl> {
        Vec::new()
    }

    /// The events it takes.
    fn consumers(&self) -> Vec<ConsumerDecl<ModuleContext>> {
        Vec::new()
    }

    /// What listens to every event for an audience, of every module. A module that listens to the events that may leave
    /// also reads them again, see [`ModuleEvents`](ever_pinler_events::ModuleEvents).
    fn listeners(&self) -> Vec<ListenerDecl<ModuleContext>> {
        Vec::new()
    }

    /// The audit entries it writes.
    fn audit_entries(&self) -> Vec<AuditDecl> {
        Vec::new()
    }

    /// The alerts it can raise.
    fn alerts(&self) -> Vec<AlertDecl> {
        Vec::new()
    }

    /// The kinds of row it may open in "Your turn".
    fn turns(&self) -> Vec<TurnDecl> {
        Vec::new()
    }

    /// What of it works by itself.
    fn running(&self) -> Vec<RunningDecl> {
        Vec::new()
    }

    /// The kinds of its records that others may show as one line.
    fn cards(&self) -> Vec<CardDecl> {
        Vec::new()
    }

    /// What it makes out of the records of others.
    fn uses(&self) -> Vec<UseDecl> {
        Vec::new()
    }

    /// Which of its records use records of others.
    fn holds(&self) -> Vec<HoldsDecl> {
        Vec::new()
    }

    /// The few tools that need code beside their note.
    fn tool_handlers(&self) -> Vec<ToolHandlerDecl> {
        Vec::new()
    }

    /// Registers the services other modules ask for, and what it declares for a feature that works with every module.
    fn services(&self, registrar: &mut ServiceRegistrar) {
        let _ = registrar;
    }

    /// How the data of a workspace is exported, erased and moved. A module with such tables has one.
    fn data_plan(&self) -> Option<Arc<dyn DataPlan>> {
        None
    }

    /// What in the values of its variables stops the start, one sentence each for the operator, such as a list that
    /// names something this build lacks. The host asks once, before anything runs, and refuses the start with these
    /// beside every other reason. When a variable is missing or cannot be read, it asks with no values at all.
    fn settings_problems(&self, env: &DeclaredEnv) -> Vec<String> {
        let _ = env;
        Vec::new()
    }

    /// What else stops the start, one sentence each for the operator: a choice that only another part can judge, such as
    /// the settings of a channel the operator listed. The server asks once, when every part is there and before it takes
    /// a request or a job. Nothing may leave the server for it.
    async fn start_problems(&self, cx: &ModuleContext) -> Vec<String> {
        let _ = cx;
        Vec::new()
    }
}

/// A tool that belongs to no single operation.
#[derive(Debug, Clone)]
pub struct LoneTool {
    /// Its note.
    pub note: ToolNote,
    /// The schema of its input.
    pub input: Schema,
    /// Who may use it.
    pub access: AccessRule,
}

/// The code of a tool.
#[derive(Clone)]
pub struct ToolHandlerDecl {
    /// The tool.
    pub tool: ToolName,
    /// Set when no operation has the note of this tool.
    pub alone: Option<LoneTool>,
    /// The code.
    pub handler: Arc<dyn ToolHandler>,
}

impl ToolHandlerDecl {
    /// For the tool of an operation, whose note says when the handler runs.
    #[must_use]
    pub fn new(tool: ToolName, handler: impl ToolHandler + 'static) -> Self {
        Self {
            tool,
            alone: None,
            handler: Arc::new(handler),
        }
    }

    /// For a tool that belongs to no single operation.
    #[must_use]
    pub fn alone(tool: LoneTool, handler: impl ToolHandler + 'static) -> Self {
        Self {
            tool: tool.note.name.clone(),
            alone: Some(tool),
            handler: Arc::new(handler),
        }
    }
}

impl std::fmt::Debug for ToolHandlerDecl {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "ToolHandlerDecl({})", self.tool)
    }
}

/// Builds a service from the context of its module. The host calls it once.
pub type ServiceFactory = Arc<dyn Fn(&ModuleContext) -> AnyContract + Send + Sync>;

/// A service a module offers.
#[derive(Clone)]
pub struct ServiceRegistration {
    /// The contract it fills.
    pub contract: ContractRef,
    /// Builds it.
    pub factory: ServiceFactory,
}

impl std::fmt::Debug for ServiceRegistration {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "ServiceRegistration({})", self.contract)
    }
}

/// Takes the services of a module and what it declares for the features of others.
#[derive(Debug, Default)]
pub struct ServiceRegistrar {
    registrations: Vec<ServiceRegistration>,
    declarations: Vec<AnyDeclaration>,
}

impl ServiceRegistrar {
    /// Registers how `C` is built.
    pub fn provide<C: Contract + ?Sized>(
        &mut self,
        factory: impl Fn(&ModuleContext) -> Arc<C> + Send + Sync + 'static,
    ) {
        self.registrations.push(ServiceRegistration {
            contract: C::CONTRACT,
            factory: Arc::new(move |cx| AnyContract::new::<C>(factory(cx))),
        });
    }

    /// The services that were registered.
    #[must_use]
    pub fn into_registrations(self) -> Vec<ServiceRegistration> {
        self.registrations
    }

    pub(crate) fn keep(&mut self, declaration: AnyDeclaration) {
        self.declarations.push(declaration);
    }

    pub(crate) fn into_declarations(self) -> Vec<AnyDeclaration> {
        self.declarations
    }
}
