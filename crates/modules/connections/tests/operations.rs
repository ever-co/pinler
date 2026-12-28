// SPDX-License-Identifier: Apache-2.0
//! The operations of this module against the old API: the same addresses, callers, caches and tools.

use ever_pinler_http::Operations;
use ever_pinler_mod_connections::ConnectionsModule;
use ever_pinler_module_api::{Module as _, module_problems};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::tool::ToolPolicy;
use ever_pinler_test_utils::{differences_to_old, old_operations};

/// The operations of the old providers page this module brings back. Signing in at Google and its reporting properties
/// come with the plugin that reads Google data.
const BROUGHT_BACK: [&str; 4] = [
    "listProviders",
    "getProviderSettings",
    "patchProviderSettings",
    "disconnectProvider",
];

#[test]
fn every_operation_is_declared_as_before() {
    let (_, document, problems) = ConnectionsModule.router().into_parts();
    assert_eq!(problems, Vec::<String>::new());
    let mut old = old_operations("024");
    old.retain(|one| BROUGHT_BACK.contains(&one.id.as_str()));
    assert_eq!(old.len(), BROUGHT_BACK.len());
    let written = serde_json::to_value(&document).expect("a document");
    assert_eq!(differences_to_old(&written, &old), Vec::<String>::new());

    let declared = Operations::of(&document, None);
    let new = 1 + 3;
    assert_eq!(
        declared.iter().count(),
        old.len() + new,
        "the check, the models"
    );
    let mut tools: Vec<_> = declared
        .iter()
        .filter_map(|one| match &one.policy.tool {
            ToolPolicy::Tool(note) => Some(note.name.to_string()),
            ToolPolicy::Exempt { .. } => None,
        })
        .collect();
    tools.sort();
    let names = [
        "check_provider",
        "disconnect_provider",
        "get_model_choices",
        "get_provider_settings",
        "list_models",
        "list_providers",
        "update_provider_settings",
    ];
    assert_eq!(tools, names);
}

/// What the server asks of a module before it starts, its data plan included.
#[test]
fn the_module_fits_together() {
    let found = module_problems(&ConnectionsModule, &Version::new(0, 1, 0));
    assert_eq!(found, Vec::<String>::new());
}

/// What a page of the web app may call: every operation of the old providers page, the check beside them, and the models.
const OPEN_TO_A_PAGE: [&str; 8] = [
    "checkProvider",
    "disconnectProvider",
    "getProviderSettings",
    "listModels",
    "listProviders",
    "patchProviderSettings",
    "readModelChoices",
    "saveModelChoices",
];

#[test]
fn a_browser_reaches_every_operation_of_the_two_pages() {
    let (_, document, _) = ConnectionsModule.router().into_parts();
    let declared = Operations::of(&document, None);
    let open = declared.iter().filter(|one| one.policy.access.browser);
    let mut open: Vec<&str> = open.map(|one| one.id.as_str()).collect();
    open.sort_unstable();
    assert_eq!(open, OPEN_TO_A_PAGE);
}
