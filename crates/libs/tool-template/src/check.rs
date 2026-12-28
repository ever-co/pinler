// SPDX-License-Identifier: Apache-2.0
//! Checks files with the engine that runs them: every text and every expression can be read, asks only for what is there, and
//! every example gives what it shows.

use std::collections::BTreeSet;

use ever_pinler_catalog_api::{
    self as catalog, Catalog, Job, Problem, Provider, Recipe, Runs, Step, Tool,
};

use crate::credentials::PreparedSend;
use crate::play::{Played, play, play_empty};
use crate::shape::{Shape, read_expression};
use crate::template::{Template, TemplateError};
use crate::tool::PreparedTool;
use crate::words::with_word_lists;

/// Every problem of a catalog.
#[must_use]
pub fn check_catalog(catalog: &Catalog) -> Vec<Problem> {
    let mut problems = catalog::check(catalog);
    for (id, provider) in &catalog.providers {
        let file = format!("providers/{id}/provider.yaml");
        problems.extend(connection_problems(&file, provider));
    }
    for tool in catalog.tools.values() {
        let name = tool.id.split_once('.').map_or("", |(_, name)| name);
        let file = format!("providers/{}/tools/{name}.yaml", tool.provider());
        let Some(provider) = catalog.provider_of(tool) else {
            continue;
        };
        let job = catalog.job_of(tool);
        let job = job.as_deref();
        let found = engine_problems(&file, tool, provider, job);
        if found.is_empty() {
            problems.extend(example_problems(catalog, tool, provider, job));
        }
        problems.extend(found);
    }
    for recipe in catalog.recipes.values() {
        let file = format!("recipes/{}/recipe.yaml", recipe.id);
        problems.extend(recipe_problems(&file, recipe));
    }
    problems.sort();
    problems
}

/// The problems of the file of one service.
#[must_use]
pub fn check_provider(file: &str, provider: &Provider) -> Vec<Problem> {
    let mut problems = catalog::check_provider(file, provider);
    problems.extend(connection_problems(file, provider));
    problems
}

/// The problems of the file of one tool, without its example.
#[must_use]
pub fn check_tool(file: &str, tool: &Tool, provider: &Provider, job: Option<&Job>) -> Vec<Problem> {
    let mut problems = catalog::check_tool(file, tool, provider);
    problems.extend(engine_problems(file, tool, provider, job));
    problems
}

/// A connection sends only what its form asks for, and an origin holds no secret.
fn connection_problems(file: &str, provider: &Provider) -> Vec<Problem> {
    let mut problems = Vec::new();
    let mut known: BTreeSet<&str> = BTreeSet::new();
    known.extend(provider.access.fields.iter().map(|field| field.id.as_str()));
    if provider.access.oauth.is_some() {
        known.insert("token");
    }
    match PreparedSend::read_all(&provider.access.send) {
        Ok(sends) => {
            let names = sends.iter().flat_map(PreparedSend::names);
            let unknown = names.filter(|name| !known.contains(name));
            problems.extend(unknown.map(|name| {
                let message = format!("asks for {name}, which is no field");
                Problem::at(file, "access.send", message)
            }));
        }
        Err(error) => problems.push(Problem::at(file, "access.send", error.to_string())),
    }
    match Template::read(&provider.origin) {
        Ok(origin) => {
            let names = origin
                .names()
                .filter_map(|name| open_field_problem(provider, name));
            problems.extend(names.map(|message| Problem::at(file, "origin", message)));
        }
        Err(error) => problems.push(Problem::at(file, "origin", error.to_string())),
    }
    problems
}

/// Why this name cannot stand in a host, or nothing.
fn open_field_problem(provider: &Provider, name: &str) -> Option<String> {
    let id = name.strip_prefix("access.");
    let mut fields = provider.access.fields.iter();
    let field = id.and_then(|id| fields.find(|field| field.id == id));
    let Some(field) = field else {
        return Some(format!("asks for {name}, which is no field"));
    };
    if field.secret {
        return Some(format!("holds the secret field {}", field.id));
    }
    let is_bound = field.pattern.is_some() || !field.options.is_empty() || field.format.is_some();
    (!is_bound).then(|| format!("needs a pattern or options for the field {}", field.id))
}

fn engine_problems(
    file: &str,
    tool: &Tool,
    provider: &Provider,
    job: Option<&Job>,
) -> Vec<Problem> {
    if tool.runs != Runs::Http {
        let tool = match with_word_lists(tool, &provider.words) {
            Ok(tool) => tool,
            Err(error) => return vec![Problem::at(file, "answer.job", error.to_string())],
        };
        let shape = tool.answer.job.as_ref().map(Shape::of_answer);
        let error = shape.and_then(Result::err);
        let problem = error.map(|error| Problem::at(file, "answer.job", error.to_string()));
        return problem.into_iter().collect();
    }
    let prepared = match PreparedTool::read(provider, tool, job) {
        Ok(prepared) => prepared,
        Err(errors) => {
            let errors = errors.into_iter();
            let problems =
                errors.map(|(field, error)| Problem::at(file, &field, error.to_string()));
            return problems.collect();
        }
    };
    let asked: BTreeSet<String> = prepared.names().into_iter().collect();
    let unknown = asked
        .iter()
        .filter(|name| !is_offered(tool, provider, name));
    let mut problems: Vec<Problem> = unknown
        .map(|name| {
            let message = format!("asks for {name}, which no input and no open field gives");
            Problem::at(file, "request", message)
        })
        .collect();
    problems.extend(host_problems(file, tool));
    problems
}

