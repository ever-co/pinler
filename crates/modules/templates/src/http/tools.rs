// SPDX-License-Identifier: Apache-2.0
//! The tools agents get of the operations.

use ever_pinler_core::name::ToolName;
use ever_pinler_plugin_api::decision::Decision;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use ever_pinler_plugin_api::undo::Undo;

fn tool(name: &'static str) -> ToolNote {
    ToolNote::new(ToolName::from_static(name)).rename(Member::path("id"), "projectId")
}

/// A change inside Pinler. Nothing is sent to anybody.
fn changes() -> ToolHints {
    ToolHints::writes().destructive(false).open_world(false)
}

/// What a call says to a person about the template it changes.
fn of_template(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("get_template"))
        .shows("Template", "name")
}

/// What a call says to a person about the templates it moves, by the name of each.
fn of_templates(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("list_templates"))
        .shows("Templates", "templates[id=input.templates].name")
}

/// Brings back the words that a call replaced, as long as it kept them as a version.
fn words_kept() -> Undo {
    Undo::by(ToolName::from_static("reuse_template_version"))
        .answer("templateId", "templateId")
        .answer("versionId", "keptVersionId")
        .answer("revision", "revision")
}

/// Moves back only the templates that the call moved.
fn moved_back_by(tool: &'static str) -> Undo {
    Undo::by(ToolName::from_static(tool)).answer("templates", "changed")
}

pub(super) fn list() -> ToolNote {
    tool("list_templates")
        .description("List the texts a project sends again and again, the last changed first: name, what each is for, its languages, and whether a person approved it. The words themselves are not in the list.")
        .hints(ToolHints::reads())
}

pub(super) fn get() -> ToolNote {
    tool("get_template")
        .description("Read one template: its name, goal and languages, and where the text of each language stands.")
        .hints(ToolHints::reads())
}

pub(super) fn create() -> ToolNote {
    tool("create_template")
        .changes(Decision::new("Makes a new template.").shows("Name", "input.name"))
        .undone_by(
            Undo::by(ToolName::from_static("delete_template"))
                .answer("templateId", "id")
                .fixed("asMade", true),
        )
        .description("Make an empty template for an e-mail to many, a step of a series or a letter. Its text is a draft until a person approves a version of it.")
        .hints(changes().idempotent(false))
}

pub(super) fn update() -> ToolNote {
    tool("update_template")
        .changes(of_template("Changes this template.").shows("New name", "input.name"))
        .description("Rename a template, or change its description, goal or main language. Send the revision you read.")
        .hints(changes().idempotent(false))
}

pub(super) fn delete() -> ToolNote {
    tool("delete_template")
        .changes(of_template("Deletes this template with its drafts."))
        .description("Delete a template with its drafts for good. One that was approved or sent stays: archive it instead. With asMade it goes only when nobody changed it or wrote in it since it was made.")
        .hints(changes().destructive(true).idempotent(true))
}

pub(super) fn copy() -> ToolNote {
    tool("copy_template")
        .changes(
            of_template("Makes a copy of this template.").shows("Name of the copy", "input.name"),
        )
        .undone_by(
            Undo::by(ToolName::from_static("delete_template"))
                .answer("templateId", "id")
                .fixed("asMade", true),
        )
        .description(
            "Copy a template in this project as a new draft. An approval does not come along.",
        )
        .hints(changes().idempotent(false))
}

pub(super) fn copy_from() -> ToolNote {
    tool("copy_templates_from_project")
        .description("Copy up to 100 templates of another project of the same workspace into this one, as new drafts. Approvals do not come along. A name that is taken here gets a number.")
        .hints(changes().idempotent(false))
}

pub(super) fn archive() -> ToolNote {
    tool("archive_templates")
        .changes(of_templates("Takes these templates out of the list. They can be brought back."))
        .undone_by(moved_back_by("restore_templates"))
        .description("Take up to 100 templates out of the list. Nothing is lost, and they can be brought back. The answer says in changed which ones this call archived.")
        .hints(changes().idempotent(true))
}

pub(super) fn restore() -> ToolNote {
    tool("restore_templates")
        .changes(of_templates("Brings these templates back into the list."))
        .undone_by(moved_back_by("archive_templates"))
        .description("Bring up to 100 archived templates back into the list. The answer says in changed which ones came back with this call.")
        .hints(changes().idempotent(true))
}

pub(super) fn fields() -> ToolNote {
    tool("list_template_fields")
        .description("List the fields a text may name, such as contact.first_name, each with an example and whether it can be empty. A field that can be empty needs another text for the people without a value.")
        .no_outside_text()
        .hints(ToolHints::reads())
}

pub(super) fn get_text() -> ToolNote {
    tool("get_template_text")
        .description("Read the draft of a template in one language: subject, preview and blocks, with the revision a save needs.")
        .hints(ToolHints::reads())
}

pub(super) fn save_text() -> ToolNote {
    tool("save_template_text")
        .changes(of_template("Writes these words into the draft of this template.").shows("Language", "input.language").shows("Subject", "input.words.subject[].text"))
        .undone_by(words_kept())
        .description("Save the draft of a template in one language, whole. Send the revision you read, or 0 for a new language. What is approved stays in use until a person approves a version of the new words. With keepOther the words that were there become a version, and the answer names it in keptVersionId.")
        .hints(changes().idempotent(false))
}

pub(super) fn discard_text() -> ToolNote {
    tool("discard_template_text")
        .changes(of_template("Discards the draft of this template in one language.").shows("Language", "input.language"))
        .description("Discard the draft of a template in one language. Where a version is in use, the draft says again what that version says. Otherwise the template loses the language.")
        .hints(changes().destructive(true).idempotent(false))
}

