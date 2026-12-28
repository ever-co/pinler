// SPDX-License-Identifier: Apache-2.0
//! Which tools of the module an assistant may run without a yes: none that starts or raises what a project spends.

use std::collections::BTreeSet;

use ever_pinler_module_api::{AgentTool, Module as _, OfferedTool, tools_of};

use crate::VisibilityModule;

/// They change something, cost nothing and can be taken back.
const RUN_AT_ONCE: [&str; 6] = [
    "add_visibility_comment",
    "change_visibility_comment",
    "pause_visibility",
    "remove_visibility_import",
    "save_markets",
    "save_persona",
];

fn asks_first(tool: &AgentTool) -> bool {
    let offered = OfferedTool {
        name: tool.note.name.to_string(),
        module: VisibilityModule.id(),
        description: tool.description.clone(),
        input: tool.input.clone(),
        hints: tool.hints,
        priced_by: tool.note.priced_by.as_ref().map(ToString::to_string),
        decision: tool.note.decision.clone(),
        change: tool.note.change.clone(),
        outside_text: tool.note.may_hold_outside_text(),
    };
    offered.asks_first()
}

#[test]
fn an_assistant_asks_before_it_starts_or_raises_what_a_project_spends() {
    let (tools, problems) = tools_of(&VisibilityModule);
    assert_eq!(problems, Vec::<String>::new());
    let at_once: BTreeSet<&str> = tools
        .iter()
        .filter(|tool| tool.hints.read_only != Some(true) && !asks_first(tool))
        .map(|tool| tool.note.name.as_str())
        .collect();
    assert_eq!(at_once, BTreeSet::from(RUN_AT_ONCE));
}
