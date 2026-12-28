// SPDX-License-Identifier: Apache-2.0
//! What a person decides with a step that stands for their word, such as an approval: the words of its tool, with the
//! values the reading tool of its module answers. It is read when the step begins to wait and once more at the yes, so
//! a yes never covers what the person did not see. The words come from the module and never from the model; a step that
//! could show no more than an id is refused, with the link to the page where the person decides it.
//!
//! A change that waits because of a text from outside is shown the same way: the record it is about, as its module reads
//! it, and with it every value of the call.

use super::gate::Why;
use super::part::{Because, Decided, DecidedValue, Step};
use super::{Turn, failed_step, taken_by, values};
use ever_pinler_core::name::ToolName;
use ever_pinler_module_api::OfferedTool;
use ever_pinler_plugin_api::decision::{Decision, Seen, ShownValue};
use serde_json::{Map, Value};
use uuid::Uuid;

/// The longest text the person sees whole. It holds the longest text a module lets them approve, a press release.
const LONGEST_SHOWN: usize = 20_000;
const NOT_READABLE: &str = "Pinler cannot show what this step decides, so nobody was asked.";
/// The record may still be there, so this never says that there is none.
const NOT_READ: &str = "Pinler could not read what this step is about, so nobody was asked. A person can look for it on its page.";
const ONLY_IDS: &str = "Pinler can show no more than an id for this step, so nobody was asked. A person decides it on its page.";
const OTHER_VERSION: &str = "This is not the version that stands there now, so nothing was done. Read it again and ask for it as it is now.";
const AS_IT_STANDS: &str = "Goes ahead with exactly what stands here.";
const MAY_COST: &str = "It may cost money or cannot be undone.";
const OPENS: &str = "Opens this address.";
/// The input that names a project, and the tool that reads its name.
const PROJECT: &str = "projectId";
const PROJECT_READER: &str = "get_project";
const CHANGED: &str = "This changed after it was shown, so nothing was done. Ask for it again to see it as it is now.";

impl Turn {
    /// What the person sees before their yes, or nothing when only the cost of the step is asked. The sentence of an
    /// error says why it cannot be shown.
    pub(super) async fn shown_before(
        &self,
        step: &Step,
        tool: &OfferedTool,
        why: Why,
    ) -> Result<Option<Box<Decided>>, String> {
        let decided = match why {
            Why::MayCost => return Ok(None),
            Why::PersonsWord => match &tool.decision {
                Some(decision) => self.decision_of(step, decision).await?,
                None => return Ok(None),
            },
            Why::OutsideText => self.change_of(step, tool).await?,
            Why::UnknownAddress(addresses) => Decided {
                words: with_the_cost(OPENS, tool),
                shows: vec![DecidedValue {
                    label: "Address".to_owned(),
                    values: addresses,
                }],
                because: Some(Because::UnknownAddress),
            },
        };
        Ok(Some(Box::new(decided)))
    }

    /// What the person decides with a step that stands for their word.
    async fn decision_of(&self, step: &Step, decision: &Decision) -> Result<Decided, String> {
        let seen = self.read(step, decision).await?;
        let mut values = seen.iter().flat_map(|seen| &seen.values);
        let nothing_chosen = step.input.as_object().is_none_or(Map::is_empty);
        if !nothing_chosen && !values.any(|value| names_something(value)) {
            return Err(ONLY_IDS.to_owned());
        }
        let whole = |text: &String| text.chars().count() <= LONGEST_SHOWN;
        if !seen.iter().flat_map(|seen| &seen.values).all(whole) {
            return Err(NOT_READABLE.to_owned());
        }
        Ok(Decided {
            words: decision.words.clone(),
            shows: seen.into_iter().map(shown).collect(),
            because: None,
        })
    }

    /// What a step changes: its record as the module reads it, then every value of the call, however long: the page cuts
    /// a long one and opens it whole. An id that nothing reads says nothing to a person, so a call with one is refused.
    async fn change_of(&self, step: &Step, tool: &OfferedTool) -> Result<Decided, String> {
        let change = tool.change.clone();
        let change = change.unwrap_or_else(|| Decision::new(AS_IT_STANDS));
        let mut shows: Vec<DecidedValue> = self.project_of(step).await?.into_iter().collect();
        let mut read = Vec::new();
        if names_a_record(&change, &step.input) {
            let seen = self.read(step, &change).await?;
            if !finds_every_record(&change, &step.input, &seen) {
                return Err(NOT_READ.to_owned());
            }
            shows.extend(seen.into_iter().map(shown));
            read = self.read_from(&change);
        }
        let given = step.input.as_object().into_iter().flatten();
        for (name, value) in given.filter(|(name, _)| *name != PROJECT) {
            let is_shown = change.shows.iter().any(|shown| shown.input() == Some(name));
            if is_shown || read.iter().any(|read| read == name) {
                continue;
            }
            if values::holds_an_id(value) {
                return Err(ONLY_IDS.to_owned());
            }
            shows.push(DecidedValue {
                label: values::label(name),
                values: values::whole(value),
            });
        }
        Ok(Decided {
            words: with_the_cost(&change.words, tool),
            shows,
            because: Some(Because::OutsideText),
        })
    }

