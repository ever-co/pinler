// SPDX-License-Identifier: Apache-2.0
//! What workspaces saved about modules and plugins: whether a part is on, its settings, its account.

use std::collections::BTreeMap;

use ever_pinler_core::async_trait;
use ever_pinler_core::name::PartId;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::DbErr;
use ever_pinler_vault::Sealed;
use serde_json::{Map, Value};
use time::OffsetDateTime;
use uuid::Uuid;

/// The account a workspace saved for a plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedAccount {
    /// Its sealed fields.
    pub sealed: Sealed,
    /// When it was saved.
    pub saved_at: OffsetDateTime,
}

/// What a workspace saved about one part.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SavedPart {
    /// Whether it is on. None: nobody chose, so the default holds.
    pub on: Option<bool>,
    /// The settings somebody chose.
    pub settings: Map<String, Value>,
    /// The account.
    pub account: Option<SavedAccount>,
    /// The accounts saved beside the first one, in the order they were saved.
    pub more: Vec<MoreAccount>,
}

/// An account a workspace saved for a plugin beside its first one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoreAccount {
    /// Its id, which a connection keeps.
    pub id: Uuid,
    /// What a person recognises it by.
    pub label: String,
    /// Its sealed fields.
    pub account: SavedAccount,
}

/// What a workspace saved about its parts. A part that is not here was never touched.
pub type SavedParts = BTreeMap<PartId, SavedPart>;

/// What somebody chose for one project. Empty is the usual case: the project shows every area it had before there was a
/// choice, and its parts follow the workspace.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SavedProject {
    /// What people want to do in it. None: nobody was ever asked.
    pub start: Option<SavedStart>,
    /// The areas somebody added, hid or used, by their ids.
    pub areas: BTreeMap<String, SavedArea>,
    /// The parts somebody switched in it.
    pub parts: BTreeMap<PartId, bool>,
}

/// What people want to do in a project.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SavedStart {
    /// The ids of the answers.
    pub answers: Vec<String>,
    /// When somebody answered. None: the project was made with this menu, and nobody answered yet.
    pub chosen_at: Option<OffsetDateTime>,
}

/// An area of a project that somebody added, hid or used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SavedArea {
    /// Whether it stands in the menu. False: somebody hid it.
    pub in_menu: bool,
    /// When somebody first changed something in it.
    pub first_used_at: Option<OffsetDateTime>,
}

/// Reads what workspaces saved.
#[async_trait]
pub trait PartRecords: Send + Sync {
    /// Everything a workspace saved.
    async fn saved(&self, scope: &TenantScope) -> Result<SavedParts, DbErr>;

    /// The workspace with everything it saved.
    async fn workspace(
        &self,
        scope: &TenantScope,
    ) -> Result<Option<(Workspace, SavedParts)>, DbErr>;
}
