// SPDX-License-Identifier: Apache-2.0
//! What a module says once about a kind of row.

use ever_pinler_core::name::{AreaId, ModuleId, PermissionName, RecordKind, TurnKind};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::sentence::{MAX_VALUES, places};

/// Where rows of a kind stand in the list. The order of the members is the order of the groups.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum OrderGroup {
    /// 1: a person wrote and waits for an answer.
    PersonWaits,
    /// 2: something has a time.
    HasTime,
    /// 3: something stopped.
    Stopped,
    /// 4: something to read or to do by hand.
    ByHand,
    /// 5: advice.
    Advice,
}

/// The place in an address where the id of the record stands.
const RECORD: &str = "{record}";

/// A kind of row: one decision with one button.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TurnForm {
    /// Its name, which starts with the id of its module, such as `submissions.needs-you`.
    pub kind: TurnKind,
    /// The kind of record the decision is about.
    pub record: RecordKind,
    /// What a person reads, with up to [`MAX_VALUES`] places, such as `{name} asks: {question}`.
    pub sentence: String,
    /// The words on the button.
    pub button: String,
    /// The page the button opens, below the address of the project. `{record}` stands for the id of the record.
    pub address: String,
    /// Whether its sentence names a person outside the workspace. Each row then says in
    /// [`contact`](crate::OpenTurn::contact) who that is, so that it goes when they are erased, and one that does not is
    /// refused. A row about somebody who is no contact names nobody, so its kind has a sentence without a name.
    pub names_a_person: bool,
    /// Where it stands in the list.
    pub group: OrderGroup,
    /// The permission of somebody who may decide it. Nobody else sees the row.
    pub permission: PermissionName,
    /// Whether a person may put it off to another day.
    pub may_wait: bool,
    /// The area of the menu it belongs to, which gives "4 more in Submissions". Rows of an area whose part is off are not
    /// shown.
    pub area: AreaId,
}

impl TurnForm {
    /// The page its button opens for this record, below the address of the project.
    #[must_use]
    pub fn address_of(&self, record: Uuid) -> String {
        self.address.replace(RECORD, &record.to_string())
    }

    /// What does not fit together in it, one line each, for the start to refuse. `module` declares it.
    #[must_use]
    pub fn problems(&self, module: &ModuleId) -> Vec<String> {
        let mut problems = Vec::new();
        if self.kind.module() != module.as_str() {
            problems.push("starts with the id of another module".to_owned());
        }
        match places(&self.sentence) {
            Ok(places) if places.len() > MAX_VALUES => {
                problems.push(format!("has {} places, at most {MAX_VALUES}", places.len()));
            }
            Ok(_) => {}
            Err(problem) => problems.push(problem),
        }
        if self.sentence.trim().is_empty() || self.button.trim().is_empty() {
            problems.push("has no sentence or no button".to_owned());
        }
        if !self.address.starts_with('/') || self.address.replace(RECORD, "").contains(['{', '}']) {
            problems.push("has an address that is no page below the project".to_owned());
        }
        let kind = &self.kind;
        problems
            .into_iter()
            .map(|problem| format!("turn {kind} {problem}"))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form() -> TurnForm {
        TurnForm {
            kind: TurnKind::from_static("notes.question"),
            record: RecordKind::from_static("note"),
            sentence: "{name} asks: {question}".to_owned(),
            button: "Answer".to_owned(),
            address: "/notes/{record}".to_owned(),
            names_a_person: true,
            group: OrderGroup::PersonWaits,
            permission: PermissionName::from_static("notes.write"),
            may_wait: true,
            area: AreaId::from_static("notes"),
        }
    }

    #[test]
    fn a_sound_form_opens_the_page_of_its_record() {
        let form = form();
        assert_eq!(
            form.problems(&ModuleId::from_static("notes")),
            [] as [String; 0]
        );
        let page = format!("/notes/{}", Uuid::nil());
        assert_eq!(form.address_of(Uuid::nil()), page);
        let groups = [
            OrderGroup::PersonWaits,
            OrderGroup::HasTime,
            OrderGroup::Stopped,
            OrderGroup::ByHand,
            OrderGroup::Advice,
        ];
        assert!(groups.is_sorted(), "the groups in the order of the list");
    }

    #[test]
    fn a_form_that_contradicts_itself_is_named() {
        let wrong = TurnForm {
            sentence: "{a} {b} {c} {d} {e}".to_owned(),
            button: " ".to_owned(),
            address: "notes/{note}".to_owned(),
            ..form()
        };
        let expected = [
            "turn notes.question starts with the id of another module",
            "turn notes.question has 5 places, at most 4",
            "turn notes.question has no sentence or no button",
            "turn notes.question has an address that is no page below the project",
        ];
        assert_eq!(wrong.problems(&ModuleId::from_static("other")), expected);
        let open = TurnForm {
            sentence: "{name asks".to_owned(),
            ..form()
        };
        let expected = ["turn notes.question has a place that never ends"];
        assert_eq!(open.problems(&ModuleId::from_static("notes")), expected);
    }
}
