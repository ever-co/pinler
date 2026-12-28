// SPDX-License-Identifier: Apache-2.0
//! `submissions.profiles@1`: the product profiles, for other modules.

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_core::problem::Problem;
use ever_pinler_db::{TenantTxn, unanswered};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::{ProjectId, Projects};
use ever_pinler_submissions_api::{
    ListingTerms, ProductProfile, Submissions, no_profile, no_profile_for_terms,
};

use crate::profiles::find;

pub(crate) struct SubmissionsService(pub(crate) ModuleContext);

impl SubmissionsService {
    /// The profile of a project of the workspace of the call, after the projects module found the project.
    async fn profile(
        &self,
        call: &Call,
        project: ProjectId,
    ) -> Answer<Result<Option<ProductProfile>, Problem>> {
        let scope = call.scope()?;
        let projects = self.0.service::<dyn Projects>(&scope).await;
        let projects = projects.map_err(|why| CallError::retry("projects", why.to_string()))?;
        if let Err(refused) = projects.find(call, project).await? {
            return Ok(Err(refused));
        }
        let txn: TenantTxn = self.0.txn(&scope).await.map_err(unanswered)?;
        let found = find(&txn, project).await.map_err(unanswered)?;
        txn.rollback().await.map_err(unanswered)?;
        Ok(Ok(found))
    }
}

#[async_trait]
impl Submissions for SubmissionsService {
    async fn find(
        &self,
        call: &Call,
        project: ProjectId,
    ) -> Answer<Result<Option<ProductProfile>, Problem>> {
        self.profile(call, project).await
    }

    async fn read(
        &self,
        call: &Call,
        project: ProjectId,
    ) -> Answer<Result<ProductProfile, Problem>> {
        let found = self.profile(call, project).await?;
        Ok(found.and_then(|profile| profile.ok_or_else(no_profile)))
    }

    async fn listing_terms(
        &self,
        call: &Call,
        project: ProjectId,
    ) -> Answer<Result<ListingTerms, Problem>> {
        let found = self.profile(call, project).await?;
        let profile = found.and_then(|profile| profile.ok_or_else(no_profile_for_terms));
        Ok(profile.map(|profile| ListingTerms::of(&profile)))
    }
}