    /// The name of the project a step is about, when it is not the one of the conversation.
    async fn project_of(&self, step: &Step) -> Result<Option<DecidedValue>, String> {
        let Some(named) = step.input.get(PROJECT) else {
            return Ok(None);
        };
        let id = named.as_str().and_then(|id| Uuid::parse_str(id).ok());
        if id.is_some() && id == self.conversation.project_id {
            return Ok(None);
        }
        let name = ToolName::from_static(PROJECT_READER);
        let reader = Decision::new("").read_by(name).shows("Project", "name");
        let mut seen = self.read(step, &reader).await?;
        Ok(seen.pop().map(shown))
    }

    /// The inputs that name what the reading tool of a change answers with.
    fn read_from(&self, change: &Decision) -> Vec<String> {
        let chosen = change.shows.iter().flat_map(ShownValue::chosen_by);
        let mut read: Vec<String> = chosen.map(str::to_owned).collect();
        let reader = change.read_by.as_ref();
        let reader = self
            .offered
            .iter()
            .find(|offered| reader.is_some_and(|name| name.as_str() == offered.name));
        let needed = reader.and_then(|reader| reader.input.get("required")?.as_array());
        let needed = needed.into_iter().flatten().filter_map(Value::as_str);
        read.extend(needed.map(str::to_owned));
        read
    }

    /// The values of a decision, from the call and from the answer of the reading tool.
    async fn read(&self, step: &Step, decision: &Decision) -> Result<Vec<Seen>, String> {
        let mut answer = None;
        if let Some(name) = &decision.read_by {
            let reader = self
                .offered
                .iter()
                .find(|offered| offered.name == name.as_str());
            let (Some(reader), Some(input)) = (reader, step.input.as_object()) else {
                return Err(NOT_READABLE.to_owned());
            };
            let read = self.call_tool(&reader.name, taken_by(reader, input)).await;
            if read.failed {
                return Err(read.text);
            }
            answer = read.value;
        }
        if !decision.is_of_version(&step.input, answer.as_ref()) {
            return Err(OTHER_VERSION.to_owned());
        }
        // What the model put into the call never stands alone where Pinler reads the record itself.
        if decision.read_by.is_some() && !decision.is_read(&step.input, answer.as_ref()) {
            return Err(NOT_READ.to_owned());
        }
        Ok(decision.seen(&step.input, answer.as_ref()))
    }

    /// Runs a step the person said yes to, unless what they decided is no longer what they saw.
    pub(super) async fn run_as_shown(&self, waiting: Step) -> Step {
        let tool = self.offered.iter().find(|tool| tool.name == waiting.tool);
        let because = waiting.decision.as_ref().map(|decided| decided.because);
        let now = match (tool, because) {
            // The address stands in the call, which nobody can change while it waits.
            (_, Some(Some(Because::UnknownAddress))) => Ok(waiting.decision.clone()),
            (Some(tool), Some(Some(Because::OutsideText))) => {
                self.shown_before(&waiting, tool, Why::OutsideText).await
            }
            (Some(tool), _) => self.shown_before(&waiting, tool, Why::PersonsWord).await,
            (None, _) => Ok(None),
        };
        match now {
            Ok(now) if now == waiting.decision => self.run_step(waiting).await,
            Ok(_) => failed_step(waiting, CHANGED.to_owned()),
            Err(why) => failed_step(waiting, why),
        }
    }
}

/// The words of a step, and that it may cost money when its marks alone would make it wait.
fn with_the_cost(words: &str, tool: &OfferedTool) -> String {
    if tool.asks_first() {
        format!("{words} {MAY_COST}")
    } else {
        words.to_owned()
    }
}

/// Whether the call names a record the change reads. One that makes a new record leaves its id out.
fn names_a_record(change: &Decision, input: &Value) -> bool {
    let names = |shown: &ShownValue| {
        let mut chosen = shown.chosen_by();
        chosen.all(|name| input.get(name).is_some_and(|id| !id.is_null()))
    };
    change.shows.iter().any(names)
}

/// Whether each record the call chooses was found, so no id of it stays unseen.
fn finds_every_record(change: &Decision, input: &Value, seen: &[Seen]) -> bool {
    let is_found = |shown: &ShownValue, name: &str| {
        let wanted = match input.get(name) {
            Some(Value::Array(ids)) => ids.len(),
            Some(Value::Null) | None => 0,
            Some(_) => 1,
        };
        let found = seen.iter().filter(|seen| seen.label == shown.label);
        found.map(|seen| seen.values.len()).sum::<usize>() >= wanted
    };
    let shows = &change.shows;
    shows.iter().flat_map(ShownValue::chosen_by).all(|name| {
        let mut by_name = shows
            .iter()
            .filter(|shown| shown.chosen_by().any(|one| one == name));
        by_name.any(|shown| is_found(shown, name))
    })
}

fn shown(seen: Seen) -> DecidedValue {
    DecidedValue {
        label: seen.label,
        values: seen.values,
    }
}

/// Whether a person can tell from this text what is meant: an id, a hash and a number say nothing to them.
fn names_something(text: &str) -> bool {
    let is_id = text.chars().any(|letter| letter.is_ascii_digit())
        && text
            .chars()
            .all(|letter| letter.is_ascii_hexdigit() || letter == '-');
    !is_id
}

#[cfg(test)]
mod tests {
    use super::names_something;

    #[test]
    fn an_id_a_hash_and_a_number_name_nothing() {
        for id in [
            "0190f0a0-0000-7000-8000-000000000003",
            "9f86d081884c7d65",
            "72",
        ] {
            assert!(!names_something(id), "{id}");
        }
        for name in [
            "Awesome Databases",
            "drop",
            "https://dir.example.com/a",
            "github:a/b1",
        ] {
            assert!(names_something(name), "{name}");
        }
    }
}
