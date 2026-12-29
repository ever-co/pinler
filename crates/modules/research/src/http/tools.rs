// SPDX-License-Identifier: Apache-2.0
//! The tools agents get of the operations, with the descriptions of the old tools. Starting a run spends money with
//! the supplier, so its tool is priced by `price_research`, which reads the plan of the run and stores nothing. A
//! schedule spends money at each turn, and the person agrees to it when the schedule is made.

use ever_pinler_core::name::ToolName;
use ever_pinler_plugin_api::decision::Decision;
use ever_pinler_plugin_api::tool::{Member, ToolBody, ToolHints, ToolNote};
use ever_pinler_plugin_api::undo::Undo;

/// Why the agent may page through a list the old tool gave whole.
const PAGES: &str =
    "The old tool gave the newest page; the operation takes a page as the old API did.";
/// Why the agent may name a state or a supplier.
const FILTERS: &str = "The old tool listed every run; the operation also lists the runs in one state or of one supplier, over every run of the project.";
/// Why the agent may name a series.
const SERIES: &str = "The old tool listed every run; the operation also lists the runs of one series, as the old API did.";
/// Why the key of the tool is longer and optional.
const KEY: &str = "The tool takes the key with the length and characters of the operation's header, written as the operation writes them; without one, a repeat starts a second run.";

/// Why a schedule takes a request key now.
const SCHEDULE_KEY: &str = "The old tool took no key, so a call repeated after a lost answer made a second schedule; with a key it answers the first one.";

/// Why a schedule takes a time now.
const SCHEDULE_TIME: &str = "The old schedule ran one interval after it was made; with a time it runs at that hour, on the clock of the project.";

/// Why the names of a supplier and its operation have limits.
const NAMES: &str = "The operation refuses a name outside 1 to 96 small letters, digits, dots and dashes, as the old check of the body did; the tool now says so.";
/// Why the page of the old tool has a default now.
const FIRST_PAGE: &str = "The old tool sent the first 50 when the agent named no page; the operation says that default, and the tool still sends it.";
/// Why the pages of evidence name their defaults.
const FIRST_EVIDENCE: &str =
    "The operation says the default now: the newest five answers of each window, as before.";
/// Why the period of the figures has a default now.
const PERIOD: &str = "The old tool sent 30 days when the agent named no period; the operation says that default, and the tool still sends it.";

/// Why the place of a finding has no largest value.
const PLACE: &str = "The old tool capped the place at the largest 32-bit number; the operation takes any place and answers that no such finding was found.";

/// The tool that prices a run.
pub(crate) const PRICE: ToolName = ToolName::from_static("price_research");

/// The task a change is about, as a person sees it when the call has to wait.
fn of_task(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("list_actions"))
        .shows("Task", "[id=input.actionId].title")
}

/// The run a change is about.
fn of_run(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("get_run"))
        .shows("Research", "capability")
        .shows("From", "createdAt")
}

/// The keyword a change is about.
fn of_keyword(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("prepare_keyword_rank_watch"))
        .shows("Keyword", "keyword")
        .shows("Market", "market")
}

/// The watched check a change is about.
fn of_watch(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("list_watchlist"))
        .shows("Watch", "[id=input.itemId].name")
}

/// The schedule a change is about, by what it checks.
fn of_schedule(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("list_schedules"))
        .shows("Check", "[id=input.scheduleId].capability")
        .shows("About", "[id=input.scheduleId].input.query")
        .shows("About", "[id=input.scheduleId].input.keyword")
        .shows("About", "[id=input.scheduleId].input.domain")
        .shows("About", "[id=input.scheduleId].input.target")
        .shows("About", "[id=input.scheduleId].input.url")
        .shows("About", "[id=input.scheduleId].input.prompt")
        .shows("About", "[id=input.scheduleId].input.question")
}

/// The pack a change is about, with its checks.
fn of_pack(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("preview_research_pack"))
        .shows("Pack", "name")
        .shows("Checks", "checks[].name")
}

fn note(name: &'static str, description: &str, hints: ToolHints) -> ToolNote {
    ToolNote::new(ToolName::from_static(name))
        .description(description)
        .hints(hints)
        .rename(Member::path("id"), "projectId")
}

fn reads(name: &'static str, description: &str) -> ToolNote {
    note(name, description, ToolHints::reads())
}

