// SPDX-License-Identifier: Apache-2.0
//! The tools agents get of the operations, with the descriptions of the old tools.

use ever_pinler_core::name::ToolName;
use ever_pinler_plugin_api::decision::Decision;
use ever_pinler_plugin_api::tool::{Member, ToolBody, ToolHints, ToolNote};
use ever_pinler_plugin_api::undo::Undo;

/// Why the agent may give an offset past the old limits now.
const PAGES: &str = "The old server took any number there and no project has so many alerts.";
/// Why the agent names other kinds of alert than the old server.
const KINDS: &str = "The kinds of alert come from the modules of the build: the kinds of modules that are not ported \
                     yet come back with those modules, and the module of search figures adds its own.";

fn reads(name: &'static str, description: &str) -> ToolNote {
    ToolNote::new(ToolName::from_static(name))
        .description(description)
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

fn changes(name: &'static str, description: &str) -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static(name))
        .description(description)
        .hints(hints)
        .rename(Member::path("id"), "projectId")
}

/// The rule a change is about, as a person sees it when the call has to wait.
fn of_rule(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("list_alert_rules"))
        .shows("Alert about", "[id=input.ruleId].trigger")
}

/// The alert a change is about.
fn of_alert(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("list_research_alerts"))
        .shows("Alert about", "[id=input.alertId].trigger")
        .shows("From", "[id=input.alertId].createdAt")
}

pub(crate) fn list_alert_sinks() -> ToolNote {
    reads(
        "list_alert_sinks",
        "List alert destinations granted to the project tenant.",
    )
    .no_outside_text()
}

pub(crate) fn list_alert_rules() -> ToolNote {
    reads(
        "list_alert_rules",
        "List enabled and paused project alert rules.",
    )
    .no_outside_text()
}

pub(crate) fn list_research_alerts() -> ToolNote {
    reads(
        "list_research_alerts",
        "Read the project inbox, delivery state and evidence run identifiers.",
    )
    .no_outside_text()
    .differs(
        "alertId",
        "Whoever has the id of one alert reads that one, whatever page it is on. The old tool had pages only.",
    )
    .differs("offset", PAGES)
}

pub(crate) fn create_alert_rule() -> ToolNote {
    changes(
        "create_alert_rule",
        "Opt into future observed rank changes, failed research checks, listings that disappear from a destination or replies an agent recorded that wait for the person, drafts an agent or Pinler wrote, mention pages that started or stopped naming the product, or a weekly summary of the submissions whose state changed (submissions-weekly). An external sink receives alert metadata.",
    )
        .undone_by(
            Undo::by(ToolName::from_static("set_alert_rule_state"))
                .answer("ruleId", "id")
                .fixed("enabled", false),
        )
    .no_outside_text()
    .differs("trigger", KINDS)
}

pub(crate) fn set_alert_rule_state() -> ToolNote {
    changes(
        "set_alert_rule_state",
        "Enable or pause a project alert rule.",
    )
    .changes(of_rule("Turns this rule on or off."))
    .no_outside_text()
}

pub(crate) fn mark_research_alert_read() -> ToolNote {
    changes(
        "mark_research_alert_read",
        "Mark an inbox alert as read for this project.",
    )
    .changes(of_alert("Marks this alert as read."))
    .no_outside_text()
    .body(ToolBody::EmptyObject)
}

pub(crate) fn retry_alert_delivery() -> ToolNote {
    changes(
        "retry_alert_delivery",
        "Retry a failed or suppressed external delivery with its original event identifier.",
    )
    .changes(of_alert("Sends this alert again."))
    .no_outside_text()
    .body(ToolBody::EmptyObject)
}
