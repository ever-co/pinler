// SPDX-License-Identifier: Apache-2.0
//! The operations of the module: the list of providers and the settings of one, as the old API had them, and the check
//! of the keys a workspace saved. Reading the list is for every member and for an integration key that reads; reading
//! the settings for every member; changing them for owners with an account, never in the demo. The providers page of
//! the web app calls each of them.

mod providers;
#[cfg(test)]
mod tests;
mod views;

use axum::http::header::CACHE_CONTROL;
use ever_pinler_core::access::AccessRule;
use ever_pinler_http::{ModuleRouter, OperationPolicy, routes, with_headers};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_workspaces_api::KeyScope;

use crate::{agents, models};

/// What a visitor without an account reads: "Sign up to connect a provider."
const FOR_ACCOUNTS: &str = "connect a provider";
/// The demo keeps no account, as in the old app.
const DEMO_NO_ACCOUNTS: &str = "The demo cannot store provider keys or connect accounts. Open your own workspace to connect a provider.";
/// The page of the web app with every provider of the workspace.
const PROVIDERS_PAGE: &str = "/providers";

/// The page of the web app where a person connects a provider.
pub(crate) const fn providers_page() -> &'static str {
    PROVIDERS_PAGE
}

pub(crate) fn router() -> ModuleRouter<ModuleContext> {
    let lists = AccessRule::signed_in()
        .integration(KeyScope::Read.name())
        .browser_too();
    let reads = AccessRule::signed_in().browser_too();
    let changes = AccessRule::owners()
        .account_to(FOR_ACCOUNTS)
        .not_in_demo(DEMO_NO_ACCOUNTS)
        .browser_too();
    let never_kept = [(CACHE_CONTROL, "private, no-store")];
    let router = ModuleRouter::new()
        .route(
            with_headers(routes!(providers::list_providers), never_kept),
            OperationPolicy::new(lists.clone(), agents::list_providers()),
        )
        .route(
            routes!(providers::get_provider_settings),
            OperationPolicy::new(reads, agents::get_settings()),
        )
        .route(
            routes!(providers::patch_provider_settings),
            OperationPolicy::new(changes.clone(), agents::update_settings()),
        )
        .route(
            routes!(providers::disconnect_provider),
            OperationPolicy::new(changes.clone(), agents::disconnect()),
        )
        .route(
            routes!(providers::check_provider),
            OperationPolicy::new(changes, agents::check()),
        );
    models::http::router(router, &lists)
}
