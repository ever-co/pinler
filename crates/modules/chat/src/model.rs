// SPDX-License-Identifier: Apache-2.0
//! The model the chat writes with: the first one the workspace connected.

use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_model_api::{DataPolicy, Description, ModelChat, ModelClient};
use ever_pinler_module_api::ModuleContext;

/// What a person reads when no model is connected.
pub(crate) const NO_MODEL: &str =
    "Connect a model first: an owner connects one in the settings of the workspace.";

/// The model of the workspace, when one is connected and working.
pub(crate) async fn model_of(cx: &ModuleContext, caller: &Principal) -> Option<ModelClient> {
    let scope = TenantScope::of(caller);
    let found = cx.contributions::<dyn ModelChat>(&scope).await.ok()?;
    if let Some(broken) = found.broken.first() {
        tracing::warn!(part = ?broken.part, "a model of the workspace could not be built");
    }
    let first = found.working.into_iter().next()?;
    ModelClient::new(Ok(first.contract)).ok()
}

/// The refusal when there is none.
pub(crate) fn no_model() -> Problem {
    Problem::conflict("no_model", NO_MODEL)
}

/// What the model says about itself, when it answers.
pub(crate) async fn described(
    cx: &ModuleContext,
    caller: &Principal,
    model: &ModelClient,
) -> Option<Description> {
    let call = cx.call(&caller.workspace);
    model.describe(&call).await.ok()
}

/// Where the text goes, as one word.
pub(crate) const fn goes_to(policy: &DataPolicy) -> &'static str {
    match policy {
        DataPolicy::ThisComputer => "this_computer",
        DataPolicy::Outside { .. } => "outside",
        DataPolicy::HostedByEver => "hosted_by_ever",
    }
}
