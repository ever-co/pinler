// SPDX-License-Identifier: Apache-2.0
//! The operations of this module against the old API: the same addresses, callers, caches and tools.

use ever_pinler_http::Operations;
use ever_pinler_mod_projects::ProjectsModule;
use ever_pinler_module_api::{Module as _, module_problems};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::tool::ToolPolicy;
use ever_pinler_test_utils::{differences_to_old, old_operations};

#[test]
fn every_operation_is_declared_as_before() {
    let (_, document, problems) = ProjectsModule.router().into_parts();
    assert_eq!(problems, Vec::<String>::new());
    let mut old = old_operations("025");
    old.retain(|one| one.path.starts_with("/v1/projects"));
    let written = serde_json::to_value(&document).expect("a document");
    assert_eq!(differences_to_old(&written, &old), Vec::<String>::new());

    let declared = Operations::of(&document, None);
    let new = ["getProjectTimeZone", "renameProject", "setProjectTimeZone"];
    let as_before = declared
        .iter()
        .filter(|one| !new.contains(&one.id.as_str()));
    assert_eq!(as_before.count(), old.len());
    let mut tools: Vec<_> = declared
        .iter()
        .filter_map(|one| match &one.policy.tool {
            ToolPolicy::Tool(note) => Some(note.name.to_string()),
            ToolPolicy::Exempt { .. } => None,
        })
        .collect();
    tools.sort();
    let names = [
        "check_site_ownership",
        "create_project",
        "get_project",
        "get_project_time_zone",
        "get_site_ownership",
        "list_projects",
        "rename_project",
        "set_project_time_zone",
    ];
    assert_eq!(tools, names);
}

/// What the server asks of a module before it starts, its data plan included.
#[test]
fn the_module_fits_together() {
    let found = module_problems(&ProjectsModule, &Version::new(0, 1, 0));
    assert_eq!(found, Vec::<String>::new());
}

/// What a page of the web app may call: every operation a page of the old app reached, through the relay of the web
/// app or one of its own routes (the table in the log of lane K), the two about the time zone
/// and the new name, which are new. A mark lost or added fails here.
const OPEN_TO_A_PAGE: [&str; 8] = [
    "checkProjectOwnership",
    "createProject",
    "getProject",
    "getProjectOwnership",
    "getProjectTimeZone",
    "listProjects",
    "renameProject",
    "setProjectTimeZone",
];

#[test]
fn a_browser_reaches_what_a_page_of_the_old_app_reached() {
    let (_, document, _) = ProjectsModule.router().into_parts();
    let declared = Operations::of(&document, None);
    let open = declared.iter().filter(|one| one.policy.access.browser);
    let mut open: Vec<&str> = open.map(|one| one.id.as_str()).collect();
    open.sort_unstable();
    assert_eq!(open, OPEN_TO_A_PAGE);
}