pub(crate) fn run_research() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    note("run_research", "Queue a research operation. External suppliers can incur usage charges. Reuse a request key for the same action.", hints)
        .rename(Member::header("Idempotency-Key"), "requestKey")
        .differs("requestKey", KEY)
        .differs("providerId", NAMES)
        .differs("capability", NAMES)
        .priced_by(PRICE)
}

pub(crate) fn price_research() -> ToolNote {
    ToolNote::new(PRICE)
        .no_outside_text()
        .description("Read what one research run would use before it is queued: whether it counts against the month, the supplier calls it plans, and what earlier runs of the same series cost. Nothing is stored and no supplier is called.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn list_runs() -> ToolNote {
    reads("list_runs", "List observations collected for a project.")
        .differs("limit", PAGES)
        .differs("offset", PAGES)
        .differs("series", SERIES)
        .differs("status", FILTERS)
        .differs("provider", FILTERS)
}

pub(crate) fn get_run() -> ToolNote {
    reads(
        "get_run",
        "Inspect run status, observations, citations and recommendations.",
    )
    .rename(Member::path("runId"), "runId")
}

pub(crate) fn compare_runs() -> ToolNote {
    reads(
        "compare_runs",
        "Compare two completed samples of the same research series.",
    )
    .rename(Member::path("runId"), "runId")
    .rename(Member::path("baselineId"), "baselineId")
}

pub(crate) fn get_dashboard() -> ToolNote {
    reads(
        "get_dashboard",
        "Read rank, citation and mention coverage for the project window, and the authority of the project site from its latest backlink measurement (the supplier's domain rank with its scale, and referring domains).",
    )
    .default("days", 30)
    .differs("days", PERIOD)
}

pub(crate) fn compare_answer_cohorts() -> ToolNote {
    reads(
        "compare_answer_cohorts",
        "Compare recorded answer mentions and citations in two inclusive UTC date windows. Returns matched prompt and collection contexts, known denominators and evidence.",
    )
    .differs("limit", FIRST_PAGE)
    .differs("offset", FIRST_PAGE)
    .differs("evidenceLimit", FIRST_EVIDENCE)
    .differs("evidenceOffset", FIRST_EVIDENCE)
}

pub(crate) fn create_brief() -> ToolNote {
    note(
        "create_brief",
        "Save an evidence-linked brief from a completed run.",
        ToolHints::writes().destructive(false),
    )
    .changes(of_run("Makes a brief from this run."))
}

pub(crate) fn list_briefs() -> ToolNote {
    reads(
        "list_briefs",
        "Retrieve project briefs for planning and handoff.",
    )
    .differs("limit", PAGES)
    .differs("offset", PAGES)
}

pub(crate) fn estimate_research() -> ToolNote {
    let hints = ToolHints::writes()
        .destructive(false)
        .idempotent(false)
        .open_world(false);
    note(
        "estimate_research",
        "Save a project estimate of the planned supplier usage and any known historical cost. Estimating does not contact a supplier.",
        hints,
    )
    .no_outside_text()
    .differs("providerId", NAMES)
    .differs("capability", NAMES)
}

pub(crate) fn list_estimates() -> ToolNote {
    reads(
        "list_estimates",
        "Read saved cost estimates for the project, newest first.",
    )
    .no_outside_text()
    .default("limit", 50)
    .default("offset", 0)
    .differs("limit", FIRST_PAGE)
    .differs("offset", FIRST_PAGE)
}

/// A change that keeps something and calls nobody.
fn keeps() -> ToolHints {
    ToolHints::writes()
        .destructive(false)
        .idempotent(false)
        .open_world(false)
}

pub(crate) fn create_schedule() -> ToolNote {
    note(
        "create_schedule",
        "Repeat a research operation every intervalMinutes (15 to 525600). With whole days, at.time (such as 08:00) runs it at that time in the project's time zone; with whole weeks, at.weekday picks the day. Each scheduled run uses the provider like run_research and can incur usage charges.",
        keeps(),
    )
        .undone_by(
            Undo::by(ToolName::from_static("update_schedule"))
                .answer("scheduleId", "id")
                .fixed("enabled", false),
        )
    .no_outside_text()
    .rename(Member::header("Idempotency-Key"), "requestKey")
    .differs("requestKey", SCHEDULE_KEY)
    .differs("at", SCHEDULE_TIME)
}

pub(crate) fn list_schedules() -> ToolNote {
    reads(
        "list_schedules",
        "List recurring measurements, newest first, with their interval, next run and enabled state.",
    )
    .default("limit", 50)
    .default("offset", 0)
    .differs("limit", FIRST_PAGE)
    .differs("offset", FIRST_PAGE)
}

pub(crate) fn update_schedule() -> ToolNote {
    note(
        "update_schedule",
        "Pause or resume a recurring measurement.",
        keeps().idempotent(true),
    )
    .changes(of_schedule("Turns this schedule on or off."))
    .rename(Member::path("scheduleId"), "scheduleId")
}

pub(crate) fn list_actions() -> ToolNote {
    reads(
        "list_actions",
        "Read prioritized evidence-based recommendations and their status.",
    )
    .differs("limit", PAGES)
    .differs("offset", PAGES)
}

pub(crate) fn update_action() -> ToolNote {
    note(
        "update_action",
        "Record a decision on a recommended action: status, priority, owner or external reference. Marking it verified needs a later completed run with the same measurement settings, given as verificationRunId. A null value clears owner, externalRef or verificationRunId.",
        keeps().idempotent(true),
    )
    .changes(of_task("Changes this task."))
    .rename(Member::path("actionId"), "actionId")
}

pub(crate) fn save_watch() -> ToolNote {
    note(
        "save_watch",
        "Save a keyword, buyer question, page, domain or custom check to the Watchlist so it can be run or scheduled again.",
        keeps(),
    )
    .trim(&["name"])
}

pub(crate) fn list_watchlist() -> ToolNote {
    reads("list_watchlist", "Read saved keywords and buyer questions.")
        .differs("limit", PAGES)
        .differs("offset", PAGES)
}

pub(crate) fn run_watch() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    note("run_watch", "Queue a saved Watchlist check now. External suppliers can incur usage charges. Reuse a request key for the same action.", hints)
        .changes(of_watch("Runs this watch now."))
        .rename(Member::path("itemId"), "itemId")
        .rename(Member::header("Idempotency-Key"), "requestKey")
        .differs("requestKey", KEY)
        .body(ToolBody::EmptyObject)
}