fn is_offered(tool: &Tool, provider: &Provider, name: &str) -> bool {
    let mut names = name.split('.');
    match (names.next(), names.next(), names.next()) {
        (Some("id"), None, None) => tool.wait.is_some(),
        (Some("input"), Some(input), _) => tool.input.properties.contains(input),
        (Some("access"), Some(id), None) => {
            let mut fields = provider.access.fields.iter();
            fields.any(|field| field.id == id && !field.secret)
        }
        _ => false,
    }
}

/// An input that decides which host is called has to say what it looks like.
fn host_problems(file: &str, tool: &Tool) -> Vec<Problem> {
    let origin = tool
        .request
        .as_ref()
        .and_then(|request| request.origin.as_deref());
    let Some(Ok(origin)) = origin.map(Template::read) else {
        return Vec::new();
    };
    let names = origin
        .names()
        .filter_map(|name| name.strip_prefix("input."));
    let unbound = names.filter(|name| {
        let field = tool.input.properties.get(name);
        field.is_none_or(|field| field.pattern.is_none() && field.choices.is_empty())
    });
    let problems = unbound.map(|name| {
        let message = format!("needs a pattern for the input {name}");
        Problem::at(file, "request.origin", message)
    });
    problems.collect()
}

fn example_problems(
    catalog: &Catalog,
    tool: &Tool,
    provider: &Provider,
    job: Option<&Job>,
) -> Vec<Problem> {
    type Player = fn(&Provider, &Tool, Option<&Job>, &catalog::Example) -> Played;
    if tool.runs != Runs::Http {
        return Vec::new();
    }
    let players: [(&Option<String>, Player); 2] =
        [(&tool.example, play), (&tool.empty_example, play_empty)];
    let mut problems = Vec::new();
    for (path, player) in players {
        let Some(path) = path else {
            continue;
        };
        if let Some(example) = catalog.examples.get(path) {
            let played = player(provider, tool, job, example);
            let found = played.problems.into_iter();
            problems.extend(found.map(|message| Problem::of_file(path, message)));
        }
    }
    problems
}

/// Every step asks only for the input and for steps before it.
fn recipe_problems(file: &str, recipe: &Recipe) -> Vec<Problem> {
    let mut problems = Vec::new();
    let mut known: BTreeSet<String> = BTreeSet::from(["input".to_owned()]);
    for step in &recipe.steps {
        let place = format!("steps.{}", step.id);
        match step_names(step) {
            Ok(names) => {
                let mut known = known.clone();
                let each_source = step.each.as_deref().map(source_of);
                if step.each.is_some() {
                    known.insert("item".to_owned());
                }
                let names = names.iter().map(String::as_str).chain(each_source);
                for name in names {
                    if let Some(message) = step_problem(recipe, &known, name) {
                        problems.push(Problem::at(file, &place, message));
                    }
                }
            }
            Err(error) => problems.push(Problem::at(file, &place, error.to_string())),
        }
        known.insert(step.id.clone());
    }
    let rows = recipe.result.rows.as_str();
    if let Err(error) = read_expression(rows) {
        problems.push(Problem::at(file, "result.rows", error.to_string()));
    } else if !recipe.steps.iter().any(|step| step.id == source_of(rows)) {
        let message = format!("starts with {}, which is no step", source_of(rows));
        problems.push(Problem::at(file, "result.rows", message));
    }
    problems
}

/// The first name of an expression.
fn source_of(expression: &str) -> &str {
    let end = expression.find(['.', '[', ' ', '|']);
    &expression[..end.unwrap_or(expression.len())]
}

fn step_names(step: &Step) -> Result<Vec<String>, TemplateError> {
    let mut names = Vec::new();
    for (_, value) in step.with.iter() {
        Shape::of_request(value)?.add_names(&mut names);
    }
    for text in [&step.each, &step.when].into_iter().flatten() {
        names.extend(read_expression(text)?.members_of("input"));
    }
    Ok(names)
}

fn step_problem(recipe: &Recipe, known: &BTreeSet<String>, name: &str) -> Option<String> {
    let mut names = name.split('.');
    let source = names.next().unwrap_or_default();
    if !known.contains(source) {
        return Some(format!("asks for {name} before it is there"));
    }
    let input = names.next().filter(|_| source == "input")?;
    let is_there = recipe.input.properties.contains(input);
    (!is_there).then(|| format!("asks for {name}, which is no input"))
}