pub(super) fn save_version() -> ToolNote {
    tool("save_template_version")
        .changes(of_template("Saves the drafts of this template as versions and asks a person to approve them.").shows("Languages", "input.languages[]"))
        .undone_by(
            Undo::by(ToolName::from_static("stop_asking_for_template_approval"))
                .answer("templateId", "templateId")
                .answer("versions", "asked"),
        )
        .description("Save the drafts of a template as versions, which never change, and ask a person to approve them. The same words give the version there is already. A draft with gaps is refused with each place. The answer says in asked which versions wait for approval since this call.")
        .hints(changes().idempotent(true))
}

pub(super) fn stop_asking() -> ToolNote {
    tool("stop_asking_for_template_approval")
        .changes(of_template("Asks nobody any more to approve these versions of this template."))
        .description("Ask no more for approval of versions that wait, such as those that save_template_version named in asked. They stay in the history, and what is in use stays in use. To ask again, save the text as a version once more.")
        .hints(changes().idempotent(false))
}

pub(super) fn room() -> ToolNote {
    ToolNote::new(ToolName::from_static("read_template_room"))
        .no_outside_text()
        .description("Read how much room the texts of all templates and their saved versions take in this workspace, how much it may keep, and how many old versions can go because nobody approved them and their text has a newer one.")
        .hints(ToolHints::reads())
}

pub(super) fn remove_old_versions() -> ToolNote {
    ToolNote::new(ToolName::from_static("remove_old_template_versions"))
        .changes(
            Decision::new("Removes old saved versions that nobody approved, in all projects of the workspace, for good.")
                .shows("Old versions", "input.versions"),
        )
        .description("Remove the old versions of all templates in this workspace for good, to make room. The newest version of each text stays, and so does each that was ever approved or that waits for approval. Send the number of old versions that read_template_room gave.")
        .hints(changes().destructive(true).idempotent(false))
}

pub(super) fn list_versions() -> ToolNote {
    tool("list_template_versions")
        .description("List the saved versions of a template, the newest first: language, number, whether it is in use, and who approved it.")
        .hints(ToolHints::reads())
}

pub(super) fn get_version() -> ToolNote {
    tool("get_template_version")
        .description("Read a saved version of a template with its words.")
        .hints(ToolHints::reads())
}

pub(super) fn compare_versions() -> ToolNote {
    tool("compare_template_versions")
        .description("Compare a version of a template with an older one of the same language, word by word. Without another version it is compared with the one in use.")
        .hints(ToolHints::reads())
}

pub(super) fn reuse_version() -> ToolNote {
    tool("reuse_template_version")
        .changes(of_an_older_version())
        .undone_by(words_kept())
        .description("Write the words of an older version into the draft again. The words the draft has now are saved as a version first, which the answer names in keptVersionId. Send the revision of the draft.")
        .hints(changes().idempotent(false))
}

fn of_an_older_version() -> Decision {
    Decision::new("Writes the words of this version into the draft again.")
        .read_by(ToolName::from_static("get_template_version"))
        .shows("Subject", "words.subject[].text")
        .shows("Language", "version.language")
        .shows("Version", "version.number")
}

pub(super) fn read_for_approval() -> ToolNote {
    tool("read_template_for_approval")
        .description("Read what waits for approval in a template: the version of each language that somebody saved to have it approved, its words, and what is different from the one in use. It also says in takenBack where somebody took an approval back. A person approves it.")
        .hints(ToolHints::reads())
}

pub(super) fn approve() -> ToolNote {
    tool("approve_template")
        .description("Approve the versions of a template that a person read, with the fingerprint that came with them. Only a person does this. Nothing is sent.")
        .hints(changes().idempotent(false))
        .a_person_decides(of_texts())
}

/// The chat shows values, and a text of blocks is none. So this shows the list itself: the chat then refuses the step and
/// leads to the page, where the person reads every text in full.
fn of_texts() -> Decision {
    Decision::new("Approves these texts. Approving sends nothing.").shows("Texts", "input.versions")
}

pub(super) fn withdraw() -> ToolNote {
    tool("withdraw_template_approval")
        .description("Stop using an approved version of a template. Only a person does this. The version stays in the history, and nothing is sent with it any more. Nobody is asked for a new approval until somebody saves the text as a version again. The same words will do.")
        .hints(changes().idempotent(false))
        .a_person_decides(of_a_version())
}

fn of_a_version() -> Decision {
    Decision::new("Takes the approval of this version back. Nothing is sent with it any more. Nobody is asked for a new one until somebody saves the text as a version again.")
        .read_by(ToolName::from_static("get_template_version"))
        .shows("Subject", "words.subject[].text")
        .shows("Language", "version.language")
        .shows("Version", "version.number")
        .shows("Approved by", "version.approval.by.name")
}

pub(super) fn try_links() -> ToolNote {
    tool("try_template_links")
        .changes(of_template("Opens the pages that this template leads to.").shows("Language", "input.language"))
        .description("Open the pages that the text of a template leads to, in the background, to see whether they are there. A link that comes with each message, or that may do something when it is opened, such as leaving a list, is never opened. Read check_template_text a moment later for the answers. A link that waits says until when.")
        .hints(changes().idempotent(true).open_world(true))
}

pub(super) fn check_text() -> ToolNote {
    tool("check_template_text")
        .description("Check the draft of a template, or words that are not saved yet, by the rules: what is missing or left over, links that lead nowhere, and advice on length and tone. Some findings hold the approval. It costs nothing and changes nothing.")
        .hints(ToolHints::reads())
}