pub(crate) fn schedule_watch() -> ToolNote {
    note(
        "schedule_watch",
        "Repeat a saved Watchlist check every intervalMinutes (15 to 525600). With whole days, at.time (such as 08:00) runs it at that time in the project's time zone; with whole weeks, at.weekday picks the day. Each scheduled run can incur usage charges.",
        keeps(),
    )
        .undone_by(
            Undo::by(ToolName::from_static("update_schedule"))
                .answer("scheduleId", "id")
                .fixed("enabled", false),
        )
    .changes(of_watch("Runs this watch on a schedule."))
    .rename(Member::path("itemId"), "itemId")
    .rename(Member::header("Idempotency-Key"), "requestKey")
    .differs("requestKey", SCHEDULE_KEY)
    .differs("at", SCHEDULE_TIME)
}

pub(crate) fn prepare_keyword_rank_watch() -> ToolNote {
    note(
        "prepare_keyword_rank_watch",
        "Read a stored keyword and the compatible rank providers and devices available for its location.",
        ToolHints::reads().open_world(false),
    )
    .rename(Member::path("runId"), "runId")
    .rename(Member::path("index"), "observationIndex")
    .differs("observationIndex", PLACE)
}

pub(crate) fn save_keyword_rank_watch() -> ToolNote {
    note(
        "save_keyword_rank_watch",
        "Save the chosen rank watch from its original observation. Running or scheduling a check is a separate action.",
        keeps().idempotent(true),
    )
    .changes(of_keyword("Watches the position of this keyword."))
    .rename(Member::path("runId"), "runId")
    .rename(Member::path("index"), "observationIndex")
    .differs("observationIndex", PLACE)
}

pub(crate) fn list_research_packs() -> ToolNote {
    reads(
        "list_research_packs",
        "List industry and locale research packs for a project.",
    )
}

pub(crate) fn preview_research_pack() -> ToolNote {
    reads(
        "preview_research_pack",
        "Inspect exact watch checks and provider readiness.",
    )
    .rename(Member::path("packId"), "packId")
}

pub(crate) fn apply_research_pack() -> ToolNote {
    let hints = ToolHints {
        read_only: None,
        ..keeps().idempotent(true)
    };
    note(
        "apply_research_pack",
        "Save missing checks to the Watchlist. Consumes zero supplier calls.",
        hints,
    )
    .changes(of_pack("Adds the checks of this pack to the project."))
    .rename(Member::path("packId"), "packId")
}
