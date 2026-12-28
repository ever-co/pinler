// SPDX-License-Identifier: Apache-2.0
//! What files have to follow beyond their types. Whether an expression can be read and an example gives its answer is checked
//! where tools are run, in the library `tool-template`.

mod fields;
mod fit;
mod provider;
mod recipe;
mod tool;

use std::collections::BTreeSet;

use crate::{Catalog, Job, Problem, Provider, Runs, Tool};

/// Every problem of a catalog: in its files alone, and between them.
#[must_use]
pub fn check(catalog: &Catalog) -> Vec<Problem> {
    let mut report = Report::default();
    for job in catalog.jobs.values() {
        check_job(job, report.of(&job_file(job)));
    }
    for (id, provider) in &catalog.providers {
        let notes = report.of(&format!("providers/{id}/provider.yaml"));
        provider::check(provider, notes);
        check_place(catalog, provider, notes);
    }
    for tool in catalog.tools.values() {
        let notes = report.of(&tool_file(tool));
        match catalog.provider_of(tool) {
            Some(provider) => tool::check(tool, provider, notes),
            None => notes.add(
                "id",
                format!("the service {} has no sound file", tool.provider()),
            ),
        }
        check_job_of(catalog, tool, notes);
        check_examples(catalog, tool, notes);
    }
    for recipe in catalog.recipes.values() {
        let notes = report.of(&format!("recipes/{}/recipe.yaml", recipe.id));
        recipe::check(recipe, catalog, notes);
    }
    for (id, pack) in &catalog.assistant_packs {
        let notes = report.of(&format!("assistant-packs/{id}/pack.yaml"));
        for problem in pack.problems() {
            notes.add(&problem.path, problem.message);
        }
    }
    check_unused_examples(catalog, &mut report);
    report.problems
}

/// The problems of the file of one service on its own.
#[must_use]
pub fn check_provider(file: &str, provider: &Provider) -> Vec<Problem> {
    let mut report = Report::default();
    provider::check(provider, report.of(file));
    report.problems
}

/// The problems of the file of one tool with its service.
#[must_use]
pub fn check_tool(file: &str, tool: &Tool, provider: &Provider) -> Vec<Problem> {
    let mut report = Report::default();
    tool::check(tool, provider, report.of(file));
    report.problems
}

/// Where the file of a tool is.
fn tool_file(tool: &Tool) -> String {
    let name = tool.id.split_once('.').map_or("", |(_, name)| name);
    format!("providers/{}/tools/{name}.yaml", tool.provider())
}

fn job_file(job: &Job) -> String {
    format!("jobs/{}.yaml", job.area)
}

/// Gathers problems, each with the file it belongs to.
#[derive(Default)]
struct Report {
    file: String,
    problems: Vec<Problem>,
}

impl Report {
    /// Everything added after this belongs to this file.
    fn of(&mut self, file: &str) -> &mut Self {
        file.clone_into(&mut self.file);
        self
    }

    fn add(&mut self, field: &str, message: impl Into<String>) {
        self.problems
            .push(Problem::at(self.file.clone(), field, message));
    }

    fn add_unless(&mut self, holds: bool, field: &str, message: impl Into<String>) {
        if !holds {
            self.add(field, message);
        }
    }
}

fn check_job(job: &Job, notes: &mut Report) {
    notes.add_unless(
        is_job_id(&job.id),
        &job.id,
        "is no name of a job, write it as email.find",
    );
    for question in &job.asks {
        let is_question = (8..=160).contains(&question.chars().count());
        notes.add_unless(
            is_question,
            &format!("{}.asks", job.id),
            "must have 8 to 160 characters",
        );
    }
    check_words(&job.title, &job.about, &format!("{}.", job.id), notes);
    fields::check(&job.input, &format!("{}.input", job.id), notes);
    fields::check(&job.output, &format!("{}.output", job.id), notes);
    let names_one = !job.output.required.is_empty();
    let message = "must say what is required, or nobody could tell that nothing was found";
    notes.add_unless(names_one, &format!("{}.output", job.id), message);
}

