// SPDX-License-Identifier: Apache-2.0
//! What an assistant does, step by step, before it does it.
//!
//! The same form stands in a pack, in the answer of a model that writes a plan, on the page and in the database, so its
//! mark is the same everywhere. Here is what a plan has to follow by itself. Whether an assistant may do a step, what it
//! costs, and what follows from data of people is checked by the module `agents`, which knows the abilities.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_core::name::DeclName;
use ever_pinler_core::problem::FieldProblem;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::pack::SENTENCE_LENGTH;
use crate::usd::Usd;
use crate::{is_line, length};

/// How many steps a plan has at most.
pub const MAX_STEPS: usize = 20;

/// The longest words of a step, in characters.
pub const STEP_LENGTH: usize = 200;

/// The largest number of a step: "up to 100 pages".
pub const MOST_OF_A_STEP: u32 = 100;

/// The longest name of a step or of a setting, in characters.
const ID_LENGTH: usize = 40;

/// How many settings a step has at most.
const MAX_SETTINGS: usize = 10;

/// The longest text of a setting, in characters.
const SETTING_LENGTH: usize = 200;

/// How many entries a setting that is a list has at most.
const MAX_ENTRIES: usize = 20;

/// Steps that run one after another, and the sentence that says when it is done.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct Plan {
    /// The steps, in their order.
    #[schemars(length(min = 1, max = 20))]
    pub steps: Vec<PlanStep>,
    /// When it is done, such as "Every question from this week has a draft or a reason why not."
    #[schemars(length(min = 1, max = 200))]
    pub done_when: String,
}

/// One step. It uses an ability, or thinks, or waits for a person: one of the three.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct PlanStep {
    /// Its short name, by which later steps call it.
    #[schemars(length(min = 1, max = 40))]
    pub id: String,
    /// The ability it uses.
    #[serde(rename = "do", default, skip_serializing_if = "Option::is_none")]
    pub uses: Option<DeclName>,
    /// Whether it only thinks about what earlier steps found. It reads and changes nothing.
    #[serde(default, skip_serializing_if = "is_no")]
    pub think: bool,
    /// Who does it, when it is not the assistant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waits_for: Option<Whom>,
    /// What it does, in a sentence for a person.
    #[schemars(length(min = 1, max = 200))]
    pub words: String,
    /// Settings that stay the same for each call, such as `state: unanswered`. What a person chose for an ability is not
    /// among them.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub with: BTreeMap<String, Value>,
    /// The earlier steps whose results it gets. It sees nothing of the others.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub from: Vec<String>,
    /// What it keeps of those results. Left out, it gets them whole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep: Option<Keep>,
    /// How often it uses its ability at most. Left out, once.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1, max = 100))]
    pub at_most: Option<u32>,
    /// How much money its tools cost at most, for a step that asks a paid service.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub most_usd: Option<Usd>,
    /// For a step of a person: the ability whose page opens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opens: Option<DeclName>,
}

/// Who does a step that is not for the assistant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Whom {
    /// The person the run works for.
    Person,
}

/// What a step keeps of the results it gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Keep {
    /// A short list of topics without names, addresses and numbers. With it a step may open pages of the site of the
    /// project after data of people was read, and it needs to say so.
    Topics,
}

/// What a step is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepWork<'a> {
    /// It uses this ability.
    Uses(&'a DeclName),
    /// It thinks.
    Thinks,
    /// A person does it.
    Waits(Whom),
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde hands the field over by reference"
)]
const fn is_no(value: &bool) -> bool {
    !*value
}

impl PlanStep {
    /// What the step is, or nothing when it says none of the three or more than one.
    #[must_use]
    pub const fn work(&self) -> Option<StepWork<'_>> {
        match (&self.uses, self.think, self.waits_for) {
            (Some(ability), false, None) => Some(StepWork::Uses(ability)),
            (None, true, None) => Some(StepWork::Thinks),
            (None, false, Some(whom)) => Some(StepWork::Waits(whom)),
            _ => None,
        }
    }

    /// How often it uses its ability at most.
    #[must_use]
    pub fn times(&self) -> u32 {
        self.at_most.unwrap_or(1)
    }
}

impl Plan {
    /// The number of the step with this name, from 1, as a person counts them.
    #[must_use]
    pub fn number_of(&self, id: &str) -> Option<usize> {
        let at = self.steps.iter().position(|step| step.id == id)?;
        Some(at + 1)
    }

