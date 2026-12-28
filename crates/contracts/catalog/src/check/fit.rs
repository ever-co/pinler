// SPDX-License-Identifier: Apache-2.0

use super::Report;
use crate::{FieldKind, Gives, Job, Runs, Tool};

/// A tool that does a job speaks the language of the job: the same names go in, the same names come out.
pub(super) fn check(tool: &Tool, job: &Job, notes: &mut Report) {
    let is_same_effect = tool.effect == job.effect;
    notes.add_unless(
        is_same_effect,
        "effect",
        format!("is another one than in {}", job.id),
    );
    let says_personal = tool.personal || !job.personal;
    let message = format!("{} is about people, so the tool says so too", job.id);
    notes.add_unless(says_personal, "personal", message);
    check_input(tool, job, notes);
    if tool.runs == Runs::Http {
        check_answer(tool, job, notes);
    }
}

fn check_input(tool: &Tool, job: &Job, notes: &mut Report) {
    let offered = &job.input.properties;
    for name in &tool.input.required {
        let message = format!("requires {name}, which {} never gives", job.id);
        notes.add_unless(offered.contains(name), "input", message);
    }
    for (name, field) in tool.input.properties.iter() {
        let Some(given) = offered.get(name) else {
            continue;
        };
        let is_same = alike(given.kind) == alike(field.kind);
        let message = format!("is of another kind in {}", job.id);
        notes.add_unless(is_same, &format!("input.{name}"), message);
    }
}

const fn alike(kind: FieldKind) -> FieldKind {
    match kind {
        FieldKind::Integer => FieldKind::Number,
        other => other,
    }
}

fn check_answer(tool: &Tool, job: &Job, notes: &mut Report) {
    let has_rows = tool.answer.rows.is_some();
    match job.gives {
        Gives::List => notes.add_unless(
            has_rows,
            "answer.rows",
            format!("is missing, {} gives a list", job.id),
        ),
        Gives::One => notes.add_unless(
            !has_rows,
            "answer.rows",
            format!("has no place, {} gives one result", job.id),
        ),
    }
    let Some(answer) = tool
        .answer
        .job
        .as_ref()
        .and_then(|answer| answer.as_object())
    else {
        notes.add("answer.job", "is missing");
        return;
    };
    if answer.contains_key("$from") {
        return;
    }
    for name in answer.keys() {
        let is_known = job.output.properties.contains(name);
        let message = format!("gives {name}, which {} does not have", job.id);
        notes.add_unless(is_known, "answer.job", message);
    }
    for name in &job.output.required {
        let message = format!("does not give {name}, which {} needs", job.id);
        notes.add_unless(answer.contains_key(name), "answer.job", message);
    }
}
