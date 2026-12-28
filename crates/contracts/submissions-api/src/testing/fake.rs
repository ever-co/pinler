// SPDX-License-Identifier: Apache-2.0
//! `submissions.profiles` in memory: a test says which projects exist and which profiles they hold, by hand or from a
//! file of JSON.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::problem::Problem;
use ever_pinler_projects_api::ProjectId;
use serde::Deserialize;

use crate::{
    ListingTerms, ProductProfile, Submissions, no_profile, no_profile_for_terms, project_not_found,
};

/// One project with its profile, as a file of the fake holds it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Held {
    workspace_id: WorkspaceId,
    project_id: ProjectId,
    profile: Option<ProductProfile>,
}

/// Each project with its workspace and its profile, if it has one.
type Projects = BTreeMap<ProjectId, (WorkspaceId, Option<ProductProfile>)>;

/// The service without a database. A copy shares the same projects.
#[derive(Debug, Clone, Default)]
pub struct FakeSubmissions {
    projects: Arc<Mutex<Projects>>,
}

impl FakeSubmissions {
    /// A project of this workspace without a profile.
    pub fn add_project(&self, workspace: WorkspaceId, project: ProjectId) {
        self.held().insert(project, (workspace, None));
    }

    /// A project of this workspace with this profile, which names the project.
    pub fn add_profile(&self, workspace: WorkspaceId, profile: ProductProfile) {
        self.held()
            .insert(profile.project_id, (workspace, Some(profile)));
    }

    /// The projects of a file: a list of `{ workspaceId, projectId, profile }`, `profile` `null` for none.
    ///
    /// # Errors
    ///
    /// When the text is no such list.
    pub fn load(&self, text: &str) -> Result<(), serde_json::Error> {
        let all: Vec<Held> = serde_json::from_str(text)?;
        for one in all {
            self.held()
                .insert(one.project_id, (one.workspace_id, one.profile));
        }
        Ok(())
    }

    fn held(&self) -> MutexGuard<'_, Projects> {
        self.projects.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn of(&self, call: &Call, project: ProjectId) -> Result<Option<ProductProfile>, Problem> {
        let workspace = call.workspace.as_ref().map(|one| one.id);
        let workspace = workspace.ok_or_else(project_not_found)?;
        let held = self.held();
        let found = held.get(&project).filter(|(owner, _)| *owner == workspace);
        let (_, profile) = found.ok_or_else(project_not_found)?;
        Ok(profile.clone())
    }
}

#[async_trait]
impl Submissions for FakeSubmissions {
    async fn find(
        &self,
        call: &Call,
        project: ProjectId,
    ) -> Answer<Result<Option<ProductProfile>, Problem>> {
        Ok(self.of(call, project))
    }

    async fn read(
        &self,
        call: &Call,
        project: ProjectId,
    ) -> Answer<Result<ProductProfile, Problem>> {
        let found = self.of(call, project);
        Ok(found.and_then(|profile| profile.ok_or_else(no_profile)))
    }

    async fn listing_terms(
        &self,
        call: &Call,
        project: ProjectId,
    ) -> Answer<Result<ListingTerms, Problem>> {
        let found = self.of(call, project);
        let profile = found.and_then(|profile| profile.ok_or_else(no_profile_for_terms));
        Ok(profile.map(|profile| ListingTerms::of(&profile)))
    }
}
