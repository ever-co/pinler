// SPDX-License-Identifier: Apache-2.0
//! Reads files. Every problem names its file and, where there is one, the field.

use std::collections::BTreeMap;

use serde::de::DeserializeOwned;
use serde_saphyr::{MergeKeyPolicy, Options};

use crate::{
    Area, Catalog, Destination, Example, FORMAT, JobsFile, Problem, Provider, Recipe, Skill, Tool,
    read_assistant_pack,
};

/// The most bytes of one file. A ready assistant has a smaller limit of its own.
pub const LARGEST_FILE: usize = 256 * 1024;

/// Reads the files of a catalog folder. A path is written from that folder with `/` between its parts. Paths that belong to
/// no kind of file are left alone. A file with a problem is missing from the result, the others are there.
#[must_use]
pub fn read_files(files: impl IntoIterator<Item = (String, String)>) -> (Catalog, Vec<Problem>) {
    let mut reader = Reader::default();
    for (path, text) in files {
        if let Err(problem) = reader.take(&path, &text) {
            reader.problems.push(problem);
        }
    }
    reader.finish()
}

/// Reads the file of one service.
pub fn read_provider(path: &str, text: &str) -> Result<Provider, Problem> {
    let provider: Provider = yaml(path, text)?;
    has_kind(path, "provider", &provider.kind, provider.version)?;
    Ok(provider)
}

/// Reads the file of one tool.
pub fn read_tool(path: &str, text: &str) -> Result<Tool, Problem> {
    let tool: Tool = yaml(path, text)?;
    has_kind(path, "tool", &tool.kind, tool.version)?;
    Ok(tool)
}

#[derive(Default)]
struct Reader {
    catalog: Catalog,
    recipe_skills: BTreeMap<String, String>,
    problems: Vec<Problem>,
}

impl Reader {
    fn take(&mut self, path: &str, text: &str) -> Result<(), Problem> {
        let parts: Vec<&str> = path.split('/').collect();
        match parts.as_slice() {
            ["jobs", file] if is_yaml(file) => self.take_jobs(path, text),
            ["providers", _, "provider.yaml"] => {
                let provider = read_provider(path, text)?;
                let id = provider.id.clone();
                belongs(path, &id, &format!("providers/{id}/provider.yaml"))?;
                keep(&mut self.catalog.providers, path, id, provider)
            }
            ["providers", _, "tools", file] if is_yaml(file) => {
                let tool = read_tool(path, text)?;
                let id = tool.id.clone();
                let name = id.split_once('.').map_or("", |(_, name)| name);
                let home = format!("providers/{}/tools/{name}.yaml", tool.provider());
                belongs(path, &id, &home)?;
                keep(&mut self.catalog.tools, path, id, tool)
            }
            ["examples", _, file] if is_json(file) => {
                let example: Example = json(path, text)?;
                keep(&mut self.catalog.examples, path, path.to_owned(), example)
            }
            ["destinations", _, file] if is_json(file) => {
                let destination: Destination = json(path, text)?;
                let id = destination.id.clone();
                keep(&mut self.catalog.destinations, path, id, destination)
            }
            ["recipes", _, "recipe.yaml"] => {
                let recipe: Recipe = yaml(path, text)?;
                has_kind(path, "recipe", &recipe.kind, recipe.version)?;
                let id = recipe.id.clone();
                belongs(path, &id, &format!("recipes/{id}/recipe.yaml"))?;
                keep(&mut self.catalog.recipes, path, id, recipe)
            }
            ["recipes", id, "SKILL.md"] => {
                self.recipe_skills.insert((*id).to_owned(), text.to_owned());
                Ok(())
            }
            ["skills", id, "SKILL.md"] => {
                let skill = Skill {
                    id: (*id).to_owned(),
                    text: text.to_owned(),
                };
                keep(&mut self.catalog.skills, path, skill.id.clone(), skill)
            }
            ["assistant-packs", _, "pack.yaml"] => {
                let pack = read_assistant_pack(path, text)?;
                let id = pack.id.clone();
                belongs(path, &id, &format!("assistant-packs/{id}/pack.yaml"))?;
                keep(&mut self.catalog.assistant_packs, path, id, pack)
            }
            _ => Ok(()),
        }
    }

