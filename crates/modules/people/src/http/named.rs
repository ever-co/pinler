// SPDX-License-Identifier: Apache-2.0
//! The record a change is about, as a person sees it when a tool that runs at once has to wait for them: its reading
//! tool, and the values that name it. The values of the call are shown with it.

use ever_pinler_core::name::ToolName;
use ever_pinler_plugin_api::decision::Decision;

/// Somebody the project knows. Who has no address is named by the page of a login.
pub(super) fn person(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("get_person"))
        .shows("Person", "person.name")
        .shows("Address", "person.address")
        .shows("Login", "person.logins[].link")
}

/// A company of the project. One without a name is known by its site.
pub(super) fn company(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("get_company"))
        .shows("Company", "company.name")
        .shows("Site", "company.site")
}

/// Two people, or two companies, that look like one. The list finds the pair by its id, of either kind.
pub(super) fn pair(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("list_duplicates"))
        .shows("People", "pairs[id=input.pairId].people[].name")
        .shows("Addresses", "pairs[id=input.pairId].people[].address")
        .shows("Logins", "pairs[id=input.pairId].people[].logins[].link")
        .shows("Companies", "pairs[id=input.pairId].companies[].name")
        .shows("Sites", "pairs[id=input.pairId].companies[].site")
}

/// Two people beside each other, before they are made one.
pub(super) fn both(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("preview_merge"))
        .shows("Stays", "stays.name")
        .shows("Address of the one who stays", "stays.address")
        .shows("Login of the one who stays", "stays.logins[].link")
        .shows("Goes", "goes.name")
        .shows("Address of the one who goes", "goes.address")
        .shows("Login of the one who goes", "goes.logins[].link")
        .shows("Not shown any more", "lost[].value")
}

/// Two people who were made one.
pub(super) fn merge(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("list_merges"))
        .shows("Stayed", "[id=input.mergeId].stays.name")
        .shows(
            "Address of the one who stayed",
            "[id=input.mergeId].stays.address",
        )
        .shows(
            "Login of the one who stayed",
            "[id=input.mergeId].stays.login.link",
        )
        .shows("Went", "[id=input.mergeId].goes.name")
        .shows(
            "Address of the one who went",
            "[id=input.mergeId].goes.address",
        )
        .shows(
            "Login of the one who went",
            "[id=input.mergeId].goes.login.link",
        )
}

/// A tag of the project.
pub(super) fn tag(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("list_people_tags"))
        .shows("Tag", "[id=input.tagId].name")
        .shows("People who have it", "[id=input.tagId].people")
        .shows("Companies that have it", "[id=input.tagId].companies")
}

/// A field the project has of its own.
pub(super) fn field(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("list_people_fields"))
        .shows("Field", "[key=input.field].label")
        .shows("People who have a value in it", "[key=input.field].people")
}
