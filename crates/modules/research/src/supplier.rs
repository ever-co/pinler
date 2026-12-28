// SPDX-License-Identifier: Apache-2.0
//! The supplier a run names: the research plugin of the workspace kept under that id, whether it may run now, and what
//! one run of it plans. The refusals keep the sentences of the old app, in its order.

use std::sync::Arc;

use ever_pinler_core::contract::{Call, Contract as _};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::ApiError;
use ever_pinler_module_api::{ModuleContext, PartView, Unavailable};
use ever_pinler_plugin_api::manifest::Offer;
use ever_pinler_projects_api::Project;
use ever_pinler_research_api::UNSUPPORTED_OPERATION;
use ever_pinler_research_provider_api::{
    Plan, Project as Place, ProviderClient, ResearchProvider, RunRequest,
};
use serde_json::{Map, Value};

/// The workspace switched the supplier off.
pub(crate) const DISABLED: &str = "This research provider is disabled.";
/// The supplier needs an account the workspace has not connected.
pub(crate) const NEEDS_CONFIGURATION: &str = "This research provider requires configuration.";
/// A plan failed without a sentence of its own.
pub(crate) const INVALID_INPUTS: &str = "Invalid operation inputs.";

/// What a run asks of a supplier.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Asked {
    pub(crate) provider: String,
    pub(crate) capability: String,
    pub(crate) input: Map<String, Value>,
}

impl Asked {
    /// The request a supplier reads: the operation, its input and the place of the project, nothing of the workspace.
    pub(crate) fn request(&self, project: &Project) -> RunRequest {
        RunRequest {
            operation: self.capability.clone(),
            input: self.input.clone(),
            project: place_of(project),
        }
    }
}

/// The place a supplier measures in.
pub(crate) fn place_of(project: &Project) -> Place {
    Place {
        domain: project.domain.clone(),
        market: project.market.clone(),
        language: project.language.clone(),
    }
}

/// A research plugin of the workspace, as the parts of the host show it.
#[derive(Debug, Clone)]
pub(crate) struct Supplier(pub(crate) PartView);

impl Supplier {
    /// The supplier kept under this id, on or off, or nothing.
    pub(crate) async fn named(
        cx: &ModuleContext,
        scope: &TenantScope,
        provider: &str,
    ) -> Result<Option<Self>, Unavailable> {
        let parts = cx.parts().list(scope).await?;
        let found = parts.into_iter().find(|part| is_supplier(part, provider));
        Ok(found.map(Self))
    }

    /// Whether saved runs and checks name it so.
    pub(crate) fn is(&self, provider: &str) -> bool {
        self.0.manifest.saved_id() == provider
    }

    /// Its offer of this operation.
    pub(crate) fn offer(&self, capability: &str) -> Option<&Offer> {
        let contract = <dyn ResearchProvider>::CONTRACT;
        let provided = self.0.manifest.provides.iter();
        let ours = provided.filter(|one| one.contract == contract);
        let mut offers = ours.flat_map(|one| one.offers.iter());
        offers.find(|offer| offer.key == capability)
    }

    /// The fields of the operation that hold an imported sample, which the series leaves out.
    pub(crate) fn sample_fields(&self, capability: &str) -> Vec<String> {
        let offer = self.offer(capability);
        offer.map_or_default(|offer| offer.sample_fields.clone())
    }

    /// Refuses an operation it does not have, a supplier the workspace switched off and one without its account.
    pub(crate) fn refusal(&self, capability: &str) -> Option<Problem> {
        if self.offer(capability).is_none() {
            return Some(Problem::bad_request(UNSUPPORTED_OPERATION));
        }
        if !self.0.on {
            return Some(Problem::unavailable("provider_disabled", DISABLED));
        }
        if !self.0.configured {
            let problem = Problem::unavailable("provider_not_configured", NEEDS_CONFIGURATION);
            return Some(problem);
        }
        None
    }

    /// The client that runs: the plugin with the account of the workspace, or with the one of the operator where this
    /// workspace may spend it.
    pub(crate) async fn runner(
        &self,
        cx: &ModuleContext,
        scope: &TenantScope,
    ) -> Result<ProviderClient, Unavailable> {
        let part = &self.0.manifest.id;
        let ours = cx.connected::<dyn ResearchProvider>(scope, part).await?;
        Ok(self.client(ours))
    }

    /// The client that plans: the one that runs. A supplier that is off or has no account still plans, because an
    /// estimate is made before a person connects it; it gets nobody's account then.
    async fn planner(
        &self,
        cx: &ModuleContext,
        scope: &TenantScope,
    ) -> Result<ProviderClient, Unavailable> {
        let part = &self.0.manifest.id;
        match self.runner(cx, scope).await {
            Err(Unavailable::SwitchedOff | Unavailable::NotConnected) => {
                let ours = cx.without_account::<dyn ResearchProvider>(part).await?;
                Ok(self.client(ours))
            }
            answered => answered,
        }
    }

    /// The client of this plugin as it is built.
    fn client(&self, provider: Arc<dyn ResearchProvider>) -> ProviderClient {
        ProviderClient::new(provider, &self.0.manifest)
    }

    /// What one run plans, or the refusal of the supplier's own sentence, as the old app answered it.
    pub(crate) async fn plan(
        &self,
        cx: &ModuleContext,
        call: &Call,
        request: RunRequest,
    ) -> Result<Plan, ApiError> {
        let client = self.planner(cx, &call.scope()?).await?;
        let answer = client.plan(call, request).await;
        answer.map_err(|error| {
            let sentence = error.person.clone();
            let sentence = sentence.unwrap_or_else(|| INVALID_INPUTS.to_owned());
            ApiError::from(Problem::bad_request(sentence)).log(error.log)
        })
    }
}

fn is_supplier(part: &PartView, provider: &str) -> bool {
    researches(part) && part.manifest.saved_id() == provider
}

/// Whether a part is a research plugin.
fn researches(part: &PartView) -> bool {
    let contract = <dyn ResearchProvider>::CONTRACT;
    let mut provided = part.manifest.provides.iter();
    provided.any(|one| one.contract == contract)
}

/// Every research plugin of the workspace, on or off, in the order the host lists them.
pub(crate) async fn suppliers(
    cx: &ModuleContext,
    scope: &TenantScope,
) -> Result<Vec<Supplier>, Unavailable> {
    let parts = cx.parts().list(scope).await?;
    let ours = parts.into_iter().filter(researches);
    Ok(ours.map(Supplier).collect())
}
