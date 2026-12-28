// SPDX-License-Identifier: Apache-2.0
//! Tool notes: how an operation of the API becomes a tool an agent can use. The tool server reads them from the API
//! document, so a module writes a note beside its operation and no code for the tool.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_core::async_trait;
use ever_pinler_core::name::ToolName;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use url::Url;

use crate::decision::Decision;
use crate::undo::Undo;

/// Marks an agent reads before it uses a tool. An absent mark stays absent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct ToolHints {
    /// It changes nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read_only: Option<bool>,
    /// What it changes cannot be brought back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub destructive: Option<bool>,
    /// A second call with the same input does nothing more.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idempotent: Option<bool>,
    /// It reaches beyond Pinler.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open_world: Option<bool>,
}

impl ToolHints {
    /// For a tool that only reads.
    #[must_use]
    pub const fn reads() -> Self {
        Self {
            read_only: Some(true),
            destructive: None,
            idempotent: None,
            open_world: None,
        }
    }

    /// For a tool that changes something.
    #[must_use]
    pub const fn writes() -> Self {
        Self {
            read_only: Some(false),
            destructive: None,
            idempotent: None,
            open_world: None,
        }
    }

    /// Sets whether the change can be brought back.
    #[must_use]
    pub const fn destructive(mut self, value: bool) -> Self {
        self.destructive = Some(value);
        self
    }

    /// Sets whether a second call does nothing more.
    #[must_use]
    pub const fn idempotent(mut self, value: bool) -> Self {
        self.idempotent = Some(value);
        self
    }

    /// Sets whether it reaches beyond Pinler.
    #[must_use]
    pub const fn open_world(mut self, value: bool) -> Self {
        self.open_world = Some(value);
        self
    }
}

/// A value of a request, by its place and its name: `path.id`, `query.q`, `header.Idempotency-Key`, `body.values`.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(transparent)]
pub struct Member(String);

impl Member {
    /// A value in the path.
    #[must_use]
    pub fn path(name: &str) -> Self {
        Self(format!("path.{name}"))
    }

    /// A value in the query.
    #[must_use]
    pub fn query(name: &str) -> Self {
        Self(format!("query.{name}"))
    }

    /// A header.
    #[must_use]
    pub fn header(name: &str) -> Self {
        Self(format!("header.{name}"))
    }

    /// A member of the body.
    #[must_use]
    pub fn body(name: &str) -> Self {
        Self(format!("body.{name}"))
    }

    /// The written form.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A rule of the input a schema cannot carry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct InputRule {
    /// The rule.
    pub rule: InputRuleKind,
    /// The input it is for.
    pub input: String,
    /// The sentence of a refusal.
    pub sentence: String,
}

/// The rules the tool server knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum InputRuleKind {
    /// No entry of a list is there twice.
    UniqueItems,
}

/// How the flat input of a tool becomes a request.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct InputMap {
    /// The name of an input, where it differs from the name in the request.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub rename: BTreeMap<Member, String>,
    /// What the tool always sends and never offers.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub constant: BTreeMap<Member, Value>,
    /// What is sent when the agent gives nothing, by the name of the input.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub default: BTreeMap<String, Value>,
    /// Optional values of the operation the tool does not offer.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub hide: BTreeSet<Member>,
    /// The texts that are trimmed before they are checked. `checks[].name` means the name of every entry.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub trim: BTreeSet<String>,
    /// Rules a schema cannot carry.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rule: Vec<InputRule>,
    /// Inputs whose schema differs from the operation on purpose, each with the reason.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub differs: BTreeMap<String, String>,
}

impl InputMap {
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// What the tool sends as the body.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ToolBody {
    /// An object of the inputs that belong there.
    Members,
    /// An object without members.
    EmptyObject,
    /// None.
    None,
}

/// How a refusal of the API reads for an agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RefusalStyle {
    /// With the status, in the sentence the research tools use.
    #[default]
    Api,
    /// The message of the API alone.
    Message,
}

/// When the handler of a tool runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HandlerTurn {
    /// Before the operation is called. It may refuse or change the input.
    Before,
    /// Instead of the operation. It gives the answer.
    Instead,
}

/// How long a tool waits for its operation when its note does not say.
pub const TOOL_WAIT_SECONDS: u32 = 15;

