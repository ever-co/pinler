// SPDX-License-Identifier: Apache-2.0
//! What an assistant may look at and do, as each part of Pinler says it.

use std::collections::BTreeSet;

use ever_pinler_core::contract::{ContractRef, Nothing};
use ever_pinler_core::declaration::Declaration;
use ever_pinler_core::name::{DeclName, ToolName};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::is_line;

/// The longest words of an ability, in characters.
pub const WORDS_LENGTH: usize = 80;

/// How many tools stand behind one ability at most.
pub const MAX_ABILITY_TOOLS: usize = 20;

/// One line of the list of an assistant, `agents.ability@1`: a sentence a person can judge, and the tools behind it. A tool
/// that no ability names is offered to no assistant.
///
/// Whether a tool changes something, what takes it back, what it costs and whether its answer holds text from outside is in
/// the note of the tool and is not said again here. The module `agents` compares both at the start of the server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AbilityDecl {
    /// Its name, such as `inbox.drafts`. Lists, plans and packs keep it.
    pub name: DeclName,
    /// What kind of thing it does.
    pub kind: AbilityKind,
    /// What a person reads in the list, such as "Write drafts of answers".
    pub words: String,
    /// The tools behind it, all of the same part.
    pub tools: Vec<AbilityTool>,
    /// What a person can narrow it to, such as some mailboxes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub narrowed_by: Option<NarrowedBy>,
    /// Whether it shows names, addresses or texts of people. The list and the plan say so.
    pub holds_people: bool,
    /// What it gives to somebody outside.
    pub leaves: Leaves,
    /// The page of a project where a person finishes what it prepared, such as `/inbox?show=drafts`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opens: Option<String>,
}

/// What kind of thing an ability does.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum AbilityKind {
    /// It reads and changes nothing.
    Looks,
    /// It makes a draft, a list or a task in Pinler that can be taken back.
    Makes,
    /// It asks a service that costs money.
    Spends,
    /// It prepares something that a person finishes on the page of the part.
    Asks,
}

/// What an ability gives to somebody outside of Pinler.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum Leaves {
    /// Nothing. Everything stays in Pinler.
    Nothing,
    /// Values from a list the part knows, or an address that was found word for word. A model cannot put words of its own in.
    FixedInput,
    /// It opens pages of the site of the project. This is the one ability that may get topics out of what was read about
    /// people, see [`Keep::Topics`](crate::Keep::Topics).
    OwnPages,
    /// Words a model wrote, such as a search. It never gets what a step with data of people read.
    WordsOfItsOwn,
}

/// One tool behind an ability.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AbilityTool {
    /// Its name.
    pub name: ToolName,
    /// Where the records stand in its answer that can lie outside of what a person chose, such as `conversations[].id`. An
    /// ability that can be narrowed needs it for each tool that answers with records.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub records: Option<crate::AnswerPath>,
}

impl AbilityTool {
    /// A tool whose answer holds no record that somebody could have left out.
    #[must_use]
    pub const fn new(name: ToolName) -> Self {
        Self {
            name,
            records: None,
        }
    }

    /// The same with the place of its records.
    #[must_use]
    pub fn with_records(mut self, records: crate::AnswerPath) -> Self {
        self.records = Some(records);
        self
    }
}

/// How an ability is narrowed to what a person chose.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NarrowedBy {
    /// The [`ReachDecl`](crate::ReachDecl) of the same part that knows the choices and which record belongs to which.
    pub reach: DeclName,
    /// The member of the input of its tools that takes a choice. Pinler sets it, and never the model. A tool without this
    /// member is narrowed by its answer alone.
    pub input: String,
}

impl Declaration for AbilityDecl {
    const DECLARATION: ContractRef = ContractRef::from_static("agents.ability", 1);
    type Asked = Nothing;
    type Answer = Nothing;

    fn name(&self) -> &DeclName {
        &self.name
    }

    fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        if !is_line(&self.words, WORDS_LENGTH) {
            problems.push(format!(
                "its words need 1 to {WORDS_LENGTH} characters on one line"
            ));
        }
        self.problems_of_tools(&mut problems);
        if self.opens.as_deref().is_some_and(|opens| !is_page(opens)) {
            problems.push(
                "the page it opens starts with one / and has no space, such as /inbox".to_owned(),
            );
        }
        if self.kind == AbilityKind::Asks && self.opens.is_none() {
            problems
                .push("a person finishes what it prepares, so it says which page opens".to_owned());
        }
        let words_leave = matches!(self.leaves, Leaves::WordsOfItsOwn | Leaves::OwnPages);
        if self.holds_people && words_leave {
            problems.push(
                "it shows data of people and sends words a model wrote, so the one could go out with the other: make two \
                 abilities of it"
                    .to_owned(),
            );
        }
        if let Some(narrowed) = &self.narrowed_by {
            self.problems_of_choice(narrowed, &mut problems);
        }
        problems
    }
}

impl AbilityDecl {
    /// Whether a tool stands behind it.
    #[must_use]
    pub fn tool(&self, name: &ToolName) -> Option<&AbilityTool> {
        self.tools.iter().find(|tool| tool.name == *name)
    }

