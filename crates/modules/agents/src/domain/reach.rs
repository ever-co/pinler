// SPDX-License-Identifier: Apache-2.0
//! What a step can reach: the choices a person made, the records that belong to them, and no way out for what was read about
//! people.

use std::collections::{BTreeSet, VecDeque};

use ever_pinler_agents_api::{AnswerPath, Keep, Leaves, Plan, StepWork};
use serde_json::Value;

use super::list::Abilities;

/// A way for data of people out of Pinler: a step that asks something outside gets what an earlier one read about them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SideDoor {
    /// In words a model writes, such as a search.
    OwnWords {
        /// The number of the step that read about people, from 1.
        read_by: usize,
    },
    /// In the addresses of pages of the own site that a model picks. Topics may go there.
    OwnPages {
        /// The number of the step that read about people, from 1.
        read_by: usize,
    },
}

/// The way out this step would be. `at` counts from 0.
///
/// What a step found can hold everything it got, because a model may repeat all of it. So the question is not which step it
/// names but what stands behind that one, and behind that one again.
///
/// Topics are the only thing that may go to pages of the own site. They still are words of people, so they never go into
/// words a model writes for somebody outside, however many steps lie between.
#[must_use]
pub fn side_door(plan: &Plan, at: usize, abilities: &Abilities) -> Option<SideDoor> {
    let step = plan.steps.get(at)?;
    let Some(StepWork::Uses(name)) = step.work() else {
        return None;
    };
    let whole = |keep: Option<Keep>| keep != Some(Keep::Topics);
    match abilities.known(name)?.leaves {
        Leaves::Nothing | Leaves::FixedInput => None,
        Leaves::OwnPages => {
            let read_by = read_about_people(plan, at, abilities, &whole)?;
            Some(SideDoor::OwnPages { read_by })
        }
        Leaves::WordsOfItsOwn => {
            let read_by = read_about_people(plan, at, abilities, &|_| true)?;
            Some(SideDoor::OwnWords { read_by })
        }
    }
}

/// The number of the nearest step behind this one that read about people, from 1. `at` counts from 0. `goes_on` says whether
/// what a step gets counts, by what it keeps of it.
fn read_about_people(
    plan: &Plan,
    at: usize,
    abilities: &Abilities,
    goes_on: &dyn Fn(Option<Keep>) -> bool,
) -> Option<usize> {
    let behind_of = |at: usize| {
        let step = plan.steps.get(at).filter(|step| goes_on(step.keep));
        step.into_iter().flat_map(move |_| sources_of(plan, at))
    };
    let mut seen = BTreeSet::new();
    let mut behind: VecDeque<usize> = behind_of(at).collect();
    while let Some(source) = behind.pop_front() {
        // A plan with a ring is refused elsewhere, and here it must end.
        if !seen.insert(source) {
            continue;
        }
        if let Some(StepWork::Uses(name)) = plan.steps.get(source)?.work() {
            // One that nobody knows could read anything.
            if abilities.known(name).is_none_or(|one| one.holds_people) {
                return Some(source + 1);
            }
        }
        behind.extend(behind_of(source));
    }
    None
}

fn sources_of(plan: &Plan, at: usize) -> impl Iterator<Item = usize> {
    let from = plan.steps.get(at).into_iter().flat_map(|step| &step.from);
    from.filter_map(|id| plan.number_of(id))
        .map(|number| number - 1)
}

/// Why a call of a tool is not made: it asks for something outside of what a person chose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutsideItsReach {
    /// What a person chose, for the sentence that goes back to the model.
    pub chosen: Vec<String>,
}

/// Puts the choice of a person into the input of a tool, whatever the model wrote there. `member` is the member that takes
/// it, and `schema` the form of the input.
///
/// A tool that takes a list gets all choices. One that takes a single value gets the only choice, or keeps what the model
/// named when that is one of several. A tool without the member keeps its input, because its answer is looked through.
pub fn set_choice(
    input: &mut Value,
    member: &str,
    chosen: &[String],
    schema: &Value,
) -> Result<(), OutsideItsReach> {
    let Some(form) = schema
        .pointer("/properties")
        .and_then(|all| all.get(member))
    else {
        return Ok(());
    };
    let outside = || OutsideItsReach {
        chosen: chosen.to_vec(),
    };
    let Some(first) = chosen.first() else {
        return Ok(());
    };
    let Value::Object(input) = input else {
        return Err(outside());
    };
    if takes_a_list(form) {
        input.insert(member.to_owned(), Value::from(chosen.to_vec()));
        return Ok(());
    }
    if chosen.len() == 1 {
        input.insert(member.to_owned(), Value::from(first.as_str()));
        return Ok(());
    }
    let named = input.get(member).and_then(Value::as_str);
    let is_one = named.is_some_and(|named| chosen.iter().any(|one| one == named));
    is_one.then_some(()).ok_or_else(outside)
}