    /// What is wrong with the plan by itself. A path such as `steps.2` counts from 0, as in every other list, and a
    /// sentence counts from 1, as the page does.
    #[must_use]
    pub fn problems(&self) -> Vec<FieldProblem> {
        let mut found = Vec::new();
        let count = self.steps.len();
        if count == 0 {
            found.push(problem("steps", "A plan needs at least one step."));
        }
        if count > MAX_STEPS {
            let sentence = format!("A plan has up to {MAX_STEPS} steps. This one has {count}.");
            found.push(problem("steps", sentence));
        }
        for at in 0..count {
            let path = format!("steps.{at}");
            let sentences = self.sentences_of(at);
            found.extend(sentences.into_iter().map(|one| problem(&path, one)));
        }
        if !is_line(&self.done_when, SENTENCE_LENGTH) {
            let sentence = format!(
                "The plan needs one sentence of up to {SENTENCE_LENGTH} characters that says when it is done."
            );
            found.push(problem("done-when", sentence));
        }
        found
    }

    /// What is wrong with one step, in whole sentences.
    fn sentences_of(&self, at: usize) -> Vec<String> {
        let Some(step) = self.steps.get(at) else {
            return Vec::new();
        };
        let number = at + 1;
        let mut found = Vec::new();
        if is_name(&step.id) {
            let first = self.number_of(&step.id).unwrap_or(number);
            if first < number {
                found.push(format!(
                    "Step {number} has the same short name as step {first}: {}.",
                    step.id
                ));
            }
        } else {
            found.push(format!(
                "Step {number} needs a short name of small letters, digits and hyphens, such as pages."
            ));
        }
        if !is_line(&step.words, STEP_LENGTH) {
            found.push(format!(
                "Step {number} needs one sentence of up to {STEP_LENGTH} characters."
            ));
        }
        let Some(work) = step.work() else {
            found.push(format!(
                "Step {number} has to use one ability, or think, or wait for a person."
            ));
            return found;
        };
        found.extend(self.sentences_of_from(at, step));
        found.extend(sentences_of_work(number, step, work));
        found
    }

    /// What is wrong with the steps it names.
    fn sentences_of_from(&self, at: usize, step: &PlanStep) -> Vec<String> {
        let number = at + 1;
        let mut found = Vec::new();
        let mut named = BTreeSet::new();
        for id in &step.from {
            if !named.insert(id) {
                found.push(format!("Step {number} names {id} twice."));
                continue;
            }
            let Some(source) = self.number_of(id) else {
                found.push(format!(
                    "Step {number} needs what {id} finds, and there is no such step."
                ));
                continue;
            };
            let waits = matches!(self.steps[source - 1].work(), Some(StepWork::Waits(_)));
            if source >= number {
                found.push(format!(
                    "Step {number} needs what step {source} finds, and that comes no earlier."
                ));
            } else if waits {
                found.push(format!(
                    "Step {number} needs what step {source} finds, and step {source} is for a person."
                ));
            }
        }
        found
    }
}

/// What does not fit to what the step is.
fn sentences_of_work(number: usize, step: &PlanStep, work: StepWork<'_>) -> Vec<String> {
    let mut found = Vec::new();
    let uses = matches!(work, StepWork::Uses(_));
    let waits = matches!(work, StepWork::Waits(_));
    if !uses {
        let settings = [
            (!step.with.is_empty(), "with"),
            (step.at_most.is_some(), "at-most"),
            (step.most_usd.is_some(), "most-usd"),
            (step.keep.is_some(), "keep"),
        ];
        for (is_set, name) in settings {
            if is_set {
                found.push(format!(
                    "Step {number} uses no ability, so it has no {name}."
                ));
            }
        }
    }
    if waits && step.opens.is_none() {
        found.push(format!(
            "Step {number} is for a person, so it has to name the ability whose page opens."
        ));
    }
    if !waits && step.opens.is_some() {
        found.push(format!(
            "Step {number} is not for a person, so it opens no page."
        ));
    }
    if uses && !(1..=MOST_OF_A_STEP).contains(&step.times()) {
        found.push(format!(
            "Step {number} can use its ability 1 to {MOST_OF_A_STEP} times."
        ));
    }
    if uses && step.keep.is_some() && step.from.is_empty() {
        found.push(format!(
            "Step {number} keeps topics, so it has to name the steps they come from."
        ));
    }
    if uses {
        found.extend(sentences_of_settings(number, &step.with));
    }
    found
}

fn sentences_of_settings(number: usize, with: &BTreeMap<String, Value>) -> Vec<String> {
    let mut found = Vec::new();
    if with.len() > MAX_SETTINGS {
        found.push(format!(
            "Step {number} has more than {MAX_SETTINGS} settings."
        ));
    }
    for (name, value) in with {
        let is_member = |letter: char| letter.is_ascii_alphanumeric() || letter == '_';
        let has_name = !name.is_empty() && length(name) <= ID_LENGTH && name.chars().all(is_member);
        if !has_name || !is_setting(value) {
            found.push(format!(
                "Step {number} has a setting that is no text of up to {SETTING_LENGTH} characters, no number, no yes or no, \
                 and no list of these: {}.",
                shortened(name)
            ));
        }
    }
    found
}

