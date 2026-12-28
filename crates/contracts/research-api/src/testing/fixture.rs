// SPDX-License-Identifier: Apache-2.0
//! The file the fake reads: projects, runs, watches, schedules, and what the module answers of them.

use std::collections::BTreeMap;

use ever_pinler_core::id::WorkspaceId;
use serde::Deserialize;
use serde_json::{Map, Value};
use time::OffsetDateTime;

use crate::{
    ActionItem, Brief, Figures, HistoricalCost, ProjectId, Run, ScheduleId, Watch, WatchId,
};

/// A project and its workspace.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Project {
    pub(super) id: ProjectId,
    pub(super) workspace: WorkspaceId,
}

/// An operation a supplier has.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Operation {
    pub(super) provider: String,
    pub(super) capability: String,
}

/// A saved check with what it asks.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct StoredWatch {
    pub(super) id: WatchId,
    pub(super) project: ProjectId,
    pub(super) name: String,
    pub(super) kind: String,
    pub(super) provider: String,
    pub(super) capability: String,
    pub(super) input: Map<String, Value>,
    #[serde(with = "time::serde::rfc3339")]
    pub(super) created_at: OffsetDateTime,
}

impl StoredWatch {
    pub(super) fn view(&self) -> Watch {
        Watch {
            id: self.id,
            name: self.name.clone(),
            kind: self.kind.clone(),
            provider: self.provider.clone(),
            capability: self.capability.clone(),
            created_at: self.created_at,
        }
    }
}

/// A schedule with what it asks.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct StoredSchedule {
    pub(super) id: ScheduleId,
    pub(super) project: ProjectId,
    pub(super) provider: String,
    pub(super) capability: String,
    pub(super) input: Map<String, Value>,
    pub(super) interval_minutes: u32,
    #[serde(with = "time::serde::rfc3339")]
    pub(super) next_run_at: OffsetDateTime,
    pub(super) enabled: bool,
    #[serde(with = "time::serde::rfc3339")]
    pub(super) created_at: OffsetDateTime,
}

/// A record of a list with the project it belongs to.
#[derive(Debug, Clone, Deserialize)]
pub(super) struct Owned<T> {
    pub(super) project: ProjectId,
    #[serde(flatten)]
    pub(super) item: T,
}

/// What an estimate of a supplier holds, apart from its id and time.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct EstimateTemplate {
    pub(super) series: String,
    pub(super) metered_runs: u8,
    #[serde(default)]
    pub(super) planned_calls: Option<u64>,
    #[serde(default)]
    pub(super) cost: Option<HistoricalCost>,
}

/// The whole file.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Fixture {
    #[serde(default, rename = "about")]
    _about: String,
    #[serde(with = "time::serde::rfc3339")]
    pub(super) now: OffsetDateTime,
    pub(super) projects: Vec<Project>,
    #[serde(default)]
    pub(super) operations: Vec<Operation>,
    #[serde(default)]
    pub(super) runs: Vec<Run>,
    #[serde(default)]
    pub(super) watches: Vec<StoredWatch>,
    #[serde(default)]
    pub(super) schedules: Vec<StoredSchedule>,
    #[serde(default)]
    pub(super) actions: Vec<Owned<ActionItem>>,
    #[serde(default)]
    pub(super) briefs: Vec<Owned<Brief>>,
    #[serde(default)]
    pub(super) figures: BTreeMap<ProjectId, Figures>,
    #[serde(default)]
    pub(super) estimates: BTreeMap<String, EstimateTemplate>,
}
