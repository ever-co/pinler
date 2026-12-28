// SPDX-License-Identifier: Apache-2.0
//! What a module and a plugin have in common for the people of a workspace.

use ever_pinler_module_api::{Lock, PartView};
use ever_pinler_plugin_api::manifest::Phase;
use serde::Serialize;
use utoipa::ToSchema;

/// How settled a part is.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = Phase)]
pub(crate) enum PhaseView {
    /// It may still change.
    Preview,
    /// It is ready to build on.
    Stable,
    /// It works, and something else takes its place.
    Retiring,
}

impl From<Phase> for PhaseView {
    fn from(phase: Phase) -> Self {
        match phase {
            Phase::Preview => Self::Preview,
            Phase::Stable => Self::Stable,
            Phase::Retiring => Self::Retiring,
        }
    }
}

/// Why a part stays on, for a program.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = LockReason)]
pub(crate) enum LockReason {
    /// It says so itself.
    AlwaysOn,
    /// Running modules do not work without it.
    NeededBy,
    /// The operator chose it for everybody here.
    ChosenByOperator,
}

/// Why a part stays on.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[schema(as = Lock)]
pub(crate) struct LockView {
    reason: LockReason,
    /// The sentence a person reads.
    sentence: String,
}

impl LockView {
    pub(crate) fn of(part: &PartView) -> Option<Self> {
        let lock = part.lock.as_ref()?;
        let reason = match lock {
            Lock::AlwaysOn => LockReason::AlwaysOn,
            Lock::NeededBy(_) => LockReason::NeededBy,
            Lock::ChosenByOperator => LockReason::ChosenByOperator,
        };
        Some(Self {
            reason,
            sentence: lock.sentence(&part.manifest.title),
        })
    }
}

/// A module as a workspace sees it.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[schema(as = Module)]
pub(crate) struct ModuleView {
    id: String,
    /// Its name for people.
    title: String,
    /// What it does, in a sentence.
    summary: String,
    version: String,
    phase: PhaseView,
    /// Whether it is on for this workspace.
    on: bool,
    /// Why it cannot be switched off. Null: it can.
    #[schema(required)]
    lock: Option<LockView>,
}

impl From<&PartView> for ModuleView {
    fn from(part: &PartView) -> Self {
        let manifest = &part.manifest;
        Self {
            id: manifest.id.to_string(),
            title: manifest.title.clone(),
            summary: manifest.summary.clone(),
            version: manifest.version.to_string(),
            phase: manifest.phase.into(),
            on: part.on,
            lock: LockView::of(part),
        }
    }
}
