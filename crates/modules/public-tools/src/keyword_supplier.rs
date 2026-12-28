// SPDX-License-Identifier: Apache-2.0
//! The keyword supplier of the operator. A visitor has no account, and nothing of a workspace is read here: only what the
//! operator set up is asked, whatever a workspace switched off.

use ever_pinler_module_api::{ModuleContext, Unavailable};
use ever_pinler_research_provider_api::{KeywordSupplier, ResearchProvider};

use crate::settings;

/// The first research supplier with an account of the operator that has figures of keywords. None: there is no such
/// supplier, or the operator lets nobody spend it here. Nobody is called to find out.
pub(crate) async fn of_the_operator(
    cx: &ModuleContext,
) -> Result<Option<KeywordSupplier>, Unavailable> {
    if settings::lookups_a_day(cx.env()) == 0 {
        return Ok(None);
    }
    let suppliers = cx.operator_connections::<dyn ResearchProvider>().await?;
    for broken in &suppliers.broken {
        let (supplier, why) = (&broken.part, &broken.why);
        tracing::warn!(%supplier, %why, "a research supplier of the operator was not built");
    }
    let call = cx.installation_call();
    for supplier in suppliers.working {
        let found = KeywordSupplier::of(supplier.contract, &call).await;
        if found.is_some() {
            return Ok(found);
        }
    }
    Ok(None)
}