/// A setting is a plain value or a list of them, so that a person can read it at the step.
fn is_setting(value: &Value) -> bool {
    match value {
        Value::Array(entries) => entries.len() <= MAX_ENTRIES && entries.iter().all(is_plain),
        value => is_plain(value),
    }
}

fn is_plain(value: &Value) -> bool {
    match value {
        Value::String(text) => is_line(text, SETTING_LENGTH),
        Value::Number(_) | Value::Bool(_) => true,
        Value::Null | Value::Array(_) | Value::Object(_) => false,
    }
}

/// A name as somebody wrote it, never longer than a name can be.
fn shortened(name: &str) -> String {
    name.chars().take(ID_LENGTH).collect()
}

/// Small letters, digits and single hyphens, a letter first.
pub(crate) fn is_name(text: &str) -> bool {
    let is_word = |word: &str| {
        let is_small = |letter: char| letter.is_ascii_lowercase() || letter.is_ascii_digit();
        !word.is_empty() && word.chars().all(is_small)
    };
    let begins = text.starts_with(|letter: char| letter.is_ascii_lowercase());
    begins && length(text) <= ID_LENGTH && text.split('-').all(is_word)
}

pub(crate) fn problem(path: &str, message: impl Into<String>) -> FieldProblem {
    FieldProblem {
        path: path.to_owned(),
        message: message.into(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn drafts() -> Plan {
        let plan = json!({
            "steps": [
                { "id": "questions", "do": "inbox.conversations", "words": "Read what waits", "with": { "state": "unanswered" }, "at-most": 20 },
                { "id": "pages", "do": "site.pages", "words": "Read the pages", "from": ["questions"], "keep": "topics", "at-most": 10 },
                { "id": "drafts", "do": "inbox.drafts", "words": "Write a draft for each", "from": ["questions", "pages"], "at-most": 12 },
                { "id": "gaps", "think": true, "words": "Say what is missing", "from": ["questions", "pages"] },
                { "id": "read", "waits-for": "person", "words": "You read and send the drafts", "opens": "inbox.drafts" },
            ],
            "done-when": "Every question has a draft or a reason why not.",
        });
        serde_json::from_value(plan).expect("a plan")
    }

    #[test]
    fn a_plan_is_read_and_written_the_same() {
        let plan = drafts();
        assert_eq!(plan.problems(), []);
        let inbox = DeclName::from_static("inbox.conversations");
        assert_eq!(plan.steps[0].work(), Some(StepWork::Uses(&inbox)));
        assert_eq!(plan.steps[3].work(), Some(StepWork::Thinks));
        assert_eq!(plan.steps[4].work(), Some(StepWork::Waits(Whom::Person)));
        assert_eq!((plan.steps[0].times(), plan.steps[3].times()), (20, 1));
        assert_eq!(plan.number_of("drafts"), Some(3));
        let written = serde_json::to_value(&plan).expect("JSON");
        assert_eq!(
            written["steps"][3],
            json!({
                "id": "gaps", "think": true, "words": "Say what is missing", "from": ["questions", "pages"],
            })
        );
        assert_eq!(
            serde_json::from_value::<Plan>(written).expect("a plan"),
            plan
        );
        let strange = json!({ "steps": [], "done-when": "Now.", "send": true });
        assert!(serde_json::from_value::<Plan>(strange).is_err());
    }

    /// The sentences of the plan after this change, each with its path.
    fn after(change: impl FnOnce(&mut Plan)) -> Vec<(String, String)> {
        let mut plan = drafts();
        change(&mut plan);
        let found = plan.problems().into_iter();
        found.map(|one| (one.path, one.message)).collect()
    }

    #[test]
    fn a_step_that_breaks_one_rule_gets_the_sentence_of_that_rule() {
        type Change = fn(&mut Plan);
        let table: [(Change, &str, &str); 18] = [
            (
                |plan| plan.steps[3].id = "questions".to_owned(),
                "steps.3",
                "Step 4 has the same short name as step 1: questions.",
            ),
            (
                |plan| plan.steps[4].id = "Read It".to_owned(),
                "steps.4",
                "Step 5 needs a short name of small letters, digits and hyphens, such as pages.",
            ),
            (
                |plan| plan.steps[0].words = String::new(),
                "steps.0",
                "Step 1 needs one sentence of up to 200 characters.",
            ),
            (
                |plan| plan.steps[0].words = "Two\nlines".to_owned(),
                "steps.0",
                "Step 1 needs one sentence of up to 200 characters.",
            ),
            (
                |plan| plan.steps[3].think = false,
                "steps.3",
                "Step 4 has to use one ability, or think, or wait for a person.",
            ),
            (
                |plan| plan.steps[0].think = true,
                "steps.0",
                "Step 1 has to use one ability, or think, or wait for a person.",
            ),
            (
                |plan| plan.steps[2].from[1] = "prices".to_owned(),
                "steps.2",
                "Step 3 needs what prices finds, and there is no such step.",
            ),
            (
                |plan| plan.steps[1].from[0] = "drafts".to_owned(),
                "steps.1",
                "Step 2 needs what step 3 finds, and that comes no earlier.",
            ),
            (
                |plan| plan.steps[1].from[0] = "pages".to_owned(),
                "steps.1",
                "Step 2 needs what step 2 finds, and that comes no earlier.",
            ),
            (
                |plan| plan.steps[2].from[1] = "questions".to_owned(),
                "steps.2",
                "Step 3 names questions twice.",
            ),
            (
                |plan| plan.steps[1].from.clear(),
                "steps.1",
                "Step 2 keeps topics, so it has to name the steps they come from.",
            ),
            (
                |plan| plan.steps[0].at_most = Some(0),
                "steps.0",
                "Step 1 can use its ability 1 to 100 times.",
            ),
            (
                |plan| plan.steps[0].at_most = Some(101),
                "steps.0",
                "Step 1 can use its ability 1 to 100 times.",
            ),
            (
                |plan| plan.steps[3].at_most = Some(2),
                "steps.3",
                "Step 4 uses no ability, so it has no at-most.",
            ),
            (
                |plan| plan.steps[3].most_usd = Some(Usd::from_micros(1)),
                "steps.3",
                "Step 4 uses no ability, so it has no most-usd.",
            ),
            (
                |plan| plan.steps[4].opens = None,
                "steps.4",
                "Step 5 is for a person, so it has to name the ability whose page opens.",
            ),
            (
                |plan| plan.steps[2].opens = Some(DeclName::from_static("inbox.drafts")),
                "steps.2",
                "Step 3 is not for a person, so it opens no page.",
            ),
            (
                |plan| plan.done_when = " ".to_owned(),
                "done-when",
                "The plan needs one sentence of up to 200 characters that says when it is done.",
            ),
        ];
        for (change, path, sentence) in table {
            assert_eq!(after(change), [(path.to_owned(), sentence.to_owned())]);
        }
    }

    #[test]
    fn what_is_for_a_person_gives_nothing_to_a_later_step() {
        let found = after(|plan| {
            plan.steps.swap(3, 4);
            plan.steps[4].from = vec!["read".to_owned()];
        });
        let sentence = "Step 5 needs what step 4 finds, and step 4 is for a person.";
        assert_eq!(found, [("steps.4".to_owned(), sentence.to_owned())]);
    }

    #[test]
    fn a_setting_is_a_plain_value() {
        let with = |value: Value| {
            after(|plan| plan.steps[0].with = BTreeMap::from([("state".to_owned(), value)])).len()
        };
        for good in [json!("open"), json!(3), json!(true), json!(["open", 3])] {
            assert_eq!(with(good.clone()), 0, "{good}");
        }
        let wrong = [
            json!(null),
            json!({ "of": 1 }),
            json!([["open"]]),
            json!("x".repeat(201)),
            json!(vec![1; 21]),
        ];
        for wrong in wrong {
            assert_eq!(with(wrong.clone()), 1, "{wrong}");
        }
        let names = |plan: &mut Plan| {
            plan.steps[0].with = (0..11).map(|at| (format!("s{at}"), json!(at))).collect();
        };
        assert_eq!(after(names)[0].1, "Step 1 has more than 10 settings.");
    }

    #[test]
    fn a_plan_has_one_to_twenty_steps() {
        let found = after(|plan| plan.steps.clear());
        assert_eq!(found[0].1, "A plan needs at least one step.");
        let steps = |count: usize| {
            after(move |plan| {
                let step = plan.steps[0].clone();
                plan.steps = (0..count)
                    .map(|at| PlanStep {
                        id: format!("s{at}"),
                        ..step.clone()
                    })
                    .collect();
            })
        };
        assert_eq!(steps(20), []);
        let sentence = "A plan has up to 20 steps. This one has 21.";
        assert_eq!(steps(21), [("steps".to_owned(), sentence.to_owned())]);
    }
}
