// SPDX-License-Identifier: Apache-2.0
//! The routes. Reading is for everybody with an account in the workspace, changing for its owners.

mod installation;
mod me;
mod modules;
mod plugins;

use ever_pinler_core::access::AccessRule;
use ever_pinler_core::name::ScopeName;
use ever_pinler_http::{ModuleRouter, OperationPolicy, routes};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::ToolPolicy;

use crate::agents;

/// The scope of an integration key that may only read.
const READ: ScopeName = ScopeName::from_static("read");
/// How "Sign up to ..." goes on for a visitor.
const FOR_ACCOUNTS: &str = "set up modules and plugins";
const DEMO_STAYS: &str =
    "The demo keeps its modules and plugins as they are. Open your own workspace to change them.";
const DEMO_STORES_NO_KEYS: &str = "The demo cannot store provider keys or connect accounts. Open your own workspace to connect a provider.";

/// The page of the module in the web app lists and changes modules and plugins. The rest is for programs and agents.
pub(crate) fn router() -> ModuleRouter<ModuleContext> {
    let reads = || AccessRule::signed_in().integration(READ);
    let people_read = || reads().account_to(FOR_ACCOUNTS).browser_too();
    let owners = |demo: &str| {
        AccessRule::owners()
            .account_to(FOR_ACCOUNTS)
            .not_in_demo(demo)
            .browser_too()
    };
    let by_protocol = ToolPolicy::exempt("An agent gets the list of tools from its own protocol.");
    ModuleRouter::new()
        .route(
            routes!(me::get_me),
            OperationPolicy::new(reads(), agents::get_me()),
        )
        .route(
            routes!(modules::list_modules),
            OperationPolicy::new(people_read(), agents::list_modules()),
        )
        .route(
            routes!(modules::switch_module),
            OperationPolicy::new(owners(DEMO_STAYS), agents::switch_module()),
        )
        .route(
            routes!(plugins::list_plugins),
            OperationPolicy::new(people_read(), agents::list_plugins()),
        )
        .route(
            routes!(plugins::switch_plugin),
            OperationPolicy::new(owners(DEMO_STAYS), agents::switch_plugin()),
        )
        .route(
            routes!(plugins::save_plugin_settings),
            OperationPolicy::new(owners(DEMO_STAYS), agents::save_settings()),
        )
        .route(
            routes!(plugins::save_plugin_account),
            OperationPolicy::new(owners(DEMO_STORES_NO_KEYS), agents::connect_plugin()),
        )
        .route(
            routes!(plugins::remove_plugin_account),
            OperationPolicy::new(owners(DEMO_STORES_NO_KEYS), agents::remove_account()),
        )
        .route(
            routes!(plugins::add_plugin_account),
            OperationPolicy::new(owners(DEMO_STORES_NO_KEYS), agents::takes_secrets()),
        )
        .route(
            routes!(plugins::save_plugin_more_account),
            OperationPolicy::new(owners(DEMO_STORES_NO_KEYS), agents::takes_secrets()),
        )
        .route(
            routes!(plugins::remove_plugin_more_account),
            OperationPolicy::new(owners(DEMO_STORES_NO_KEYS), agents::remove_more_account()),
        )
        .route(
            routes!(installation::list_seams),
            OperationPolicy::new(AccessRule::operators(), agents::list_seams()),
        )
        .route(
            routes!(installation::list_tools),
            OperationPolicy::new(reads(), by_protocol),
        )
}
