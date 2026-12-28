// SPDX-License-Identifier: Apache-2.0
//! The choice of models in memory.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::problem::Problem;
use ever_pinler_projects_api::ProjectId;

use crate::models::{Choice, Choices, ConnectedModel, ModelAnswer, ModelAsk, Models, Work};

#[derive(Debug, Default)]
struct Kept {
    connected: Vec<ConnectedModel>,
    chosen: Choices,
    projects: BTreeMap<ProjectId, BTreeMap<Work, Choice>>,
}

/// The service without a database. A copy shares what was chosen.
#[derive(Debug, Clone, Default)]
pub struct FakeModels(Arc<Mutex<BTreeMap<WorkspaceId, Kept>>>);

impl FakeModels {
    /// No model yet, and nothing chosen.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Connects a model plugin, after those that are connected already.
    pub fn connect(&self, workspace: WorkspaceId, model: ConnectedModel) {
        let mut kept = self.kept();
        kept.entry(workspace).or_default().connected.push(model);
    }

    /// Saves what the owners chose. The lines of `project` in it belong to this project.
    pub fn save(&self, workspace: WorkspaceId, project: Option<ProjectId>, choices: Choices) {
        let mut kept = self.kept();
        let kept = kept.entry(workspace).or_default();
        match project {
            Some(project) => _ = kept.projects.insert(project, choices.project),
            None => kept.chosen = choices,
        }
    }

    fn kept(&self) -> MutexGuard<'_, BTreeMap<WorkspaceId, Kept>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[async_trait]
impl Models for FakeModels {
    async fn choose(&self, call: &Call, ask: ModelAsk) -> Answer<Result<ModelAnswer, Problem>> {
        let workspace = call.scope()?.workspace();
        let mut kept = self.kept();
        let kept = kept.entry(workspace).or_default();
        let project = ask.project.and_then(|project| kept.projects.get(&project));
        let choices = Choices {
            project: project.cloned().unwrap_or_default(),
            ..kept.chosen.clone()
        };
        Ok(choices.choose(&ask, &kept.connected))
    }
}
