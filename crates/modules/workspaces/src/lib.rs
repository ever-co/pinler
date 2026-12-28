// SPDX-License-Identifier: Apache-2.0
//! Who works in which workspace: members with their roles, invitations, and the keys people make for other programs.
//!
//! Other modules ask about members and keys through the contract `workspaces-api` and never read these tables.

mod data;
mod invitations;
mod key_views;
mod keys;
mod migrations;
mod old_rows;
mod operations;
mod people;
mod refusals;
mod service;
mod store;
mod surface;
mod tables;
mod views;

use std::sync::Arc;

use ever_pinler_core::access::ScopeDecl;
use ever_pinler_core::name::{AuditType, ModuleId};
use ever_pinler_db::MigrationSet;
use ever_pinler_events::AuditDecl;
use ever_pinler_http::ModuleRouter;
use ever_pinler_identity_api::{Accounts, People, SignIn};
use ever_pinler_module_api::{DataPlan, Module, ModuleContext, ServiceRegistrar};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_workspaces_api::{IntegrationKeys, KeyScope, Memberships};

pub use crate::old_rows::{OldInvitation, OldKey, copy_old_invitation, copy_old_key};
use crate::service::WorkspacesService;

const ID: ModuleId = ModuleId::from_static("workspaces");
const KEY_APPROVAL: AuditType = AuditType::from_static("workspaces.key.approval");
const INVITED: AuditType = AuditType::from_static("workspaces.member.invited");
const JOINED: AuditType = AuditType::from_static("workspaces.member.joined");
const ROLE_CHANGED: AuditType = AuditType::from_static("workspaces.member.role");
const REMOVED: AuditType = AuditType::from_static("workspaces.member.removed");
const LEFT: AuditType = AuditType::from_static("workspaces.member.left");

/// The module.
#[derive(Debug, Clone, Copy, Default)]
pub struct WorkspacesModule;

impl Module for WorkspacesModule {
    fn id(&self) -> ModuleId {
        ID
    }

    fn manifest(&self) -> Manifest {
        let summary =
            "The people of a workspace, their roles and invitations, and keys for other programs.";
        Manifest::module(ID, "Workspaces", summary, Version::new(0, 1, 0))
            .always_on()
            .provides::<dyn Memberships>()
            .provides::<dyn IntegrationKeys>()
            .requires::<dyn People>()
            .requires::<dyn Accounts>()
            .requires::<dyn SignIn>()
    }

    fn migrations(&self) -> Option<MigrationSet> {
        let set = MigrationSet::of_module(&ID, migrations::all, tables::declared());
        Some(set)
    }

    fn scopes(&self) -> Vec<ScopeDecl> {
        KeyScope::declared()
    }

    fn audit_entries(&self) -> Vec<AuditDecl> {
        vec![
            AuditDecl::new(KEY_APPROVAL, "Let a key approve, or took that back"),
            AuditDecl::new(INVITED, "Made a link that lets somebody into the workspace"),
            AuditDecl::new(JOINED, "Joined the workspace by a link"),
            AuditDecl::new(ROLE_CHANGED, "Changed the role of a member"),
            AuditDecl::new(REMOVED, "Removed a member"),
            AuditDecl::new(LEFT, "Left the workspace"),
        ]
    }

    fn data_plan(&self) -> Option<Arc<dyn DataPlan>> {
        Some(Arc::new(data::KeysPlan))
    }

    fn router(&self) -> ModuleRouter<ModuleContext> {
        operations::router()
    }

    fn services(&self, registrar: &mut ServiceRegistrar) {
        registrar.provide::<dyn Memberships>(|cx| Arc::new(WorkspacesService(cx.clone())));
        registrar.provide::<dyn IntegrationKeys>(|cx| Arc::new(WorkspacesService(cx.clone())));
    }
}
