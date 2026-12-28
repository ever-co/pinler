// SPDX-License-Identifier: Apache-2.0
//! A ready assistant as a file, `assistant-packs/<id>/pack.yaml` in the catalog: its job, its abilities and its plan.
//!
//! Anybody can write one, so it is never more than a proposal. It holds no address, no key, no name of a person, no fact
//! and no yes: whoever uses it reads the plan and says yes. It names abilities and never a single tool, and what an
//! installation does not have is left out there.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_core::name::{DeclName, ModuleId};
use ever_pinler_core::problem::FieldProblem;
use schemars::{JsonSchema, Schema};
use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use time::Date;

use crate::ability::WORDS_LENGTH;
use crate::plan::{Plan, PlanStep, is_name, problem};
use crate::starts::Starts;
use crate::usd::Usd;
use crate::{is_line, length};

time::serde::format_description!(day, Date, "[year]-[month]-[day]");

/// The one version of the format this crate reads.
pub const PACK_FORMAT: u32 = 1;

/// The largest file of a pack, in bytes.
pub const LARGEST_PACK: usize = 64 * 1024;

/// The longest name of an assistant, in characters.
pub const NAME_LENGTH: usize = 60;

/// The longest sentence about an assistant, in characters.
pub const SENTENCE_LENGTH: usize = 200;

/// The longest job, in characters.
pub const JOB_LENGTH: usize = 4_000;

/// How many abilities a pack names at most.
const MAX_ABILITIES: usize = 30;

/// How long a row of letters and digits is before it can be a key.
const KEY_LENGTH: usize = 24;

/// One ready assistant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
#[schemars(transform = needs_both_sentences)]
pub struct AssistantPack {
    /// The version of the format, always 1.
    pub schema: u32,
    /// Its name in the catalog, the same as its folder.
    #[schemars(length(min = 1, max = 40))]
    pub id: String,
    /// Its version. A newer one never changes an assistant by itself.
    pub version: Version,
    /// What people call it.
    #[schemars(length(min = 1, max = 60))]
    pub name: String,
    /// What it does, in one sentence.
    #[serde(default)]
    #[schemars(length(min = 1, max = 200))]
    pub does: String,
    /// What it cannot do, in one sentence.
    #[serde(default)]
    #[schemars(length(min = 1, max = 200))]
    pub cannot: String,
    /// What it is told, in the words of whoever wrote the pack.
    #[schemars(length(min = 1, max = 4000))]
    pub job: String,
    /// The parts of Pinler without which it makes no sense.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub needs: Vec<ModuleId>,
    /// The abilities it looks with.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub looks: Vec<DeclName>,
    /// The abilities it does something with.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub does_with: Vec<DeclName>,
    /// What whoever uses it is asked, by the name of the question.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub ask_for: BTreeMap<String, PackQuestion>,
    /// When it starts by itself. Left out, a person starts it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub starts: Option<Starts>,
    /// The limits it brings.
    pub most: PackMost,
    /// The steps of its plan.
    #[schemars(length(min = 1, max = 20))]
    pub plan: Vec<PlanStep>,
    /// When a run is done.
    #[schemars(length(min = 1, max = 200))]
    pub done_when: String,
    /// Who read it for the catalog.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read_by: Option<ReadBy>,
}

/// One question to whoever uses a pack: what an ability is narrowed to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct PackQuestion {
    /// The ability.
    pub ability: DeclName,
    /// What a person reads, such as "Which mailbox?".
    #[schemars(length(min = 1, max = 80))]
    pub words: String,
}

/// The limits a pack brings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct PackMost {
    /// The most one run may cost.
    pub run_usd: Usd,
}

/// Who read a pack before it came into the catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct ReadBy {
    /// How they are called in the catalog.
    #[schemars(length(min = 1, max = 60))]
    pub name: String,
    /// On which day.
    #[serde(with = "day")]
    #[schemars(with = "String", extend("format" = "date"))]
    pub on: Date,
}

/// Both sentences are read as empty when a file has none, so that the check can say what to write instead of the name of a
/// field. A file still needs them.
fn needs_both_sentences(schema: &mut Schema) {
    if let Some(Value::Array(required)) = schema.get_mut("required") {
        required.extend(["does", "cannot"].map(Value::from));
    }
}

