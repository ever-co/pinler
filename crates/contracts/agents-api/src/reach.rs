// SPDX-License-Identifier: Apache-2.0
//! What an ability can be narrowed to: "only these mailboxes", "only this site".

use std::collections::BTreeSet;

use ever_pinler_core::contract::{Answer, CallError, ContractRef};
use ever_pinler_core::declaration::Declaration;
use ever_pinler_core::name::DeclName;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::ability::WORDS_LENGTH;
use crate::is_line;

/// How many choices a part offers at most.
pub const MAX_CHOICES: usize = 200;

/// The longest id of a choice, in characters.
pub const CHOICE_LENGTH: usize = 200;

/// What a person can choose from to narrow abilities of a part, `agents.reach@1`. Several abilities can share one, such as
/// the mailboxes for reading conversations and for writing drafts.
///
/// The part is asked twice: for the choices while a person picks, and after each answer of a tool for the records that
/// belong to what was picked. An answer that does not come in time counts as "none of them belong".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReachDecl {
    /// Its name, such as `inbox.mailboxes`.
    pub name: DeclName,
    /// What a person reads above the choices, such as "Which mailboxes?".
    pub words: String,
}

/// What the assistants ask about a reach.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ReachAsked {
    /// What can a person choose here? At most [`MAX_CHOICES`].
    Choices {
        /// The project.
        project: ProjectId,
    },
    /// Which of these records belong to what a person chose?
    Belongs {
        /// The project.
        project: ProjectId,
        /// The ids of the choices, never none.
        chosen: Vec<String>,
        /// The records, as the answer of a tool names them.
        records: Vec<String>,
    },
}

/// One thing a person can choose.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReachChoice {
    /// What the tools take, such as the id of a mailbox.
    pub id: String,
    /// What a person reads, such as `support@example.com`.
    pub words: String,
}

/// What the part answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ReachTold {
    /// The choices, in the order a person reads them.
    Choices(Vec<ReachChoice>),
    /// The records that belong, in any order. One that is gone or that nobody knows is left out.
    Belongs(Vec<String>),
}

impl Declaration for ReachDecl {
    const DECLARATION: ContractRef = ContractRef::from_static("agents.reach", 1);
    type Asked = ReachAsked;
    type Answer = ReachTold;

    fn name(&self) -> &DeclName {
        &self.name
    }

    fn problems(&self) -> Vec<String> {
        if is_line(&self.words, WORDS_LENGTH) {
            return Vec::new();
        }
        vec![format!(
            "its words need 1 to {WORDS_LENGTH} characters on one line"
        )]
    }
}

impl ReachAsked {
    /// The choices that were asked for. Too many, one twice or one without an id is a mistake of the part.
    pub fn choices(&self, told: ReachTold) -> Answer<Vec<ReachChoice>> {
        let (Self::Choices { .. }, ReachTold::Choices(choices)) = (self, told) else {
            return Err(wrong_answer("it answers another question"));
        };
        if choices.len() > MAX_CHOICES {
            let log = format!("{} choices, at most {MAX_CHOICES}", choices.len());
            return Err(wrong_answer(log));
        }
        let mut ids = BTreeSet::new();
        for choice in &choices {
            if !is_line(&choice.id, CHOICE_LENGTH) || !ids.insert(choice.id.as_str()) {
                return Err(wrong_answer("a choice without an id, or one twice"));
            }
        }
        Ok(choices)
    }

    /// The records that belong. One that nobody asked about is a mistake of the part, and then none belongs.
    pub fn belonging(&self, told: ReachTold) -> Answer<BTreeSet<String>> {
        let (Self::Belongs { records, .. }, ReachTold::Belongs(belong)) = (self, told) else {
            return Err(wrong_answer("it answers another question"));
        };
        let asked: BTreeSet<&str> = records.iter().map(String::as_str).collect();
        if !belong.iter().all(|record| asked.contains(record.as_str())) {
            return Err(wrong_answer("a record that nobody asked about"));
        }
        Ok(belong.into_iter().collect())
    }
}

fn wrong_answer(log: impl Into<String>) -> CallError {
    CallError::permanent("wrong_answer", log.into())
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use uuid::Uuid;

    use super::*;

    const PROJECT: ProjectId = ProjectId(Uuid::from_u128(1));

    fn choice(id: &str) -> ReachChoice {
        ReachChoice {
            id: id.to_owned(),
            words: format!("{id}@example.com"),
        }
    }

    fn texts(list: &[&str]) -> Vec<String> {
        list.iter().map(|&text| text.to_owned()).collect()
    }

    #[test]
    fn a_reach_has_a_question_for_a_person() {
        let mailboxes = |words: &str| ReachDecl {
            name: DeclName::from_static("inbox.mailboxes"),
            words: words.to_owned(),
        };
        assert_eq!(mailboxes("Which mailboxes?").problems(), [] as [&str; 0]);
        let expected = ["its words need 1 to 80 characters on one line"];
        assert_eq!(mailboxes("").problems(), expected);
        assert_eq!(ReachDecl::DECLARATION.to_string(), "agents.reach@1");
    }

    #[test]
    fn the_choices_are_named_once_each() {
        let asked = ReachAsked::Choices { project: PROJECT };
        let two = vec![choice("support"), choice("sales")];
        assert_eq!(asked.choices(ReachTold::Choices(two.clone())), Ok(two));
        let many = (0..=MAX_CHOICES).map(|number| choice(&number.to_string()));
        let table = [
            ReachTold::Choices(vec![choice("support"), choice("support")]),
            ReachTold::Choices(vec![choice(" ")]),
            ReachTold::Choices(many.collect()),
            ReachTold::Belongs(Vec::new()),
        ];
        for told in table {
            let mistake = asked.choices(told).expect_err("a mistake");
            assert_eq!(mistake.code, "wrong_answer");
        }
    }

    #[test]
    fn only_a_record_that_was_asked_about_can_belong() {
        let asked = ReachAsked::Belongs {
            project: PROJECT,
            chosen: texts(&["support"]),
            records: texts(&["c-1", "c-2"]),
        };
        let belong = asked.belonging(ReachTold::Belongs(texts(&["c-2"])));
        assert_eq!(belong, Ok(BTreeSet::from(["c-2".to_owned()])));
        for told in [
            ReachTold::Belongs(texts(&["c-2", "c-3"])),
            ReachTold::Choices(Vec::new()),
        ] {
            let mistake = asked.belonging(told).expect_err("a mistake");
            assert_eq!(mistake.code, "wrong_answer");
        }
        let json = json!({ "belongs": { "project": PROJECT, "chosen": ["support"], "records": ["c-1", "c-2"] } });
        assert_eq!(serde_json::to_value(&asked).expect("JSON"), json);
    }
}
