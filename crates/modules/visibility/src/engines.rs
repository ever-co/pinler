// SPDX-License-Identifier: Apache-2.0
//! Every answer engine a workspace can ask: the plugins of answer engines, then the research providers whose research
//! returns answers, each through the adapter and priced by its table.

use std::sync::Arc;

use ever_pinler_answer_engine_api::AnswerEngine;
use ever_pinler_answer_via_research::{AnswerViaResearch, PRICES};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_module_api::{ModuleContext, Unavailable};
use ever_pinler_research_provider_api::ResearchProvider;

/// One answer engine and the plugin that serves it.
pub(crate) struct Asking {
    /// The plugin, as saved engines name it.
    pub(crate) plugin: String,
    pub(crate) engine: Arc<dyn AnswerEngine>,
}

/// The engines of every plugin the workspace switched on and can call. A research provider counts when its manifest
/// offers answers with a choice of surface and the adapter knows what its calls cost.
pub(crate) async fn answer_engines(
    cx: &ModuleContext,
    scope: &TenantScope,
) -> Result<Vec<Asking>, Unavailable> {
    let plugins = cx.contributions::<dyn AnswerEngine>(scope).await?;
    let mut found: Vec<Asking> = plugins
        .working
        .into_iter()
        .map(|one| Asking {
            plugin: one.part.to_string(),
            engine: one.contract,
        })
        .collect();
    let providers = cx.contributions::<dyn ResearchProvider>(scope).await?;
    if providers.working.is_empty() {
        return Ok(found);
    }
    let parts = cx.parts().list(scope).await?;
    for one in providers.working {
        let view = parts.iter().find(|view| view.manifest.id == one.part);
        let adapted =
            view.and_then(|view| AnswerViaResearch::new(one.contract, &view.manifest, PRICES));
        if let Some(engine) = adapted {
            found.push(Asking {
                plugin: one.part.to_string(),
                engine: Arc::new(engine),
            });
        }
    }
    Ok(found)
}
