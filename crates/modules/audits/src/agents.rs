// SPDX-License-Identifier: Apache-2.0
//! The tools agents get of the operations.

use ever_pinler_core::name::ToolName;
use ever_pinler_plugin_api::decision::Decision;
use ever_pinler_plugin_api::tool::{Member, ToolBody, ToolHints, ToolNote};
use ever_pinler_plugin_api::undo::Undo;

fn reads(name: &'static str, description: &str) -> ToolNote {
    ToolNote::new(ToolName::from_static(name))
        .description(description)
        .hints(ToolHints::reads())
}

fn changes(name: &'static str, description: &str) -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static(name))
        .description(description)
        .hints(hints.open_world(false))
        .rename(Member::path("crawlId"), "crawlId")
        .body(ToolBody::EmptyObject)
}

/// The crawl a change is about, as a person sees it when the call has to wait.
fn of_crawl(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("get_crawl"))
        .shows("Site", "start")
        .shows("Started", "createdAt")
        .shows("State until now", "state")
}

pub(crate) fn list_crawls() -> ToolNote {
    reads("list_crawls", "List the crawls of a project's site, the newest first, with their state, health and issue counts.")
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn start_crawl() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(false);
    ToolNote::new(ToolName::from_static("start_crawl"))
        .undone_by(Undo::by(ToolName::from_static("delete_crawl")).answer("crawlId", "id"))
        .description(
            "Start a site audit: crawl the site of a project and find its problems. Give a start address, the most pages (up to 10,000), include and exclude patterns, or leave them out. One crawl of a workspace runs at a time; read it with get_crawl.",
        )
        .hints(hints.open_world(true))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn get_crawl() -> ToolNote {
    reads(
        "get_crawl",
        "Read one crawl: its state, the pages read so far, its health and issue counts once it is over.",
    )
}

pub(crate) fn pause_crawl() -> ToolNote {
    changes(
        "pause_crawl",
        "Pause a running crawl. resume_crawl goes on where it stopped.",
    )
    .undone_by(Undo::by(ToolName::from_static("resume_crawl")))
    .changes(of_crawl("Pauses this crawl."))
}

pub(crate) fn resume_crawl() -> ToolNote {
    changes("resume_crawl", "Resume a paused crawl.")
        .undone_by(Undo::by(ToolName::from_static("pause_crawl")))
        .changes(of_crawl("Goes on with this crawl."))
}

pub(crate) fn stop_crawl() -> ToolNote {
    changes(
        "stop_crawl",
        "Stop a crawl. Its issues are found for the pages it read.",
    )
    .changes(of_crawl("Stops this crawl."))
}

pub(crate) fn delete_crawl() -> ToolNote {
    let hints = ToolHints::writes().destructive(true).idempotent(false);
    ToolNote::new(ToolName::from_static("delete_crawl"))
        .changes(of_crawl("Deletes this crawl with its pages and issues."))
        .description(
            "Delete a crawl that is over, with its pages and issues. Ask the person first.",
        )
        .hints(hints.open_world(false))
}

pub(crate) fn list_crawl_pages() -> ToolNote {
    reads(
        "list_crawl_pages",
        "List the pages a crawl read: status, title, words, depth, links in and out, time to the first byte. Filter by a piece of the address or title, outcome or status; sort by slowest, fewestWords, fewestLinksIn or deepest.",
    )
}

pub(crate) fn get_crawl_page() -> ToolNote {
    reads(
        "get_crawl_page",
        "Read one page of a crawl with the links on it, the pages that link to it and its issues.",
    )
}

pub(crate) fn list_crawl_issues() -> ToolNote {
    reads(
        "list_crawl_issues",
        "List the issues a crawl found, errors first: rule, page, evidence, and whether each is new, open or fixed against the crawl before. Filter by rule, group, severity, change or page.",
    )
}

pub(crate) fn get_issue_fix() -> ToolNote {
    reads(
        "get_issue_fix",
        "Read how to fix one issue: why it matters, how to fix it, and a ready task with the page and the evidence. Use the task when you can change the site.",
    )
}

pub(crate) fn list_link_ideas() -> ToolNote {
    reads(
        "list_internal_link_ideas",
        "List ideas for links within the site: pages that few pages link to, and pages about the same thing that could link to them.",
    )
}

pub(crate) fn get_site_health() -> ToolNote {
    reads(
        "get_site_health",
        "Read the health of a project's site from 0 to 100 with its formula, the trend over the last crawls and the issues by group.",
    )
    .rename(Member::path("id"), "projectId")
}

pub(crate) fn list_audit_rules() -> ToolNote {
    reads(
        "list_audit_rules",
        "List the rules of the site audit with their group, severity, why they matter and how to fix them.",
    )
    .no_outside_text()
}

pub(crate) fn list_audit_history() -> ToolNote {
    reads(
        "list_audit_history",
        "Read a project’s saved audit timeline, measured scope and page findings. Optional dates are inclusive UTC run dates.",
    )
    .rename(Member::path("id"), "projectId")
}

pub(crate) fn get_audit_campaign() -> ToolNote {
    reads(
        "get_audit_campaign",
        "Read coverage and finding changes across stored audits matching the anchor run’s scope. Dates are inclusive UTC run dates. Use compare_audit_findings on a returned pair for its page evidence.",
    )
    .rename(Member::path("id"), "projectId")
}

pub(crate) fn compare_audit_findings() -> ToolNote {
    reads(
        "compare_audit_findings",
        "Compare two same-scope archived audits and return per-page findings with run observation indices.",
    )
    .rename(Member::path("id"), "projectId")
}
