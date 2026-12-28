// SPDX-License-Identifier: Apache-2.0
//! What runs here, what fills each contract, and what does nothing and why. A server writes it to its log when it starts,
//! and a module can ask for it.

use std::collections::BTreeMap;
use std::fmt;

use ever_pinler_core::access::{PermissionDecl, ScopeDecl};
use ever_pinler_core::contract::{ContractRef, SeamKind};
use ever_pinler_core::name::PartId;
use serde::Serialize;

use crate::tools::AgentTool;

/// What the build and the choices of the operator made of this installation. It is the same for every workspace, and it
/// changes with a restart only.
#[derive(Debug, Clone, Default)]
pub struct Installed {
    /// What fills each contract.
    pub report: Report,
    /// The agent tools of every running module.
    pub tools: Vec<AgentTool>,
    /// What the scopes of integration keys mean here.
    pub scopes: Vec<ScopeDecl>,
    /// What the permissions of roles mean here.
    pub permissions: Vec<PermissionDecl>,
}

/// What runs here.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct Report {
    /// The running modules, each after the ones it requires.
    pub modules: Vec<PartId>,
    /// The modules of the build the operator left out.
    pub left_out: Vec<PartId>,
    /// Every contract somebody offers, by its name.
    pub seams: Vec<SeamReport>,
    /// What plugins asked for and were not granted, by the names of the capabilities.
    pub refused: BTreeMap<PartId, Vec<String>>,
}

/// Who fills a contract.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SeamReport {
    /// The contract.
    pub contract: ContractRef,
    /// How many work side by side.
    pub kind: SeamKind,
    /// The variable that chooses, where one is chosen for the installation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variable: Option<String>,
    /// The parts that offer it.
    pub parts: Vec<Filling>,
}

/// One part that offers a contract.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Filling {
    /// The part.
    pub part: PartId,
    /// What it does.
    pub state: FillingState,
}

/// What a part does for a contract.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FillingState {
    /// It works.
    Works,
    /// It works with the account of a workspace.
    ForAccounts {
        /// Whether the operator gave an account for workspaces without one.
        operators_account: bool,
    },
    /// It works with what each workspace set.
    ForSettings,
    /// It does nothing, for this reason.
    Idle(String),
}

impl fmt::Display for Report {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "modules: {}", list(&self.modules))?;
        if !self.left_out.is_empty() {
            write!(formatter, "\nleft out: {}", list(&self.left_out))?;
        }
        for seam in &self.seams {
            write!(formatter, "\n{seam}")?;
        }
        for (part, wishes) in &self.refused {
            let wishes = wishes.join(", ");
            write!(formatter, "\n{part} was not granted {wishes}")?;
        }
        Ok(())
    }
}

impl fmt::Display for SeamReport {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let parts = self.parts.iter().map(ToString::to_string);
        let parts: Vec<String> = parts.collect();
        write!(formatter, "{}: {}", self.contract, parts.join("; "))
    }
}

impl fmt::Display for Filling {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let part = &self.part;
        match &self.state {
            FillingState::Works => write!(formatter, "{part}"),
            FillingState::ForAccounts {
                operators_account: true,
            } => write!(formatter, "{part} (with the operator's account)"),
            FillingState::ForAccounts {
                operators_account: false,
            } => write!(formatter, "{part} (with the account of a workspace)"),
            FillingState::ForSettings => {
                write!(formatter, "{part} (with the settings of each workspace)")
            }
            FillingState::Idle(why) => write!(formatter, "{part} does nothing: {why}"),
        }
    }
}

fn list(parts: &[PartId]) -> String {
    if parts.is_empty() {
        return "none".to_owned();
    }
    let names: Vec<&str> = parts.iter().map(PartId::as_str).collect();
    names.join(", ")
}
