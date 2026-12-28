// SPDX-License-Identifier: Apache-2.0
//! Everything a module is written against: the [`Module`] trait, the [`ModuleContext`] its code works with, and the
//! [`DataPlan`] for the data of a workspace.

mod agents;
mod alerts;
mod cards;
mod check;
mod context;
mod data;
mod declared;
mod directory;
mod holds;
mod module;
mod others;
mod outbound;
mod parts;
mod personal;
mod report;
mod resume;
mod running;
#[cfg(feature = "testing")]
pub mod testing;
mod tools;
mod turns;
mod uses;
mod workspaces;

pub use agents::{AgentTools, AgentToolsSlot, OfferedTool, ToolAnswer};
pub use alerts::{AlertDecl, AlertKinds, DeclaredKind, Occasion};
pub use cards::{AllCards, Card, CardAnswer, CardDecl, Cards, FoundCards, MAX_CARDS};
pub use check::module_problems;
pub use context::{BrokenPart, ContextParts, Contribution, Contributions, ModuleContext};
pub use data::{DataPlan, ExportSink, PlanError};
pub use declared::{Answers, Declared, Said, Told, said_by};
pub use directory::{Directory, Found, NamedAccount, PartState, Question, Unavailable};
pub use holds::{AllHolds, FoundHolders, HeldBy, Holder, Holds, HoldsDecl, InUse, MAX_HOLDERS};
pub use module::{
    LoneTool, Module, ServiceFactory, ServiceRegistrar, ServiceRegistration, ToolHandlerDecl,
};
pub use others::{Lines, Neighbour};
pub use outbound::WorkspaceOutbound;
pub use parts::{AccountView, Lock, MoreAccountView, PartRefusal, PartView, Parts};
pub use personal::{
    AboutPeople, EraseProgress, EraseState, Erasing, ModuleErase, OnePerson, PersonData,
    PersonErase, PersonErases, PersonPlan, Personal, about_people, not_in_build,
};
pub use report::{Filling, FillingState, Installed, Report, SeamReport};
pub use resume::{Resume, resumed};
pub use running::{
    Certainty, Dated, MAX_DATES, MAX_RUNNING, MonthCost, RunState, Running, RunningDecl,
    RunningWork, RunsAlone, Step, Switch, WorkAnswer,
};
pub use tools::{AgentTool, HEADERS_OF_THE_SERVER, ToolOperation, tools_of};
pub use turns::{DeclaredTurn, FollowsRow, OpenPage, OpenRecords, TurnDecl, TurnKinds, Waiting};
pub use uses::UseDecl;
pub use workspaces::{WorkspaceOrder, Workspaces};
