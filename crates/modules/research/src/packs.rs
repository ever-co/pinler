// SPDX-License-Identifier: Apache-2.0
//! Research packs: the checks an industry or a locale usually follows, which a project puts on its watchlist at once.
//! Two come with the server, and an operator adds more as JSON files. A text of a check may name a field of the
//! project, as in `{{domain}} return policy`.

mod read;
mod template;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use ever_pinler_core::env::DeclaredEnv;
use ever_pinler_plugin_api::manifest::Offer;
use ever_pinler_plugin_api::settings::{Choices, Field, FieldKind};
use ever_pinler_projects_api::Project;
use serde::Serialize;
use serde_json::{Map, Number, Value};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::named_id::named_id;
use crate::views::WatchKind;
use template::Template;

/// The variable with the files of the operator: absolute paths, separated by commas.
pub(crate) const SETTING: &str = "PINLER_RESEARCH_PACK_FILES";

const NOT_ABSOLUTE: &str = "Research pack files require absolute paths.";

/// The packs every installation has.
const BUILT_IN: [&str; 2] = [
    include_str!("packs/retail-discovery.json"),
    include_str!("packs/search-es.json"),
];

/// What a pack is made for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = PackCategory)]
pub(crate) enum Category {
    Industry,
    Locale,
}

/// A pack, checked when it was read.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Pack {
    pub(crate) id: String,
    pub(crate) revision: u32,
    pub(crate) name: String,
    pub(crate) description: String,
    pub(crate) category: Category,
    /// The country it is made for.
    pub(crate) market: Option<String>,
    /// The language it is made for, with or without a country.
    pub(crate) language: Option<String>,
    pub(crate) checks: Vec<Check>,
    /// The file of the operator it comes from.
    pub(crate) file: Option<String>,
}

/// One check of a pack.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Check {
    id: String,
    name: Template,
    pub(crate) kind: WatchKind,
    pub(crate) provider: String,
    pub(crate) capability: String,
    input: Vec<(String, Given)>,
}

/// A value of the input of a check.
#[derive(Debug, Clone, PartialEq)]
enum Given {
    Text(Template),
    Number(Number),
}

/// A check with the fields of a project filled in.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Resolved {
    /// The id its row of the watchlist has, so saving the pack again finds it.
    pub(crate) id: Uuid,
    pub(crate) name: String,
    pub(crate) input: Map<String, Value>,
}

impl Pack {
    /// Whether it is made for the market and the language of a project. A language without a country fits each.
    pub(crate) fn fits(&self, project: &Project) -> bool {
        let of_market = self.market.as_ref();
        let of_language = self.language.as_ref();
        let spoken = project.language.split('-').next().unwrap_or_default();
        of_market.is_none_or(|market| *market == project.market)
            && of_language
                .is_none_or(|language| *language == project.language || language == spoken)
    }

    /// Why this installation cannot run a check of it, or nothing. `offer` finds the operation of a supplier.
    pub(crate) fn problem<'a>(
        &self,
        offer: impl Fn(&str, &str) -> Option<&'a Offer>,
    ) -> Option<String> {
        let problem = |check: &Check| match offer(&check.provider, &check.capability) {
            None => Some(format!(
                "Unknown provider operation in pack {}: {}",
                self.id, check.id
            )),
            Some(offer) => check.misfit(&self.id, &offer.fields.fields),
        };
        self.checks.iter().find_map(problem)
    }
}

impl Check {
    /// The check for a project.
    pub(crate) fn resolve(&self, pack: &Pack, project: &Project) -> Resolved {
        let value = |given: &Given| match given {
            Given::Text(template) => Value::String(template.fill(project)),
            Given::Number(number) => Value::Number(number.clone()),
        };
        let input = self.input.iter();
        let name = format!("pinler/pack/{}/{}", pack.id, self.id);
        Resolved {
            id: named_id(project.id.0, &name),
            name: self.name.fill(project),
            input: input
                .map(|(key, given)| (key.clone(), value(given)))
                .collect(),
        }
    }

    /// Why the input does not fit the form of the operation, or nothing.
    fn misfit(&self, pack: &str, fields: &[Field]) -> Option<String> {
        let field = |key: &str| fields.iter().find(|field| field.name == key);
        let wrong = self
            .input
            .iter()
            .find(|(key, given)| !field(key).is_some_and(|field| takes(field, given)));
        if let Some((key, _)) = wrong {
            return Some(format!("Invalid operation field in pack {pack}: {key}"));
        }
        let given = |field: &Field| self.input.iter().any(|(key, _)| *key == field.name);
        let missing = fields.iter().find(|field| field.required && !given(field));
        missing.map(|field| format!("Missing pack input: {}", field.name))
    }
}

fn takes(field: &Field, given: &Given) -> bool {
    match &field.kind {
        FieldKind::Number { .. } => matches!(given, Given::Number(_)),
        FieldKind::Text { .. } | FieldKind::Textarea { .. } => matches!(given, Given::Text(_)),
        FieldKind::Select { choices } => is_choice(choices, given),
        FieldKind::Switch => false,
    }
}

fn is_choice(choices: &Choices, given: &Given) -> bool {
    match (choices, given) {
        (_, Given::Number(_)) => false,
        (Choices::Fixed(all), Given::Text(text)) => {
            all.iter().any(|choice| choice.value == text.written())
        }
        (Choices::FromHost(_), Given::Text(_)) => true,
    }
}

type Loaded = Result<Arc<Vec<Pack>>, String>;

static READ: LazyLock<Mutex<BTreeMap<String, Loaded>>> = LazyLock::new(Mutex::default);

/// Every pack of the installation, read on the first call. A change of a file counts after a restart.
pub(crate) fn all(env: &DeclaredEnv) -> Loaded {
    let files = env.get(SETTING).unwrap_or_default().to_owned();
    let mut read = READ.lock().unwrap_or_else(PoisonError::into_inner);
    let found = read
        .entry(files)
        .or_insert_with_key(|files| load(files).map(Arc::new));
    found.clone()
}

/// The built-in packs, then those of the files, in their order. The first file that cannot be read, holds no pack or
/// repeats an id stops the reading with its sentence.
fn load(files: &str) -> Result<Vec<Pack>, String> {
    let mut found: Vec<Pack> = Vec::new();
    for text in BUILT_IN {
        found.push(read::pack(text)?);
    }
    let paths = files.split(',').map(str::trim);
    for path in paths.filter(|path| !path.is_empty()) {
        if !Path::new(path).is_absolute() {
            return Err(NOT_ABSOLUTE.to_owned());
        }
        let text = std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))?;
        let pack = read::pack(&text)?;
        if found.iter().any(|known| known.id == pack.id) {
            return Err(format!("Duplicate research pack ID: {}", pack.id));
        }
        let file = Some(path.to_owned());
        found.push(Pack { file, ..pack });
    }
    Ok(found)
}

#[cfg(test)]
mod tests;