/// Whether a member takes a list, also when it takes nothing instead.
fn takes_a_list(form: &Value) -> bool {
    let is_list = |form: &Value| match form.get("type") {
        Some(Value::String(name)) => name == "array",
        Some(Value::Array(names)) => names.iter().any(|name| name == "array"),
        _ => false,
    };
    let any_of = form.get("anyOf").and_then(Value::as_array);
    is_list(form) || any_of.is_some_and(|forms| forms.iter().any(is_list))
}

/// Takes every record out of an answer that does not belong to what a person chose, and says how many went. Nothing when the
/// whole answer has to go.
///
/// `belong` is what the part said belongs. What it did not say, also because it did not answer in time, does not.
#[must_use]
pub fn leave_out(
    answer: &mut Value,
    records: &AnswerPath,
    belong: &BTreeSet<String>,
) -> Option<usize> {
    records.keep(answer, &|record| belong.contains(record))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn texts(list: &[&str]) -> Vec<String> {
        list.iter().map(|&text| text.to_owned()).collect()
    }

    fn set(mut input: Value, chosen: &[&str], form: &Value) -> Result<Value, OutsideItsReach> {
        let schema = json!({ "type": "object", "properties": { "mailboxId": form } });
        set_choice(&mut input, "mailboxId", &texts(chosen), &schema).map(|()| input)
    }

    #[test]
    fn a_choice_of_a_person_goes_before_that_of_a_model() {
        let (one, list) = (json!({ "type": "string" }), json!({ "type": "array" }));
        let or_nothing = json!({ "anyOf": [{ "type": "array" }, { "type": "null" }] });
        let sales = || json!({ "mailboxId": "sales", "page": 2 });
        let support = json!({ "mailboxId": "support", "page": 2 });
        assert_eq!(set(sales(), &["support"], &one), Ok(support.clone()));
        assert_eq!(set(json!({ "page": 2 }), &["support"], &one), Ok(support));
        let both = json!({ "mailboxId": ["support", "help"], "page": 2 });
        assert_eq!(set(sales(), &["support", "help"], &list), Ok(both.clone()));
        assert_eq!(set(sales(), &["support", "help"], &or_nothing), Ok(both));
        assert_eq!(set(sales(), &["support", "sales"], &one), Ok(sales()));
        assert_eq!(set(sales(), &[], &one), Ok(sales()), "not narrowed");
        let chosen = texts(&["support", "help"]);
        for input in [
            sales(),
            json!({ "page": 2 }),
            json!({ "mailboxId": ["support"] }),
            json!("sales"),
        ] {
            let refused = OutsideItsReach {
                chosen: chosen.clone(),
            };
            assert_eq!(set(input, &["support", "help"], &one), Err(refused));
        }
    }

    #[test]
    fn a_tool_without_the_member_is_left_as_it_is() {
        let schema = json!({ "type": "object", "properties": { "page": { "type": "integer" } } });
        let mut input = json!({ "page": 2 });
        let done = set_choice(&mut input, "mailboxId", &texts(&["support"]), &schema);
        assert_eq!((done, input), (Ok(()), json!({ "page": 2 })));
    }

    #[test]
    fn what_nobody_vouches_for_is_left_out() {
        let records = AnswerPath::parse("conversations[].id").expect("a path");
        let answer = || json!({ "conversations": [{ "id": "c-1" }, { "id": "c-2" }] });
        let mut some = answer();
        let belong = BTreeSet::from(["c-2".to_owned()]);
        assert_eq!(leave_out(&mut some, &records, &belong), Some(1));
        assert_eq!(some, json!({ "conversations": [{ "id": "c-2" }] }));
        let mut none = answer();
        assert_eq!(leave_out(&mut none, &records, &BTreeSet::new()), Some(2));
        assert_eq!(none, json!({ "conversations": [] }));
        let one = AnswerPath::parse("id").expect("a path");
        let mut other = json!({ "id": "c-1" });
        assert_eq!(leave_out(&mut other, &one, &belong), None);
    }
}