/// The note of one tool. A name alone already gives a working tool.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ToolNote {
    /// Its name.
    pub name: ToolName,
    /// The text an agent reads. Absent: the description of the operation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// The marks. Absent: from the method of the operation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hints: Option<ToolHints>,
    /// How the input becomes a request.
    #[serde(default, skip_serializing_if = "InputMap::is_empty")]
    pub input: InputMap,
    /// The body. Absent: as the operation has it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<ToolBody>,
    /// How long the tool waits. Absent: [`TOOL_WAIT_SECONDS`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait_seconds: Option<u32>,
    /// How a refusal reads.
    #[serde(default)]
    pub refusal: RefusalStyle,
    /// When the handler the module declares for this tool runs, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handler: Option<HandlerTurn>,
    /// The tool of the same module that says what a call of this one costs, from the same input. A tool that has one
    /// spends money, so an agent that works for a person shows them that price and waits for their yes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priced_by: Option<ToolName>,
    /// Set when a call stands for the word of a person, such as an approval. It then waits for their yes, whatever the
    /// marks say. The list of tools an outside agent reads does not carry it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision: Option<Decision>,
    /// The record a call changes, for a tool that runs at once: what a person reads when the call waits all the same,
    /// because a text from outside stands in the conversation. The values of the call are always shown with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change: Option<Decision>,
    /// Whether its answer may hold a text somebody outside wrote: a page, a mail, a review, a result of a search, or
    /// what a model made of one. Absent counts as yes. Once such an answer stands in a conversation, an agent that
    /// works for a person changes nothing without their yes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outside_text: Option<bool>,
    /// The call that takes back what this one did. Absent for a tool whose work stays, or that keeps nothing of what
    /// stood there before. An assistant offers to take back only what this names.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undone_by: Option<Undo>,
}

impl ToolNote {
    /// A tool with this name.
    #[must_use]
    pub fn new(name: ToolName) -> Self {
        Self {
            name,
            description: None,
            hints: None,
            input: InputMap::default(),
            body: None,
            wait_seconds: None,
            refusal: RefusalStyle::Api,
            handler: None,
            priced_by: None,
            decision: None,
            change: None,
            outside_text: None,
            undone_by: None,
        }
    }

    /// Is taken back by this call of another tool of the module.
    #[must_use]
    pub fn undone_by(mut self, undo: Undo) -> Self {
        self.undone_by = Some(undo);
        self
    }

    /// Answers only with what the people of the workspace and Pinler itself wrote.
    #[must_use]
    pub const fn no_outside_text(mut self) -> Self {
        self.outside_text = Some(false);
        self
    }

    /// Whether its answer may hold a text somebody outside wrote. A tool that does not say counts as one.
    #[must_use]
    pub const fn may_hold_outside_text(&self) -> bool {
        !matches!(self.outside_text, Some(false))
    }

    /// Changes this record: the words say what the call does, the reading tool says to what.
    #[must_use]
    pub fn changes(mut self, change: impl Into<Decision>) -> Self {
        self.change = Some(change.into());
        self
    }

    /// Stands for the word of a person: an agent that works for them never runs it without their yes. The words say
    /// what the yes does.
    #[must_use]
    pub fn a_person_decides(mut self, decision: impl Into<Decision>) -> Self {
        self.decision = Some(decision.into());
        self
    }

    /// Spends money: `pricer`, a tool of the same module that reads, prices a call from the same input first.
    #[must_use]
    pub fn priced_by(mut self, pricer: ToolName) -> Self {
        self.priced_by = Some(pricer);
        self
    }

    /// With the text an agent reads.
    #[must_use]
    pub fn description(mut self, text: impl Into<String>) -> Self {
        self.description = Some(text.into());
        self
    }

    /// With these marks.
    #[must_use]
    pub const fn hints(mut self, hints: ToolHints) -> Self {
        self.hints = Some(hints);
        self
    }

    /// Offers a value of the request under another name.
    #[must_use]
    pub fn rename(mut self, member: Member, input: impl Into<String>) -> Self {
        self.input.rename.insert(member, input.into());
        self
    }

    /// Always sends this value.
    #[must_use]
    pub fn constant(mut self, member: Member, value: impl Into<Value>) -> Self {
        self.input.constant.insert(member, value.into());
        self
    }

    /// Sends this value when the agent gives none.
    #[must_use]
    pub fn default(mut self, input: impl Into<String>, value: impl Into<Value>) -> Self {
        self.input.default.insert(input.into(), value.into());
        self
    }

    /// Does not offer this value.
    #[must_use]
    pub fn hide(mut self, member: Member) -> Self {
        self.input.hide.insert(member);
        self
    }

    /// Trims these texts. `words[]` means every text of a list, `checks[].name` the name of every entry.
    #[must_use]
    pub fn trim(mut self, inputs: &[&str]) -> Self {
        let inputs = inputs.iter().map(|input| (*input).to_owned());
        self.input.trim.extend(inputs);
        self
    }

    /// Checks one more rule.
    #[must_use]
    pub fn rule(mut self, rule: InputRule) -> Self {
        self.input.rule.push(rule);
        self
    }

    /// Says why the schema of an input differs from the operation.
    #[must_use]
    pub fn differs(mut self, input: impl Into<String>, reason: impl Into<String>) -> Self {
        self.input.differs.insert(input.into(), reason.into());
        self
    }

    /// Sends this body.
    #[must_use]
    pub const fn body(mut self, body: ToolBody) -> Self {
        self.body = Some(body);
        self
    }

    /// Waits so long.
    #[must_use]
    pub const fn wait_seconds(mut self, seconds: u32) -> Self {
        self.wait_seconds = Some(seconds);
        self
    }

    /// Words its refusals like this.
    #[must_use]
    pub const fn refusal(mut self, style: RefusalStyle) -> Self {
        self.refusal = style;
        self
    }