impl AssistantPack {
    /// Its plan.
    #[must_use]
    pub fn to_plan(&self) -> Plan {
        Plan {
            steps: self.plan.clone(),
            done_when: self.done_when.clone(),
        }
    }

    /// Every ability it names, once.
    #[must_use]
    pub fn abilities(&self) -> BTreeSet<&DeclName> {
        self.looks.iter().chain(&self.does_with).collect()
    }

    /// What is wrong with it, each with its field. An installation that lacks an ability finds nothing wrong here.
    #[must_use]
    pub fn problems(&self) -> Vec<FieldProblem> {
        let mut found = self.problems_of_words();
        self.problems_of_abilities(&mut found);
        for one in self.to_plan().problems() {
            let path = match one.path.strip_prefix("steps") {
                Some(rest) => format!("plan{rest}"),
                None => one.path,
            };
            found.push(problem(&path, one.message));
        }
        self.problems_of_secrets(&mut found);
        found
    }

    fn problems_of_words(&self) -> Vec<FieldProblem> {
        let mut found = Vec::new();
        let mut unless = |holds: bool, path: &str, sentence: String| {
            if !holds {
                found.push(problem(path, sentence));
            }
        };
        unless(
            self.schema == PACK_FORMAT,
            "schema",
            format!("This Pinler reads packs of the format {PACK_FORMAT}."),
        );
        unless(
            is_name(&self.id),
            "id",
            "Name it with small letters, digits and hyphens, such as weekly-look.".to_owned(),
        );
        unless(
            is_line(&self.name, NAME_LENGTH),
            "name",
            format!("Give it a name of up to {NAME_LENGTH} characters."),
        );
        let sentences = [
            ("does", &self.does, "Say what it does."),
            ("cannot", &self.cannot, "Say what it cannot do."),
        ];
        for (path, text, sentence) in sentences {
            unless(!text.trim().is_empty(), path, sentence.to_owned());
            let fits = text.trim().is_empty() || is_line(text, SENTENCE_LENGTH);
            unless(
                fits,
                path,
                format!("Say it in one sentence of up to {SENTENCE_LENGTH} characters."),
            );
        }
        unless(
            !self.job.trim().is_empty() && length(&self.job) <= JOB_LENGTH,
            "job",
            format!("Write the job in up to {JOB_LENGTH} characters."),
        );
        unless(
            self.most.run_usd > Usd::default(),
            "most.run-usd",
            "Say how much one run may cost at most, more than 0.".to_owned(),
        );
        for (name, question) in &self.ask_for {
            let path = format!("ask-for.{name}");
            unless(
                is_name(name) && is_line(&question.words, WORDS_LENGTH),
                &path,
                format!(
                    "Ask with one line of up to {WORDS_LENGTH} characters, under a name of small letters."
                ),
            );
        }
        found
    }

    fn problems_of_abilities(&self, found: &mut Vec<FieldProblem>) {
        let count = self.looks.len() + self.does_with.len();
        if !(1..=MAX_ABILITIES).contains(&count) {
            let sentence =
                format!("Name 1 to {MAX_ABILITIES} abilities under looks and does-with.");
            found.push(problem("looks", sentence));
        }
        let listed = self.abilities();
        if listed.len() < count {
            found.push(problem("does-with", "Name each ability once."));
        }
        for (name, question) in &self.ask_for {
            if !listed.contains(&question.ability) {
                let sentence = format!(
                    "{} stands neither in looks nor in does-with.",
                    question.ability
                );
                found.push(problem(&format!("ask-for.{name}"), sentence));
            }
        }
        for (at, step) in self.plan.iter().enumerate() {
            let named = step.uses.iter().chain(&step.opens);
            for ability in named.filter(|ability| !listed.contains(ability)) {
                let sentence = format!(
                    "Step {} names {ability}, which stands neither in looks nor in does-with.",
                    at + 1
                );
                found.push(problem(&format!("plan.{at}"), sentence));
            }
        }
    }

