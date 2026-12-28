// SPDX-License-Identifier: Apache-2.0
//! The operations of this module against the old API: the same addresses, callers, caches and tools.

use ever_pinler_http::Operations;
use ever_pinler_mod_identity::IdentityModule;
use ever_pinler_module_api::{Module as _, module_problems};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::tool::ToolPolicy;
use ever_pinler_test_utils::{differences_to_old, old_operations};

#[test]
fn every_operation_is_declared_as_before() {
    let (_, document, problems) = IdentityModule.router().into_parts();
    assert_eq!(problems, Vec::<String>::new());
    let mut old = old_operations("025");
    old.retain(|one| {
        let path = one.path.as_str();
        let is_account = path.starts_with("/api/auth/") || path.starts_with("/v1/auth/");
        (is_account && !path.contains("integration-key")) || path == "/v1/demo"
    });
    assert_eq!(old.len(), 20);
    let written = serde_json::to_value(&document).expect("a document");
    assert_eq!(differences_to_old(&written, &old), Vec::<String>::new());

    let declared = Operations::of(&document, None);
    assert_eq!(declared.iter().count(), old.len());
    let has_tool = |policy: &ToolPolicy| matches!(policy, ToolPolicy::Tool(_));
    assert!(!declared.iter().any(|one| has_tool(&one.policy.tool)));
}

/// What the server asks of a module before it starts.
#[test]
fn the_module_fits_together() {
    let found = module_problems(&IdentityModule, &Version::new(0, 1, 0));
    assert_eq!(found, Vec::<String>::new());
}

/// What a page of the web app may call: every operation a page of the old app reached, through the relay of the web
/// app or one of its own routes (the table in the log of lane K), and nothing else. A mark lost or added fails here.
const OPEN_TO_A_PAGE: [&str; 20] = [
    "browserSignInError",
    "browserSignInMethods",
    "browserWorkspaceMember",
    "connectBrowserProvider",
    "consumeBrowserMailLink",
    "demoRoles",
    "disconnectBrowserProvider",
    "endBrowserSession",
    "finishBrowserPasswordReset",
    "finishBrowserProvider",
    "listBrowserAccounts",
    "openBrowserResetForm",
    "registerBrowserAccount",
    "requestBrowserPasswordReset",
    "requestEmailSignIn",
    "signInPassword",
    "startAnonymousChallenge",
    "startAnonymousWorkspace",
    "startBrowserProvider",
    "verifyBrowserEmail",
];

#[test]
fn a_browser_reaches_what_a_page_of_the_old_app_reached() {
    let (_, document, _) = IdentityModule.router().into_parts();
    let declared = Operations::of(&document, None);
    let open = declared.iter().filter(|one| one.policy.access.browser);
    let mut open: Vec<&str> = open.map(|one| one.id.as_str()).collect();
    open.sort_unstable();
    assert_eq!(open, OPEN_TO_A_PAGE);
}
