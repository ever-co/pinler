// SPDX-License-Identifier: Apache-2.0

use std::collections::BTreeSet;

use super::fields::{self, is_name};
use super::{Report, check_words, is_word_id};
use crate::{Catalog, Fields, Recipe, Step};

/// The most entries one step may run for, so a recipe cannot start thousands of paid calls.
const MOST_RUNS: u32 = 1_000;

pub(super) fn check(recipe: &Recipe, catalog: &Catalog, notes: &mut Report) {
    let message = "must be small letters and digits with - between words";
    notes.add_unless(is_word_id(&recipe.id), "id", message);
    check_words(&recipe.title, &recipe.about, "", notes);
    fields::check(&recipe.input, "input", notes);
    let count = recipe.steps.len();
    notes.add_unless((1..=20).contains(&count), "steps", "must be 1 to 20");
    let mut taken = BTreeSet::from(["input", "item"]);
    for step in &recipe.steps {
        let place = format!("steps.{}", step.id);
        notes.add_unless(
            is_name(&step.id),
            &place,
            "is no name, write it as findPeople",
        );
        notes.add_unless(taken.insert(&step.id), &place, "is a name that is taken");
        check_step(step, catalog, &place, notes);
    }
    for (name, step) in recipe.result.join.iter() {
        let mut steps = recipe.steps.iter();
        let runs_each = steps.any(|one| one.id == *step && one.each.is_some());
        let message = format!("{step} is no step with each");
        notes.add_unless(runs_each, &format!("result.join.{name}"), message);
    }
}

fn check_step(step: &Step, catalog: &Catalog, place: &str, notes: &mut Report) {
    let message = "has each and most together or neither";
    notes.add_unless(step.each.is_some() == step.most.is_some(), place, message);
    let is_in_reach = step.most.is_none_or(|most| (1..=MOST_RUNS).contains(&most));
    notes.add_unless(is_in_reach, place, format!("most must be 1 to {MOST_RUNS}"));
    let (name, input) = match (&step.job, &step.tool) {
        (Some(job), None) => (job, catalog.jobs.get(job).map(|job| &job.input)),
        (None, Some(tool)) => (tool, catalog.tools.get(tool).map(|tool| &tool.input)),
        _ => {
            notes.add(place, "names a job or a tool, one of them");
            return;
        }
    };
    match input {
        Some(input) => check_given(step, name, input, place, notes),
        None => notes.add(place, format!("{name} is not in the catalog")),
    }
}

fn check_given(step: &Step, name: &str, input: &Fields, place: &str, notes: &mut Report) {
    for given in step.with.names() {
        let is_taken = input.properties.contains(given);
        notes.add_unless(
            is_taken,
            place,
            format!("gives {given}, which {name} does not take"),
        );
    }
    for needed in &input.required {
        let is_given = step.with.contains(needed);
        notes.add_unless(
            is_given,
            place,
            format!("does not give {needed}, which {name} needs"),
        );
    }
}
