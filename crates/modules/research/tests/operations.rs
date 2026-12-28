// SPDX-License-Identifier: Apache-2.0
//! The operations of this module against the old API: the same addresses, callers and tools, and the price of a run
//! beside them.

use ever_pinler_http::Operations;
use ever_pinler_mod_research::ResearchModule;
use ever_pinler_module_api::{Module as _, module_problems};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::tool::ToolPolicy;
use ever_pinler_test_utils::{differences_to_old, old_operations};

/// The operations of the old runs, briefs, estimates, schedules, watchlist, actions and figures this module
/// brings back.
const BROUGHT_BACK: [&str; 24] = [
    "startRun",
    "listRuns",
    "getRun",
    "compareRuns",
    "createBrief",
    "listBriefs",
    "estimateCost",
    "listEstimates",
    "createSchedule",
    "listSchedules",
    "updateSchedule",
    "prepareKeywordRankWatch",
    "saveKeywordRankWatch",
    "saveWatch",
    "listWatch",
    "runWatch",
    "scheduleWatch",
    "listActions",
    "updateAction",
    "getDashboard",
    "compareAnswerCohorts",
    "listResearchPacks",
    "previewResearchPack",
    "applyResearchPack",
];

#[test]
fn every_operation_is_declared_as_before() {
    let (_, document, problems) = ResearchModule.router().into_parts();
    assert_eq!(problems, Vec::<String>::new());
    let mut old = old_operations("024");
    old.retain(|one| BROUGHT_BACK.contains(&one.id.as_str()));
    assert_eq!(old.len(), BROUGHT_BACK.len());
    let written = serde_json::to_value(&document).expect("a document");
    assert_eq!(differences_to_old(&written, &old), Vec::<String>::new());

    let declared = Operations::of(&document, None);
    assert_eq!(declared.iter().count(), old.len() + 1, "and the price");
    let mut tools: Vec<_> = declared
        .iter()
        .filter_map(|one| match &one.policy.tool {
            ToolPolicy::Tool(note) => Some(note.name.to_string()),
            ToolPolicy::Exempt { .. } => None,
        })
        .collect();
    tools.sort();
    let names = [
        "apply_research_pack",
        "compare_answer_cohorts",
        "compare_runs",
        "create_brief",
        "create_schedule",
        "estimate_research",
        "get_dashboard",
        "get_run",
        "list_actions",
        "list_briefs",
        "list_estimates",
        "list_research_packs",
        "list_runs",
        "list_schedules",
        "list_watchlist",
        "prepare_keyword_rank_watch",
        "preview_research_pack",
        "price_research",
        "run_research",
        "run_watch",
        "save_keyword_rank_watch",
        "save_watch",
        "schedule_watch",
        "update_action",
        "update_schedule",
    ];
    assert_eq!(tools, names);
}

/// What the server asks of a module before it starts, its data plan included.
#[test]
fn the_module_fits_together() {
    let found = module_problems(&ResearchModule, &Version::new(0, 1, 0));
    assert_eq!(found, Vec::<String>::new());
}

#[test]
fn a_browser_reaches_every_operation() {
    let (_, document, _) = ResearchModule.router().into_parts();
    let declared = Operations::of(&document, None);
    let closed = declared.iter().filter(|one| !one.policy.access.browser);
    let closed: Vec<&str> = closed.map(|one| one.id.as_str()).collect();
    assert_eq!(closed, Vec::<&str>::new());
}