    /// A file is for everybody, so no address and nothing that looks like a key belongs into it.
    fn problems_of_secrets(&self, found: &mut Vec<FieldProblem>) {
        let own = [
            ("name", &self.name),
            ("does", &self.does),
            ("cannot", &self.cannot),
            ("job", &self.job),
            ("done-when", &self.done_when),
        ];
        let own = own.map(|(path, text)| (path.to_owned(), text.as_str()));
        let questions = self
            .ask_for
            .iter()
            .map(|(name, question)| (format!("ask-for.{name}"), question.words.as_str()));
        let steps = self.plan.iter().enumerate().flat_map(|(at, step)| {
            let settings = step.with.values().flat_map(texts_in);
            let texts = std::iter::once(step.words.as_str()).chain(settings);
            texts.map(move |text| (format!("plan.{at}"), text))
        });
        for (path, text) in own.into_iter().chain(questions).chain(steps) {
            if text.split_whitespace().any(is_address) {
                let sentence = "A pack holds no address. Describe what to look for instead.";
                found.push(problem(&path, sentence));
            }
            if text.split(|letter: char| !is_of_key(letter)).any(is_key) {
                found.push(problem(&path, "This looks like a key. A pack holds none."));
            }
        }
    }
}

/// Every text of a setting.
fn texts_in(value: &Value) -> Vec<&str> {
    match value {
        Value::String(text) => vec![text],
        Value::Array(entries) => entries.iter().flat_map(texts_in).collect(),
        _ => Vec::new(),
    }
}

/// Whether a word is an address of a page or of a person.
fn is_address(word: &str) -> bool {
    let word = word.to_lowercase();
    let is_mail = word.split_once('@').is_some_and(|(before, after)| {
        let is_letter = |letter: char| letter.is_alphanumeric();
        before.ends_with(is_letter) && after.starts_with(is_letter)
    });
    is_mail || word.contains("://") || word.contains("www.")
}

const fn is_of_key(letter: char) -> bool {
    letter.is_ascii_alphanumeric() || letter == '_' || letter == '-'
}