    fn problems_of_tools(&self, problems: &mut Vec<String>) {
        if !(1..=MAX_ABILITY_TOOLS).contains(&self.tools.len()) {
            problems.push(format!("it needs 1 to {MAX_ABILITY_TOOLS} tools"));
        }
        let mut seen = BTreeSet::new();
        for tool in &self.tools {
            if !seen.insert(tool.name.as_str()) {
                problems.push(format!("the tool {} stands in it twice", tool.name));
            }
        }
    }

    fn problems_of_choice(&self, narrowed: &NarrowedBy, problems: &mut Vec<String>) {
        if narrowed.reach.module() != self.name.module() {
            problems.push(format!(
                "{} belongs to another part, and only its own part can narrow it",
                narrowed.reach
            ));
        }
        let is_member = |letter: char| letter.is_ascii_alphanumeric() || letter == '_';
        if narrowed.input.is_empty() || !narrowed.input.chars().all(is_member) {
            problems.push(format!(
                "`{}` is no name of a member of an input",
                narrowed.input
            ));
        }
        if self.kind != AbilityKind::Looks {
            return;
        }
        for tool in self.tools.iter().filter(|tool| tool.records.is_none()) {
            problems.push(format!(
                "it can be narrowed, so {} has to say where the records stand in its answer",
                tool.name
            ));
        }
    }
}

/// Whether it is the address of a page of a project: one slash first, so that no other server can stand there.
fn is_page(path: &str) -> bool {
    let is_plain = |letter: char| !letter.is_whitespace() && !letter.is_control() && letter != '\\';
    path.starts_with('/') && !path.starts_with("//") && path.chars().all(is_plain)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::AnswerPath;

    fn conversations() -> AbilityDecl {
        let records = AnswerPath::parse("conversations[].id").expect("a path");
        let list = AbilityTool::new(ToolName::from_static("list_conversations"));
        AbilityDecl {
            name: DeclName::from_static("inbox.conversations"),
            kind: AbilityKind::Looks,
            words: "Read conversations in the inbox".to_owned(),
            tools: vec![list.with_records(records)],
            narrowed_by: Some(NarrowedBy {
                reach: DeclName::from_static("inbox.mailboxes"),
                input: "mailboxId".to_owned(),
            }),
            holds_people: true,
            leaves: Leaves::Nothing,
            opens: None,
        }
    }

    #[test]
    fn an_ability_is_a_line_with_its_tools() {
        let ability = conversations();
        assert_eq!(ability.problems(), [] as [&str; 0]);
        assert_eq!(AbilityDecl::DECLARATION.to_string(), "agents.ability@1");
        let expected = json!({
            "name": "inbox.conversations",
            "kind": "looks",
            "words": "Read conversations in the inbox",
            "tools": [{ "name": "list_conversations", "records": "conversations[].id" }],
            "narrowed_by": { "reach": "inbox.mailboxes", "input": "mailboxId" },
            "holds_people": true,
            "leaves": "nothing",
        });
        assert_eq!(serde_json::to_value(&ability).expect("JSON"), expected);
        let back: AbilityDecl = serde_json::from_value(expected).expect("an ability");
        assert_eq!(back, ability);
        assert!(
            ability
                .tool(&ToolName::from_static("list_conversations"))
                .is_some()
        );
        assert!(
            ability
                .tool(&ToolName::from_static("send_answer"))
                .is_none()
        );
    }

    #[test]
    fn what_contradicts_itself_is_said() {
        let good = conversations;
        let twice = || good().tools.into_iter().chain(good().tools).collect();
        let other_reach = NarrowedBy {
            reach: DeclName::from_static("emails.senders"),
            input: "mailbox id".to_owned(),
        };
        let table = [
            (
                AbilityDecl {
                    words: " ".to_owned(),
                    ..good()
                },
                vec!["its words need 1 to 80 characters on one line"],
            ),
            (
                AbilityDecl {
                    words: "two\nlines".to_owned(),
                    ..good()
                },
                vec!["its words need 1 to 80 characters on one line"],
            ),
            (
                AbilityDecl {
                    tools: Vec::new(),
                    ..good()
                },
                vec!["it needs 1 to 20 tools"],
            ),
            (
                AbilityDecl {
                    tools: twice(),
                    ..good()
                },
                vec!["the tool list_conversations stands in it twice"],
            ),
            (
                AbilityDecl {
                    kind: AbilityKind::Asks,
                    ..good()
                },
                vec!["a person finishes what it prepares, so it says which page opens"],
            ),
            (
                AbilityDecl {
                    opens: Some("//other.example/inbox".to_owned()),
                    ..good()
                },
                vec!["the page it opens starts with one / and has no space, such as /inbox"],
            ),
            (
                AbilityDecl {
                    leaves: Leaves::WordsOfItsOwn,
                    ..good()
                },
                vec![
                    "it shows data of people and sends words a model wrote, so the one could go out with the other: make \
                     two abilities of it",
                ],
            ),
            (
                AbilityDecl {
                    narrowed_by: Some(other_reach),
                    ..good()
                },
                vec![
                    "emails.senders belongs to another part, and only its own part can narrow it",
                    "`mailbox id` is no name of a member of an input",
                ],
            ),
            (
                AbilityDecl {
                    tools: vec![AbilityTool::new(ToolName::from_static("get_conversation"))],
                    ..good()
                },
                vec![
                    "it can be narrowed, so get_conversation has to say where the records stand in its answer",
                ],
            ),
        ];
        for (ability, expected) in table {
            assert_eq!(ability.problems(), expected);
        }
    }
}
