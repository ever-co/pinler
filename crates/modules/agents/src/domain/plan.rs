// SPDX-License-Identifier: Apache-2.0
//! Whether an assistant may do a plan: against its list, against what the abilities say of themselves, and against the
//! limits. What a plan has to follow by itself is in [`Plan::problems`], and both are said at the step.

use ever_pinler_agents_api::{AbilityKind, Plan, PlanStep, StepWork, Usd};
use ever_pinler_core::name::DeclName;
use ever_pinler_core::problem::FieldProblem;

use super::cost::questions_of;
use super::limits::Limits;
use super::list::Abilities;
use super::reach::{SideDoor, side_door};

/// Everything that keeps a plan from running, each with a whole sentence. A path such as `steps.2` counts from 0, a sentence
/// from 1.
#[must_use]
pub fn check(plan: &Plan, abilities: &Abilities, limits: &Limits) -> Vec<FieldProblem> {
    let mut found = plan.problems();
    for (at, step) in plan.steps.iter().enumerate() {
        let sentences = sentences_of(plan, at, step, abilities);
        found.extend(sentences.into_iter().map(|message| FieldProblem {
            path: format!("steps.{at}"),
            message,
        }));
    }
    found.extend(too_long(plan, limits).map(|message| FieldProblem {
        path: "steps".to_owned(),
        message,
    }));
    found
}

fn sentences_of(plan: &Plan, at: usize, step: &PlanStep, abilities: &Abilities) -> Vec<String> {
    let number = at + 1;
    match step.work() {
        Some(StepWork::Uses(name)) => {
            let Some(ability) = abilities.listed(name) else {
                return vec![not_there(number, name, abilities)];
            };
            let mut found = Vec::new();
            let narrowed = ability.narrowed_by.as_ref();
            if let Some(narrowed) = narrowed.filter(|one| step.with.contains_key(&one.input)) {
                found.push(format!(
                    "Step {number} sets {}. What it may look at is chosen on the list of the assistant and not in the plan.",
                    narrowed.input
                ));
            }
            let spends = ability.kind == AbilityKind::Spends;
            match step.most_usd.map(Usd::micros) {
                None | Some(0) if spends => found.push(format!(
                    "Step {number} asks a service that costs money, so it has to say how much at most."
                )),
                Some(_) if !spends => found.push(format!(
                    "Step {number} asks no service that costs money, so it has no most-usd."
                )),
                _ => {}
            }
            found.extend(side_door(plan, at, abilities).map(|door| words_of(number, door)));
            found
        }
        Some(StepWork::Waits(_)) => {
            let Some(name) = &step.opens else {
                return Vec::new();
            };
            match abilities.listed(name) {
                None => vec![not_there(number, name, abilities)],
                Some(ability) if ability.opens.is_none() => vec![format!(
                    "Step {number} is for a person, and “{}” has no page where they could do it.",
                    ability.words
                )],
                Some(_) => Vec::new(),
            }
        }
        Some(StepWork::Thinks) | None => Vec::new(),
    }
}

fn not_there(number: usize, name: &DeclName, abilities: &Abilities) -> String {
    match abilities.known(name) {
        Some(ability) => format!(
            "Step {number} needs “{}”, which is not on the list of the assistant.",
            ability.words
        ),
        None => format!("Step {number} needs {name}, which this Pinler does not have."),
    }
}

fn words_of(number: usize, door: SideDoor) -> String {
    match door {
        SideDoor::OwnWords { read_by } => format!(
            "Step {number} would take what step {read_by} read about people out of Pinler. Take it out, or do step {number} \
             yourself."
        ),
        SideDoor::OwnPages { read_by } => format!(
            "Step {number} would open pages with what step {read_by} read about people. Let it keep topics only."
        ),
    }
}

/// The sentences for a plan that cannot end inside the counts of a run.
fn too_long(plan: &Plan, limits: &Limits) -> impl Iterator<Item = String> {
    let sum =
        |of: &dyn Fn(&PlanStep) -> u32| plan.steps.iter().map(of).fold(0, u32::saturating_add);
    let questions = sum(&|step| questions_of(step, limits));
    let calls = sum(&|step| match step.work() {
        Some(StepWork::Uses(_)) => step.times(),
        _ => 0,
    });
    let table = [
        (questions, limits.run.questions, "asks a model"),
        (calls, limits.run.calls, "uses its abilities"),
    ];
    let over = table.into_iter().filter(|(needs, most, _)| needs > most);
    over.map(|(needs, most, what)| {
        format!(
            "This plan {what} up to {needs} times, and a run may do that {most} times. Take a step out, or lower how much \
             the steps do."
        )
    })
}
