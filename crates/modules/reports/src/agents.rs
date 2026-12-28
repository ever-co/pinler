// SPDX-License-Identifier: Apache-2.0
//! The tools agents get of the routes.

use ever_pinler_core::name::ToolName;
use ever_pinler_plugin_api::decision::Decision;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use ever_pinler_plugin_api::undo::Undo;

/// Why the page of a list names its defaults.
pub(crate) const FIRST_PAGE: &str = "The defaults of the list stand in the schema now; without them an agent gets the first page as before.";
/// Why any text goes as the id of a report.
const ANY_REPORT: &str =
    "The operation knows which reports there are, and says so about an id none of them has.";
/// Why the filters are more than names with values.
const FILTERS: &str = "The tool says which filters each report takes; before it took any name, and the operation refused the wrong ones.";
/// Why the request key can be longer.
const KEY: &str =
    "The tool takes the key with the length and characters of the operation's header.";

/// The saved view a change is about, as a person sees it when the call has to wait.
fn of_view(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("get_saved_view"))
        .shows("Name until now", "name")
}

pub(crate) fn list_reports() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_reports"))
        .description("Discover installed read-only project reports and their versioned evidence capabilities.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
        .default("limit", 50)
        .default("offset", 0)
        .differs("limit", FIRST_PAGE)
        .differs("offset", FIRST_PAGE)
}

pub(crate) fn get_report() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_report"))
        .description(
            "Read paginated observed topics and links to the exact stored evidence. Use a group key for more evidence.",
        )
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
        .differs("reportId", ANY_REPORT)
        .differs("limit", FIRST_PAGE)
        .differs("offset", FIRST_PAGE)
        .differs("evidenceLimit", FIRST_PAGE)
        .differs("evidenceOffset", FIRST_PAGE)
}

pub(crate) fn list_saved_views() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_saved_views"))
        .description("List named active or archived reports in this authorized project.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
        .differs("state", FIRST_PAGE)
        .differs("limit", FIRST_PAGE)
        .differs("offset", FIRST_PAGE)
}

pub(crate) fn get_saved_view() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_saved_view"))
        .description(
            "Read a saved report target, explicit filters, audit selections and current revision.",
        )
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn create_saved_view() -> ToolNote {
    ToolNote::new(ToolName::from_static("create_saved_view"))
        .undone_by(
            Undo::by(ToolName::from_static("update_saved_view"))
                .answer("viewId", "id")
                .answer("revision", "revision")
                .fixed("archived", true),
        )
        .description("Save named answer comparison windows or audit history filters for a project. Reuse the request key when retrying.")
        .hints(ToolHints::writes().destructive(false).idempotent(true))
        .rename(Member::path("id"), "projectId")
        .trim(&["name"])
        .rename(Member::header("Idempotency-Key"), "requestKey")
        .differs("requestKey", KEY)
        .differs("filters", FILTERS)
}

pub(crate) fn update_saved_view() -> ToolNote {
    ToolNote::new(ToolName::from_static("update_saved_view"))
        .changes(of_view("Changes this saved view."))
        .description("Rename or change a saved report, or explicitly archive or restore it, using its current revision.")
        .hints(ToolHints::writes().destructive(false))
        .rename(Member::path("id"), "projectId")
        .trim(&["name"])
        .differs("filters", FILTERS)
}
