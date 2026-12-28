// SPDX-License-Identifier: Apache-2.0
//! `mentions.sender` in memory: a test says who writes for which project.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_projects_api::ProjectId;

use crate::Mentions;

/// The service without a database. A copy shares the same names.
#[derive(Debug, Clone, Default)]
pub struct FakeMentions {
    senders: Arc<Mutex<BTreeMap<ProjectId, (WorkspaceId, String)>>>,
}

impl FakeMentions {
    /// The pitches of this project are sent under this name.
    pub fn add_sender(&self, workspace: WorkspaceId, project: ProjectId, name: &str) {
        let mut senders = self.senders.lock().unwrap_or_else(PoisonError::into_inner);
        senders.insert(project, (workspace, name.to_owned()));
    }
}

#[async_trait]
impl Mentions for FakeMentions {
    async fn sender_name(&self, call: &Call, project: ProjectId) -> Answer<Option<String>> {
        let workspace = call.workspace.as_ref().map(|one| one.id);
        let senders = self.senders.lock().unwrap_or_else(PoisonError::into_inner);
        let found = senders.get(&project);
        let own = found.filter(|(owner, _)| Some(*owner) == workspace);
        Ok(own.map(|(_, name)| name.clone()))
    }
}
