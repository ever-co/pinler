// SPDX-License-Identifier: Apache-2.0
//! The record a change is about, as a person sees it when a tool that runs at once has to wait for them: its reading
//! tool, and the values that name it. The values of the call are shown with it.

use ever_pinler_core::name::ToolName;
use ever_pinler_plugin_api::decision::Decision;

/// The companies that become one.
pub(super) fn merged(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("list_visibility_companies"))
        .shows("Stays", "[id=input.into].name")
        .shows("Becomes part of it", "[id=input.merged].name")
}

/// A company whose mentions are counted.
pub(super) fn company(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("list_visibility_companies"))
        .shows("Company", "[id=input.companyId].name")
}

/// Whose a cited domain is from now on.
pub(super) fn owner(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("list_visibility_companies"))
        .shows("Belongs to", "[id=input.companyId].name")
}

/// The people a comment asks for.
pub(super) fn asked_for(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("list_visibility_comments"))
        .shows("Acts on it", "members[id=input.assigneeId].name")
        .shows("Asks", "members[id=input.mentions].name")
}

/// A comment.
pub(super) fn comment(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("list_visibility_comments"))
        .shows("Comment", "comments[id=input.commentId].body")
}

/// A comment that changes, with who acts on it from then on.
pub(super) fn comment_changed(words: &str) -> Decision {
    comment(words).shows("Acts on it", "members[id=input.assigneeId].name")
}

/// A company that is saved again. A new one has no id yet.
pub(super) fn company_saved(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("list_visibility_companies"))
        .shows("Name until now", "[id=input.id].name")
}

/// A persona that is saved again. A new one has no id yet.
pub(super) fn persona_saved(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("list_personas"))
        .shows("Name until now", "personas[id=input.id].name")
}

/// The persona new questions are asked as, when the call names one.
pub(super) fn asked_as(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("list_personas"))
        .shows("Asked as", "personas[id=input.personaId].name")
}

/// A question the answer engines are asked.
pub(super) fn prompt(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("list_visibility_prompts"))
        .shows("Question", "prompts[id=input.promptId].text")
}

/// A question that changes, with the one it belongs to from then on.
pub(super) fn prompt_changed(words: &str) -> Decision {
    prompt(words).shows("Belongs to", "prompts[id=input.parentId].text")
}

/// Answers brought over from another place.
pub(super) fn import(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("list_visibility_imports"))
        .shows("From", "imports[id=input.importId].plugin")
        .shows("Project there", "imports[id=input.importId].sourceProject")
}
