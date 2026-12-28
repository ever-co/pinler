// SPDX-License-Identifier: Apache-2.0
//! What fills each contract here, for whoever runs the installation.

use std::collections::BTreeMap;

use ever_pinler_core::contract::SeamKind;
use ever_pinler_core::name::PartId;
use ever_pinler_module_api::{Filling, FillingState, Report, SeamReport};
use serde::Serialize;
use utoipa::ToSchema;

/// What runs here, and what fills each contract.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = Installation)]
pub(crate) struct InstallationView {
    /// The running modules, each after the ones it needs.
    modules: Vec<String>,
    /// The modules of this build that were left out with `PINLER_MODULES`.
    left_out: Vec<String>,
    /// Every contract somebody offers.
    seams: Vec<SeamView>,
    /// What plugins asked for and were not granted.
    refused: BTreeMap<String, Vec<String>>,
}

/// Who fills a contract.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[schema(as = Seam)]
pub(crate) struct SeamView {
    /// Its name with its major version.
    contract: String,
    /// How many work side by side.
    #[schema(inline)]
    kind: SeamKindView,
    /// The variable that chooses. Null: nothing is chosen for the whole installation.
    #[schema(required)]
    variable: Option<String>,
    parts: Vec<FillingView>,
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum SeamKindView {
    Provider,
    Contribution,
    Connection,
    Service,
}

/// A part that offers a contract.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[schema(as = SeamPart)]
pub(crate) struct FillingView {
    part: String,
    #[schema(inline)]
    state: FillingStateView,
    /// Why it does nothing. Null: it does something.
    #[schema(required)]
    why: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum FillingStateView {
    /// It works.
    Works,
    /// It works with the account of the operator, or with the one a workspace saved.
    OperatorsAccount,
    /// It works with the account a workspace saved.
    WorkspaceAccount,
    /// It works with what each workspace set.
    WorkspaceSettings,
    /// It does nothing.
    Idle,
}

impl From<&Report> for InstallationView {
    fn from(report: &Report) -> Self {
        let refused = report.refused.iter();
        Self {
            modules: names(&report.modules),
            left_out: names(&report.left_out),
            seams: report.seams.iter().map(SeamView::from).collect(),
            refused: refused
                .map(|(part, wishes)| (part.to_string(), wishes.clone()))
                .collect(),
        }
    }
}

fn names(parts: &[PartId]) -> Vec<String> {
    parts.iter().map(ToString::to_string).collect()
}

impl From<&SeamReport> for SeamView {
    fn from(seam: &SeamReport) -> Self {
        Self {
            contract: seam.contract.to_string(),
            kind: match seam.kind {
                SeamKind::Provider => SeamKindView::Provider,
                SeamKind::Contribution => SeamKindView::Contribution,
                SeamKind::Connection => SeamKindView::Connection,
                SeamKind::Service => SeamKindView::Service,
            },
            variable: seam.variable.clone(),
            parts: seam.parts.iter().map(FillingView::from).collect(),
        }
    }
}

impl From<&Filling> for FillingView {
    fn from(filling: &Filling) -> Self {
        let state = match filling.state {
            FillingState::Works => FillingStateView::Works,
            FillingState::ForAccounts {
                operators_account: true,
            } => FillingStateView::OperatorsAccount,
            FillingState::ForAccounts {
                operators_account: false,
            } => FillingStateView::WorkspaceAccount,
            FillingState::ForSettings => FillingStateView::WorkspaceSettings,
            FillingState::Idle(_) => FillingStateView::Idle,
        };
        let why = match &filling.state {
            FillingState::Idle(why) => Some(why.clone()),
            _ => None,
        };
        Self {
            part: filling.part.to_string(),
            state,
            why,
        }
    }
}