    fn take_jobs(&mut self, path: &str, text: &str) -> Result<(), Problem> {
        let file: JobsFile = yaml(path, text)?;
        has_kind(path, "jobs", &file.kind, file.version)?;
        belongs(path, &file.area, &format!("jobs/{}.yaml", file.area))?;
        let area = Area {
            id: file.area.clone(),
            title: file.title,
            about: file.about,
        };
        keep(&mut self.catalog.areas, path, file.area.clone(), area)?;
        for mut job in file.jobs {
            job.area.clone_from(&file.area);
            keep(&mut self.catalog.jobs, path, job.id.clone(), job)?;
        }
        Ok(())
    }

    fn finish(mut self) -> (Catalog, Vec<Problem>) {
        for (id, text) in self.recipe_skills {
            if let Some(recipe) = self.catalog.recipes.get_mut(&id) {
                recipe.skill = Some(text);
            } else {
                let path = format!("recipes/{id}/SKILL.md");
                self.problems
                    .push(Problem::of_file(path, "has no sound recipe.yaml beside it"));
            }
        }
        (self.catalog, self.problems)
    }
}

fn is_yaml(file: &str) -> bool {
    ends_in(file, "yaml")
}

fn is_json(file: &str) -> bool {
    ends_in(file, "json")
}

fn ends_in(file: &str, wanted: &str) -> bool {
    let ending = file.rsplit_once('.').map(|(_, ending)| ending);
    ending.is_some_and(|ending| ending.eq_ignore_ascii_case(wanted))
}

fn belongs(path: &str, id: &str, home: &str) -> Result<(), Problem> {
    if path == home {
        return Ok(());
    }
    Err(Problem::of_file(path, format!("{id} belongs in {home}")))
}

pub(crate) fn keep<T>(
    all: &mut BTreeMap<String, T>,
    path: &str,
    id: String,
    value: T,
) -> Result<(), Problem> {
    if all.contains_key(&id) {
        return Err(Problem::of_file(
            path,
            format!("the name {id} is used twice"),
        ));
    }
    all.insert(id, value);
    Ok(())
}

pub(crate) fn has_kind(path: &str, wanted: &str, kind: &str, version: u32) -> Result<(), Problem> {
    if kind != wanted {
        let message = format!("must be {wanted} in this place, not {kind}");
        return Err(Problem::at(path, "kind", message));
    }
    if version != FORMAT {
        let message = format!("must be {FORMAT}, version {version} is not known here");
        return Err(Problem::at(path, "version", message));
    }
    Ok(())
}

pub(crate) fn is_smaller_than(largest: usize, path: &str, text: &str) -> Result<(), Problem> {
    if text.len() <= largest {
        return Ok(());
    }
    let message = format!("is larger than {} KB", largest / 1024);
    Err(Problem::of_file(path, message))
}

pub(crate) fn yaml<T: DeserializeOwned>(path: &str, text: &str) -> Result<T, Problem> {
    is_smaller_than(LARGEST_FILE, path, text)?;
    let mut options = Options::default();
    options.merge_keys = MergeKeyPolicy::Error;
    options.strict_booleans = true;
    options.allow_numeric_underscores = false;
    options.with_snippet = false;
    let mut field = String::new();
    let read = serde_saphyr::with_deserializer_from_str_with_options(text, options, |yaml| {
        serde_path_to_error::deserialize(yaml).map_err(|error| {
            field = error.path().to_string();
            error.into_inner()
        })
    });
    read.map_err(|error| Problem::at(path, field_of(&field), error.to_string()))
}

fn json<T: DeserializeOwned>(path: &str, text: &str) -> Result<T, Problem> {
    is_smaller_than(LARGEST_FILE, path, text)?;
    let mut json = serde_json::Deserializer::from_str(text);
    let read = serde_path_to_error::deserialize(&mut json);
    let value = read.map_err(|error| {
        let field = error.path().to_string();
        Problem::at(path, field_of(&field), error.into_inner().to_string())
    })?;
    let end = json.end();
    end.map_err(|error| Problem::of_file(path, error.to_string()))?;
    Ok(value)
}

/// A dot alone and a question mark stand for the whole file.
pub(crate) fn field_of(path: &str) -> &str {
    if matches!(path, "." | "?") { "" } else { path }
}
