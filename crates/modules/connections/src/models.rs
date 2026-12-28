// SPDX-License-Identifier: Apache-2.0
//! `connections.models@1`: which model does which kind of work in this workspace.
//!
//! The rules stand in the contract. This module keeps what the owners chose, finds the models that are connected, and
//! answers every part that asks a model.

mod choices;
pub(crate) mod http;
pub(crate) mod table;
#[cfg(test)]
pub(crate) mod tests;
mod views;

use ever_pinler_connections_api::models::{ConnectedModel, ModelAnswer, ModelAsk, Models};
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_model_api::{DataPolicy, Description, ModelChat};
use ever_pinler_module_api::{Contribution, ModuleContext, Unavailable};

/// A model plugin that works in this workspace, with what it says about itself.
pub(crate) struct Working {
    pub(crate) found: Contribution<dyn ModelChat>,
    pub(crate) title: String,
    /// None when it did not say.
    pub(crate) says: Option<Description>,
}

impl Working {
    pub(crate) fn connected(&self) -> ConnectedModel {
        let data = self.says.as_ref().map(|says| &says.data);
        ConnectedModel {
            plugin: self.found.part.clone(),
            title: self.title.clone(),
            on_this_computer: data == Some(&DataPolicy::ThisComputer),
        }
    }
}

/// Every model plugin that works in this workspace, in the order in which the chat takes the first one.
pub(crate) async fn working(
    cx: &ModuleContext,
    scope: &TenantScope,
    call: &Call,
) -> Result<Vec<Working>, Unavailable> {
    let found = match cx.contributions::<dyn ModelChat>(scope).await {
        Ok(found) => found.working,
        Err(Unavailable::Failed(why)) => return Err(Unavailable::Failed(why)),
        Err(_) => return Ok(Vec::new()),
    };
    if found.is_empty() {
        return Ok(Vec::new());
    }
    let titles = cx.plugins::<dyn ModelChat>(scope).await?;
    let mut working = Vec::new();
    for one in found {
        let title = titles.iter().find(|state| state.manifest.id == one.part);
        let title = title.map_or_else(
            || one.part.to_string(),
            |state| state.manifest.title.clone(),
        );
        // It asks nobody outside, so one after the other is quick.
        let says = one.contract.describe(call, Nothing {}).await.ok();
        working.push(Working {
            found: one,
            title,
            says,
        });
    }
    Ok(working)
}

/// The service of the module.
pub(crate) struct ModelsService(pub(crate) ModuleContext);

#[async_trait]
impl Models for ModelsService {
    async fn choose(&self, call: &Call, ask: ModelAsk) -> Answer<Result<ModelAnswer, Problem>> {
        let failed = |why: String| CallError::retry("not_read", why);
        let scope = call.scope()?;
        let txn = self.0.txn(&scope).await;
        let txn = txn.map_err(|error| failed(error.to_string()))?;
        let chosen = table::choices(&txn, ask.project).await;
        let chosen = chosen.map_err(|error| failed(error.to_string()))?;
        let done = txn.rollback().await;
        done.map_err(|error| failed(error.to_string()))?;
        let working = working(&self.0, &scope, call).await;
        let working = working.map_err(|error| failed(error.to_string()))?;
        let connected: Vec<ConnectedModel> = working.iter().map(Working::connected).collect();
        Ok(chosen.choose(&ask, &connected))
    }
}
