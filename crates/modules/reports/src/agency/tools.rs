// SPDX-License-Identifier: Apache-2.0
//! The tools agents get of the agency reports. The shared report has none: its reader has a link and no workspace.

use ever_pinler_core::name::ToolName;
use ever_pinler_plugin_api::decision::Decision;
use ever_pinler_plugin_api::tool::{
    InputRule, InputRuleKind, Member, ToolBody, ToolHints, ToolNote,
};
use ever_pinler_plugin_api::undo::Undo;

use crate::agents::FIRST_PAGE;

/// Why a code stands in the schema as a value that is only sent.
const ONLY_SENT: &str = "The operation says of the code that it is sent and never answered; an agent sends it as before.";

/// A tool of a project, with the name the project has in every tool.
fn note(name: ToolName, description: &str) -> ToolNote {
    ToolNote::new(name)
        .description(description)
        .rename(Member::path("id"), "projectId")
}

fn paged(note: ToolNote) -> ToolNote {
    note.hints(ToolHints::reads())
        .default("limit", 50)
        .default("offset", 0)
        .differs("limit", FIRST_PAGE)
        .differs("offset", FIRST_PAGE)
}

/// It makes something new with each call, for a workspace of this installation.
fn makes(note: ToolNote) -> ToolNote {
    note.hints(
        ToolHints::writes()
            .destructive(false)
            .idempotent(false)
            .open_world(false),
    )
}

/// It ends something, and a second time changes nothing.
fn ends(note: ToolNote) -> ToolNote {
    note.hints(
        ToolHints::writes()
            .destructive(true)
            .idempotent(true)
            .open_world(false),
    )
}

/// The report a change is about, as a person sees it when the call has to wait.
fn of_report(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("get_agency_coverage"))
        .shows("Report", "title")
}

pub(crate) fn list_reports() -> ToolNote {
    paged(note(
        ToolName::from_static("list_agency_reports"),
        "List agency reports managed by an authorized project.",
    ))
    .no_outside_text()
}

pub(crate) fn get_coverage() -> ToolNote {
    paged(note(
        ToolName::from_static("get_agency_coverage"),
        "Read approved aggregate citation counts and source labels from an agency report.",
    ))
}

pub(crate) fn create_report() -> ToolNote {
    makes(note(
        ToolName::from_static("create_agency_report"),
        "Create an agency report that combines aggregate answer citation coverage approved by other projects.",
    ))
    .no_outside_text()
    .trim(&["title"])
}

pub(crate) fn issue_invitation() -> ToolNote {
    makes(note(
        ToolName::from_static("issue_agency_invitation"),
        "Issue an invitation code, valid for 7 days, that another project uses to approve sharing with this report. It replaces the previous code. Give it only to that project owner.",
    ))
    .undone_by(Undo::by(ToolName::from_static("revoke_agency_invitation")))
    .no_outside_text()
    .changes(of_report("Makes a new invitation code for this agency report, valid for 7 days. An earlier code stops working."))
    .body(ToolBody::EmptyObject)
}

pub(crate) fn revoke_invitation() -> ToolNote {
    ends(note(
        ToolName::from_static("revoke_agency_invitation"),
        "Stop accepting the current invitation code. Approvals already given stay in place.",
    ))
    .no_outside_text()
    .changes(of_report(
        "Ends the invitation code of this agency report. Approvals already given stay.",
    ))
}

pub(crate) fn list_sources() -> ToolNote {
    paged(note(
        ToolName::from_static("list_agency_sources"),
        "List the projects that approved sharing with this agency report, with their labels and approval identifiers.",
    ))
}

pub(crate) fn issue_share() -> ToolNote {
    let decision = Decision::new("Makes a link to the agency report. Whoever holds it reads the counts of the chosen sources for a week, or for the hours below, and an earlier link stops working.")
        .read_by(ToolName::from_static("get_agency_coverage"))
        .shows("Report", "title")
        .shows("Approvals", "input.approvalIds[]")
        .shows("Hours", "input.hours");
    makes(note(
        ToolName::from_static("issue_agency_share"),
        "Issue a read-only share token showing aggregate coverage from the selected approvals. It expires after hours (default 168, at most 720) and replaces the previous token. Give it only to the intended reader. A program with a key is always refused: the person then makes the link in Pinler.",
    ))
    .rule(InputRule {
        rule: InputRuleKind::UniqueItems,
        input: "approvalIds".to_owned(),
        sentence: "Give each approval id once.".to_owned(),
    })
    .differs(
        "approvalIds",
        "The schema says now that each id is given once; the tool refused one given twice before as well.",
    )
    .differs(
        "hours",
        "The default of 168 hours stands in the schema now; without hours the link lasts a week as before.",
    )
    .undone_by(Undo::by(ToolName::from_static("revoke_agency_share")))
    .no_outside_text()
    .a_person_decides(decision)
}

pub(crate) fn revoke_share() -> ToolNote {
    ends(note(
        ToolName::from_static("revoke_agency_share"),
        "Revoke the current share token immediately.",
    ))
    .no_outside_text()
    .changes(of_report("Ends the link to this agency report at once."))
}

pub(crate) fn preview_invitation() -> ToolNote {
    note(
        ToolName::from_static("preview_agency_invitation"),
        "From the project asked to share, read which agency report an invitation code belongs to and which dataset it would share. Nothing is approved.",
    )
    .hints(ToolHints::reads())
    .differs("token", ONLY_SENT)
}

pub(crate) fn approve_source() -> ToolNote {
    let decision = Decision::new("Shares how the answers of this project cite sources with the report of an agency, as counts alone. The agency and its readers see them under the label below until the approval is withdrawn.")
        .read_by(ToolName::from_static("preview_agency_invitation"))
        .shows("Report", "title")
        .shows("Agency", "ownerDomain")
        .shows("Label", "input.label");
    makes(note(
        ToolName::from_static("approve_agency_source"),
        "Approve sharing this project's aggregate answer citation coverage with the agency report of the invitation, under a label the agency sees. Only aggregate counts are shared, and the approval can be withdrawn. A program with a key is always refused: the person then approves it in Pinler.",
    ))
    .constant(Member::body("dataset"), "answer-citation-evidence")
    .no_outside_text()
    .trim(&["label"])
    .differs("token", ONLY_SENT)
    .a_person_decides(decision)
}

pub(crate) fn list_approvals() -> ToolNote {
    paged(note(
        ToolName::from_static("list_agency_approvals"),
        "List the agency reports this project currently shares with.",
    ))
    .differs(
        "approvalId",
        "Whoever has the id of one approval reads that one, whatever page it is on. The old tool had pages only.",
    )
}

pub(crate) fn withdraw_approval() -> ToolNote {
    let change = Decision::new("Stops sharing this project with this agency report.")
        .read_by(ToolName::from_static("list_agency_approvals"))
        .shows("Report", "[approvalId=input.approvalId].reportTitle")
        .shows("Label", "[approvalId=input.approvalId].label");
    ends(note(
        ToolName::from_static("withdraw_agency_approval"),
        "Stop sharing this project with an agency report.",
    ))
    .no_outside_text()
    .changes(change)
}
