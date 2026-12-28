// SPDX-License-Identifier: Apache-2.0
//! The host of modules and plugins.
//!
//! 1. A [`Registry`] holds every part of the build. One place fills it.
//! 2. An [`Installation`] is what of it runs here: the modules the operator listed, the plugin chosen for each contract
//!    of which there is one, and the order in which modules start. It needs no database.
//! 3. A [`Host`] builds the parts, hands each one what it may have, and answers for every workspace what is on.

mod account;
mod build;
mod contracts;
mod directory;
mod erases;
mod folder;
mod given_secrets;
mod host;
mod installation;
mod mail_ways;
mod order;
mod outbound;
mod parts;
mod records;
mod registry;
mod report;
mod tables;
mod wires;
mod workspaces;

pub use erases::ErasesPlan;
pub use ever_pinler_module_api::{Filling, FillingState, Report, SeamReport};
pub use host::{Host, HostParts};
pub use installation::{Installation, InstalledModule, InstalledPlugin, MODULES_VARIABLE, Refusal};
pub use records::{
    PartRecords, SavedAccount, SavedArea, SavedPart, SavedParts, SavedProject, SavedStart,
};
pub use registry::{Grant, RegisteredPlugin, Registry};
pub use tables::erase_modules::{ModuleState, note_module};
pub use tables::erases::{ERASES_TASK, OpenErase, finish_erase, open_erases};
pub use tables::orders::{
    ORDERS_TASK, OpenOrder, OpenWork, demos_filled, finish_order, give_up_order, open_orders,
    postpone_order,
};
pub use tables::{PartTable, PartsPlan, migration_set};
pub use workspaces::WorkspaceList;
