// SPDX-License-Identifier: Apache-2.0
//! What came of an erase, for a person to look at: the companies that went as well, and what may still carry the name, an
//! address or a login of whoever is gone. No machine can tell whether a company is called after them or somebody else, so
//! what stays is not changed by itself.

use ever_pinler_core::id::ContactId;
use ever_pinler_core::name::DeclName;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::companies::CompanyId;

/// The most entries of each list an erase answers.
pub const MAX_STILL_NAMED: usize = 100;

/// What came of an erase. For somebody who was gone already and for somebody whom the project never knew it is the same
/// empty answer, so it never says that another project knows them.
///
/// It may carry the name of a person. It is for the page of the owner who erased them, and never stands in an event, a log,
/// an error or a job.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct Erased {
    /// Whether anybody was there. A page that says that somebody was erased asks this first.
    #[serde(default)]
    pub was_there: bool,
    /// The companies that went with the person, because nobody else belonged to them, at most [`MAX_STILL_NAMED`].
    #[serde(default)]
    pub gone: Vec<GoneCompany>,
    /// The companies that still carry the name and belong to others as well, at most [`MAX_STILL_NAMED`].
    #[serde(default)]
    pub still_named: Vec<StillNamed>,
    /// The notes that still carry the name, an address or a login.
    #[serde(default)]
    pub notes: StillNoted,
    /// On how many pages of others the line "introduced by" said exactly the name, an address or a login, and is empty now.
    #[serde(default)]
    pub introduced: u32,
    /// The people whose line "introduced by" still holds one of those among other words, at most [`MAX_STILL_NAMED`].
    #[serde(default)]
    pub still_introduced: Vec<StillIntroduced>,
    /// What came along with others from a form or a file, or stands in a field of the project's own, and still carries the
    /// name, an address or a login.
    #[serde(default)]
    pub told: StillTold,
}

/// A company that went with the person. It is not there any more, so its id would lead nowhere.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GoneCompany {
    /// The project that knew it.
    pub project: ProjectId,
    /// Its name, or its site when it had none.
    pub name: String,
}

/// A company that still carries the name of somebody who was erased.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StillNamed {
    /// The project that knows the company.
    pub project: ProjectId,
    /// The company.
    pub company: CompanyId,
    /// What carries the name: the name of the company, or its site when it has none.
    pub carries: String,
}

/// Somebody whose page still says that a person who was erased introduced them. The words stay in the project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StillIntroduced {
    /// The project that knows them.
    pub project: ProjectId,
    /// Whose page it is.
    pub contact: ContactId,
}

/// Places at others that still carry the name, an address or a login of somebody who was erased.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct StillTold {
    /// How many there are. A field counts once for a person, also when only its value of before carries it.
    pub number: u32,
    /// Where the first ones are, at most [`MAX_STILL_NAMED`].
    #[serde(default)]
    pub first: Vec<ToldBy>,
}

/// One such place. What it says stays in the project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ToldBy {
    /// The project that knows them.
    pub project: ProjectId,
    /// Whose page it is.
    pub contact: ContactId,
    /// The field of the project's own. Left out for the note that came along with them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<DeclName>,
}

/// Notes that still carry the name, an address or a login of somebody who was erased.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct StillNoted {
    /// How many there are.
    pub number: u32,
    /// Where the first ones are, at most [`MAX_STILL_NAMED`].
    #[serde(default)]
    pub first: Vec<NotedAbout>,
}

/// The place of a note. What it says stays in the project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NotedAbout {
    /// The project.
    pub project: ProjectId,
    /// The note.
    pub note: Uuid,
    /// Whom or what it is about.
    pub about: About,
}

/// Whom or what a note is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum About {
    /// Another person.
    Contact(ContactId),
    /// A company.
    Company(CompanyId),
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const PROJECT: Uuid = Uuid::from_u128(1);
    const COMPANY: Uuid = Uuid::from_u128(2);
    const NOTE: Uuid = Uuid::from_u128(3);
    const CONTACT: Uuid = Uuid::from_u128(4);

    #[test]
    fn an_erase_names_what_a_person_has_to_look_at() {
        let nothing: Erased = serde_json::from_value(json!({})).expect("nothing is left");
        assert_eq!(nothing, Erased::default());
        let left = Erased {
            was_there: true,
            gone: vec![GoneCompany {
                project: ProjectId(PROJECT),
                name: "ada.example.com".to_owned(),
            }],
            still_named: vec![StillNamed {
                project: ProjectId(PROJECT),
                company: CompanyId(COMPANY),
                carries: "Ada Example Ltd".to_owned(),
            }],
            notes: StillNoted {
                number: 1,
                first: vec![NotedAbout {
                    project: ProjectId(PROJECT),
                    note: NOTE,
                    about: About::Company(CompanyId(COMPANY)),
                }],
            },
            introduced: 2,
            still_introduced: vec![StillIntroduced {
                project: ProjectId(PROJECT),
                contact: ContactId(CONTACT),
            }],
            told: StillTold {
                number: 3,
                first: [None, Some(DeclName::from_static("people.own-met-at"))]
                    .map(|field| ToldBy {
                        project: ProjectId(PROJECT),
                        contact: ContactId(CONTACT),
                        field,
                    })
                    .to_vec(),
            },
        };
        let written = json!({
            "was_there": true,
            "gone": [{ "project": PROJECT, "name": "ada.example.com" }],
            "still_named": [{ "project": PROJECT, "company": COMPANY, "carries": "Ada Example Ltd" }],
            "notes": {
                "number": 1,
                "first": [{ "project": PROJECT, "note": NOTE, "about": { "company": COMPANY } }],
            },
            "introduced": 2,
            "still_introduced": [{ "project": PROJECT, "contact": CONTACT }],
            "told": {
                "number": 3,
                "first": [
                    { "project": PROJECT, "contact": CONTACT },
                    { "project": PROJECT, "contact": CONTACT, "field": "people.own-met-at" },
                ],
            },
        });
        assert_eq!(serde_json::to_value(&left).expect("JSON"), written);
        let read: Erased = serde_json::from_value(written).expect("the same");
        assert_eq!(read, left);
    }
}