    /// Runs the handler of the module at this turn.
    #[must_use]
    pub const fn handler(mut self, turn: HandlerTurn) -> Self {
        self.handler = Some(turn);
        self
    }
}

/// Why an operation is no tool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Exemption {
    /// The reason, as the committed list of exemptions has it.
    pub reason: String,
}

/// What an operation says about agents: the tool it becomes, or why it becomes none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum ToolPolicy {
    /// No tool.
    Exempt {
        /// Why.
        exempt: Exemption,
    },
    /// A tool.
    Tool(Box<ToolNote>),
}

impl ToolPolicy {
    /// No tool, for this reason.
    #[must_use]
    pub fn exempt(reason: impl Into<String>) -> Self {
        Self::Exempt {
            exempt: Exemption {
                reason: reason.into(),
            },
        }
    }
}

impl From<ToolNote> for ToolPolicy {
    fn from(note: ToolNote) -> Self {
        Self::Tool(Box::new(note))
    }
}

/// A refusal an agent reads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, thiserror::Error)]
#[error("{0}")]
pub struct ToolRefusal(pub String);

/// What a handler decided.
#[derive(Debug, Clone, PartialEq)]
pub enum ToolStep {
    /// Call the operation with this input.
    Call(Map<String, Value>),
    /// This is the answer of the tool.
    Answer(Value),
}

/// What a handler may use: the operations of its own module, with the credential of the agent that called.
#[async_trait]
pub trait ToolCalls: Send + Sync {
    /// Calls an operation by its id, with its inputs by name. A refusal comes back in the usual words.
    async fn call(
        &self,
        operation_id: &str,
        input: Map<String, Value>,
    ) -> Result<Value, ToolRefusal>;

    /// The address people open Pinler at, when the operator set one.
    fn public_url(&self) -> Option<&Url>;
}

/// The few lines of code a tool may have beside its operation.
#[async_trait]
pub trait ToolHandler: Send + Sync {
    /// Runs with the checked input.
    async fn run(
        &self,
        input: Map<String, Value>,
        calls: &dyn ToolCalls,
    ) -> Result<ToolStep, ToolRefusal>;
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_note_is_written_the_way_the_tool_server_reads_it() {
        let hints = ToolHints::writes().destructive(false).idempotent(true);
        let note = ToolNote::new(ToolName::from_static("run_research"))
            .hints(hints)
            .rename(Member::path("id"), "projectId")
            .rename(Member::header("Idempotency-Key"), "requestKey")
            .constant(Member::body("origin"), "agent")
            .priced_by(ToolName::from_static("estimate_research"));
        let policy = ToolPolicy::from(note);
        let json = serde_json::to_value(&policy).expect("a note");
        assert_eq!(
            json,
            json!({
                "name": "run_research",
                "hints": { "read_only": false, "destructive": false, "idempotent": true },
                "input": {
                    "rename": { "header.Idempotency-Key": "requestKey", "path.id": "projectId" },
                    "constant": { "body.origin": "agent" },
                },
                "refusal": "api",
                "priced_by": "estimate_research",
            })
        );
        let back: ToolPolicy = serde_json::from_value(json).expect("the same note");
        assert_eq!(back, policy);
    }

    #[test]
    fn a_decision_of_a_person_stands_on_the_note_and_not_in_the_marks() {
        let hints = ToolHints::writes().destructive(false).open_world(false);
        let decision = Decision::new("Approves this entry.")
            .read_by(ToolName::from_static("get_entry"))
            .shows("Entry", "entry");
        let note = ToolNote::new(ToolName::from_static("approve_entry"))
            .hints(hints)
            .a_person_decides(decision);
        assert_eq!(
            note.hints,
            Some(hints),
            "outside agents read the same marks"
        );
        let json = serde_json::to_value(&note).expect("a note");
        let expected = json!({
            "words": "Approves this entry.",
            "read_by": "get_entry",
            "shows": [{ "label": "Entry", "path": "entry" }],
        });
        assert_eq!(json["decision"], expected);
        let back: ToolNote = serde_json::from_value(json).expect("the same note");
        assert_eq!(back, note);
    }

    #[test]
    fn a_tool_that_does_not_say_counts_as_one_with_a_text_from_outside() {
        let note = ToolNote::new(ToolName::from_static("list_projects"));
        assert!(note.may_hold_outside_text());
        let written = serde_json::to_value(&note).expect("a note");
        assert!(written.get("outside_text").is_none());
        assert!(written.get("change").is_none());
        let note = note.no_outside_text();
        assert!(!note.may_hold_outside_text());
        let json = serde_json::to_value(&note).expect("a note");
        assert_eq!(json["outside_text"], false);
        let back: ToolNote = serde_json::from_value(json).expect("the same note");
        assert_eq!(back, note);
    }

    #[test]
    fn an_exemption_gives_its_reason() {
        let policy = ToolPolicy::exempt("A person signs in here.");
        let json = serde_json::to_value(&policy).expect("an exemption");
        assert_eq!(
            json,
            json!({ "exempt": { "reason": "A person signs in here." } })
        );
        let back: ToolPolicy = serde_json::from_value(json).expect("the same exemption");
        assert_eq!(back, policy);
    }
}