/// What a service needs of the rest of the catalog.
fn check_place(catalog: &Catalog, provider: &Provider, notes: &mut Report) {
    for area in &provider.areas {
        let is_known = catalog.areas.contains_key(area);
        notes.add_unless(is_known, "areas", format!("{area} has no file in jobs/"));
    }
    let prefix = format!("{}.", provider.id);
    let mut names = catalog.tools.keys();
    let has_tool = names.any(|id| id.starts_with(&prefix));
    notes.add_unless(has_tool, "", "the service has no tool");
    if let Some(probe) = &provider.probe {
        let is_there = catalog.tools.contains_key(&probe.tool);
        notes.add_unless(is_there, "probe.tool", format!("{} is no tool", probe.tool));
    }
}

fn check_job_of(catalog: &Catalog, tool: &Tool, notes: &mut Report) {
    let has_own = tool.gives.is_some() || tool.output.is_some();
    match (&tool.does, has_own) {
        (Some(_), true) => notes.add("does", "stands without gives and output"),
        (None, false) => notes.add("does", "is missing, or gives and output"),
        _ => {}
    }
    if let Some(output) = &tool.output {
        fields::check(output, "output", notes);
    }
    match catalog.job_of(tool) {
        Some(job) => fit::check(tool, &job, notes),
        None if tool.does.is_some() => {
            let does = tool.does.as_deref().unwrap_or_default();
            notes.add("does", format!("{does} is in no file of jobs/"));
        }
        None => notes.add("gives", "and output stand together"),
    }
}

fn check_examples(catalog: &Catalog, tool: &Tool, notes: &mut Report) {
    if tool.runs == Runs::Http && tool.example.is_none() {
        notes.add("example", "is missing");
    }
    let examples = [
        ("example", &tool.example),
        ("emptyExample", &tool.empty_example),
    ];
    for (field, path) in examples {
        let Some(path) = path else {
            continue;
        };
        let is_there = catalog.examples.contains_key(path);
        notes.add_unless(
            is_there,
            field,
            format!("{path} is missing or cannot be read"),
        );
    }
}

fn check_unused_examples(catalog: &Catalog, report: &mut Report) {
    let tools = catalog.tools.values();
    let used = tools.flat_map(|tool| [&tool.example, &tool.empty_example]);
    let used: BTreeSet<&String> = used.flatten().collect();
    for path in catalog.examples.keys() {
        report
            .of(path)
            .add_unless(used.contains(path), "", "no tool names this example");
    }
}

/// Whether this is the name of a service or a recipe: words of small letters and digits with `-` between them.
#[must_use]
pub fn is_word_id(id: &str) -> bool {
    let is_small = |one: char| one.is_ascii_lowercase() || one.is_ascii_digit();
    let is_word = |word: &str| !word.is_empty() && word.chars().all(is_small);
    id.len() <= 60 && id.split('-').all(is_word)
}

/// Whether this is the name of a job: two to four words of small letters with a dot between them.
#[must_use]
pub fn is_job_id(id: &str) -> bool {
    let is_word = |word: &str| !word.is_empty() && word.chars().all(|one| one.is_ascii_lowercase());
    let words = id.split('.').count();
    id.len() <= 80 && (2..=4).contains(&words) && id.split('.').all(is_word)
}

/// Whether this is the name of a tool: the name of its service, a dot and a name of its own.
#[must_use]
pub fn is_tool_id(id: &str) -> bool {
    let parts = id.split_once('.');
    parts.is_some_and(|(provider, name)| is_word_id(provider) && is_word_id(name))
}

fn check_words(title: &str, about: &str, before: &str, notes: &mut Report) {
    let in_range = |text: &str, least: usize, most: usize| {
        let length = text.trim().chars().count();
        (least..=most).contains(&length)
    };
    let is_title = in_range(title, 2, 90);
    notes.add_unless(
        is_title,
        &format!("{before}title"),
        "must have 2 to 90 characters",
    );
    let is_about = in_range(about, 10, 600);
    notes.add_unless(
        is_about,
        &format!("{before}about"),
        "must have 10 to 600 characters",
    );
}

fn check_page(address: &str, field: &str, notes: &mut Report) {
    let page = url::Url::parse(address);
    let is_page = page.is_ok_and(|page| page.scheme() == "https" && page.host().is_some());
    notes.add_unless(is_page, field, format!("{address} is no https address"));
}