/// Whether a word looks like a key: long, with small and large letters and digits. The name of an ability or of a step has
/// no large letter.
fn is_key(word: &str) -> bool {
    let holds = |wanted: fn(&char) -> bool| word.chars().any(|letter| wanted(&letter));
    word.len() >= KEY_LENGTH
        && holds(char::is_ascii_digit)
        && holds(char::is_ascii_lowercase)
        && holds(char::is_ascii_uppercase)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn file() -> Value {
        json!({
            "schema": 1,
            "id": "drafts-for-new-questions",
            "version": "1.0.0",
            "name": "Drafts for new questions",
            "does": "Writes a draft with sources for each question in the inbox that nobody answered.",
            "cannot": "It sends nothing and promises nothing your pages do not say.",
            "job": "Look at conversations that wait for an answer and hold a question.\nAnswer only from the pages of this project.\n",
            "needs": ["inbox"],
            "looks": ["inbox.conversations", "site.pages", "agents.facts"],
            "does-with": ["inbox.drafts"],
            "ask-for": { "mailboxes": { "ability": "inbox.conversations", "words": "Which mailbox?" } },
            "starts": { "days": "weekdays", "at": "08:00" },
            "most": { "run-usd": 1.00 },
            "plan": [
                { "id": "questions", "do": "inbox.conversations", "words": "Read what waits for an answer", "with": { "state": "unanswered" }, "at-most": 20 },
                { "id": "pages", "do": "site.pages", "words": "Read the pages that could hold the answer", "from": ["questions"], "keep": "topics", "at-most": 10 },
                { "id": "drafts", "do": "inbox.drafts", "words": "Write a draft for each", "from": ["questions", "pages"], "at-most": 12 },
                { "id": "gaps", "think": true, "words": "Say what the pages do not answer", "from": ["questions", "pages"] },
                { "id": "read", "waits-for": "person", "words": "You read and send the drafts", "opens": "inbox.drafts" },
            ],
            "done-when": "Every question from this week has a draft or a reason why not.",
            "read-by": { "name": "reviewer", "on": "2026-12-23" },
        })
    }

    fn pack() -> AssistantPack {
        serde_json::from_value(file()).expect("a pack")
    }

    /// The sentences of the pack after this change, each with its field.
    fn after(change: impl FnOnce(&mut Value)) -> Vec<(String, String)> {
        let mut file = file();
        change(&mut file);
        let pack: AssistantPack = serde_json::from_value(file).expect("a pack");
        let found = pack.problems().into_iter();
        found.map(|one| (one.path, one.message)).collect()
    }

    #[test]
    fn a_pack_is_a_file_with_a_plan() {
        let pack = pack();
        assert_eq!(pack.problems(), []);
        assert_eq!(pack.most.run_usd.micros(), 1_000_000);
        assert_eq!(pack.abilities().len(), 4);
        assert_eq!(pack.to_plan().steps, pack.plan);
        assert_eq!(serde_json::to_value(&pack).expect("JSON"), file());
    }

    #[test]
    fn a_pack_needs_both_sentences() {
        let without = |name: &'static str| {
            after(move |file| {
                file.as_object_mut().expect("an object").remove(name);
            })
        };
        let said = |path: &str, sentence: &str| vec![(path.to_owned(), sentence.to_owned())];
        assert_eq!(without("cannot"), said("cannot", "Say what it cannot do."));
        assert_eq!(without("does"), said("does", "Say what it does."));
        let schema = serde_json::to_value(schemars::schema_for!(AssistantPack)).expect("JSON");
        let required = schema["required"].as_array().expect("a list");
        for name in ["does", "cannot", "job", "plan", "done-when", "most"] {
            assert!(required.contains(&json!(name)), "{name}");
        }
        assert!(!required.contains(&json!("starts")));
    }

    #[test]
    fn a_field_that_nobody_knows_is_refused() {
        for (name, value) in [
            ("yes", json!(true)),
            ("approval", json!({})),
            ("tools", json!([])),
        ] {
            let mut file = file();
            file[name] = value;
            assert!(
                serde_json::from_value::<AssistantPack>(file).is_err(),
                "{name}"
            );
        }
    }

    #[test]
    fn what_is_wrong_is_said_at_its_field() {
        type Change = fn(&mut Value);
        let table: [(Change, &str, &str); 14] = [
            (
                |file| file["schema"] = json!(2),
                "schema",
                "This Pinler reads packs of the format 1.",
            ),
            (
                |file| file["id"] = json!("Weekly Look"),
                "id",
                "Name it with small letters, digits and hyphens, such as weekly-look.",
            ),
            (
                |file| file["name"] = json!("x".repeat(61)),
                "name",
                "Give it a name of up to 60 characters.",
            ),
            (
                |file| file["cannot"] = json!("x".repeat(201)),
                "cannot",
                "Say it in one sentence of up to 200 characters.",
            ),
            (
                |file| file["job"] = json!(" \n"),
                "job",
                "Write the job in up to 4000 characters.",
            ),
            (
                |file| file["most"]["run-usd"] = json!(0),
                "most.run-usd",
                "Say how much one run may cost at most, more than 0.",
            ),
            (
                |file| file["ask-for"]["mailboxes"]["words"] = json!(""),
                "ask-for.mailboxes",
                "Ask with one line of up to 80 characters, under a name of small letters.",
            ),
            (
                |file| file["ask-for"]["mailboxes"]["ability"] = json!("inbox.labels"),
                "ask-for.mailboxes",
                "inbox.labels stands neither in looks nor in does-with.",
            ),
            (
                |file| file["does-with"] = json!(["inbox.drafts", "site.pages"]),
                "does-with",
                "Name each ability once.",
            ),
            (
                |file| file["plan"][1]["do"] = json!("site.figures"),
                "plan.1",
                "Step 2 names site.figures, which stands neither in looks nor in does-with.",
            ),
            (
                |file| file["plan"][2]["from"] = json!(["prices"]),
                "plan.2",
                "Step 3 needs what prices finds, and there is no such step.",
            ),
            (
                |file| file["job"] = json!("Write to ada@example.com."),
                "job",
                "A pack holds no address. Describe what to look for instead.",
            ),
            (
                |file| file["plan"][1]["with"] = json!({ "start": ["https://shop.example/a"] }),
                "plan.1",
                "A pack holds no address. Describe what to look for instead.",
            ),
            (
                |file| file["job"] = json!("Use abcdEFGH1234abcdEFGH1234 for it."),
                "job",
                "This looks like a key. A pack holds none.",
            ),
        ];
        for (change, path, sentence) in table {
            assert_eq!(after(change), [(path.to_owned(), sentence.to_owned())]);
        }
    }

    #[test]
    fn a_pack_without_an_ability_does_nothing() {
        let found = after(|file| {
            file["looks"] = json!([]);
            file["does-with"] = json!([]);
            file["ask-for"] = json!({});
            file["plan"] = json!([{ "id": "think", "think": true, "words": "Think" }]);
        });
        let sentence = "Name 1 to 30 abilities under looks and does-with.";
        assert_eq!(found, [("looks".to_owned(), sentence.to_owned())]);
    }
}
