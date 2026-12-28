// SPDX-License-Identifier: Apache-2.0
//! Reads the packed bundle: everything of a catalog folder in one object of JSON, compressed.

use std::collections::BTreeMap;
use std::io::Read;

use ruzstd::decoding::StreamingDecoder;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::value::RawValue;

use crate::assistant_pack::packed_pack;
use crate::read::{field_of, has_kind, keep};
use crate::{
    Area, Catalog, Destination, Example, FORMAT, Job, Problem, Provider, Recipe, Skill, Tool,
};

/// The most bytes a bundle may unpack to.
pub const LARGEST_BUNDLE: u64 = 64 * 1024 * 1024;

/// A bundle that was read. An entry that a newer catalog writes in a way this crate does not know is left out, with a problem.
#[derive(Debug, Clone, PartialEq)]
pub struct Bundle {
    /// What it holds.
    pub catalog: Catalog,
    /// The entries that are missing from it.
    pub problems: Vec<Problem>,
}

/// Why a bundle cannot be read at all.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BundleError {
    /// It cannot be unpacked.
    #[error("the catalog cannot be unpacked: {0}")]
    NotPacked(String),
    /// It is too large.
    #[error("the catalog unpacks to more than {} MB", LARGEST_BUNDLE / 1024 / 1024)]
    TooLarge,
    /// It does not hold a catalog.
    #[error("the catalog cannot be read: {0}")]
    NotCatalog(String),
    /// It is written in another version of the format.
    #[error("the catalog has format {0}, this version of Pinler reads format {FORMAT}")]
    OtherFormat(u32),
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Packed<'a> {
    format: u32,
    version: String,
    #[serde(borrow, default)]
    areas: Vec<&'a RawValue>,
    #[serde(borrow, default)]
    jobs: Vec<&'a RawValue>,
    #[serde(borrow, default)]
    providers: Vec<&'a RawValue>,
    #[serde(borrow, default)]
    tools: Vec<&'a RawValue>,
    #[serde(borrow, default)]
    examples: BTreeMap<String, &'a RawValue>,
    #[serde(borrow, default)]
    destinations: Vec<&'a RawValue>,
    #[serde(borrow, default)]
    recipes: Vec<&'a RawValue>,
    #[serde(borrow, default)]
    skills: Vec<&'a RawValue>,
    #[serde(borrow, default)]
    assistant_packs: Vec<&'a RawValue>,
}

/// Reads a packed bundle.
pub fn read_bundle(packed: &[u8]) -> Result<Bundle, BundleError> {
    let text = unpack(packed)?;
    let packed: Packed<'_> =
        serde_json::from_str(&text).map_err(|error| BundleError::NotCatalog(error.to_string()))?;
    if packed.format != FORMAT {
        return Err(BundleError::OtherFormat(packed.format));
    }
    let mut problems = Vec::new();
    let mut catalog = Catalog {
        version: Some(packed.version),
        ..Catalog::default()
    };
    take(
        &mut catalog.areas,
        "areas",
        packed.areas,
        &mut problems,
        |area: &Area| area.id.clone(),
    );
    take(
        &mut catalog.jobs,
        "jobs",
        packed.jobs,
        &mut problems,
        |job: &Job| job.id.clone(),
    );
    take(
        &mut catalog.providers,
        "providers",
        packed.providers,
        &mut problems,
        |one: &Provider| one.id.clone(),
    );
    take(
        &mut catalog.tools,
        "tools",
        packed.tools,
        &mut problems,
        |tool: &Tool| tool.id.clone(),
    );
    take(
        &mut catalog.destinations,
        "destinations",
        packed.destinations,
        &mut problems,
        |one: &Destination| one.id.clone(),
    );
    take(
        &mut catalog.recipes,
        "recipes",
        packed.recipes,
        &mut problems,
        |one: &Recipe| one.id.clone(),
    );
    take(
        &mut catalog.skills,
        "skills",
        packed.skills,
        &mut problems,
        |skill: &Skill| skill.id.clone(),
    );
    for raw in packed.assistant_packs {
        let place = format!("assistant-packs/{}", name_in(raw));
        let taken = packed_pack(&place, raw.get()).and_then(|pack| {
            let packs = &mut catalog.assistant_packs;
            keep(packs, &place, pack.id.clone(), pack)
        });
        problems.extend(taken.err());
    }
    for (path, raw) in packed.examples {
        match entry::<Example>(&path, raw) {
            Ok(example) => drop(catalog.examples.insert(path, example)),
            Err(problem) => problems.push(problem),
        }
    }
    drop_unknown_versions(&mut catalog, &mut problems);
    Ok(Bundle { catalog, problems })
}

fn unpack(packed: &[u8]) -> Result<String, BundleError> {
    let not_packed = |log: String| BundleError::NotPacked(log);
    let decoder = StreamingDecoder::new(packed).map_err(|error| not_packed(error.to_string()))?;
    let mut text = String::new();
    let mut limited = decoder.take(LARGEST_BUNDLE + 1);
    let read = limited.read_to_string(&mut text);
    let size = read.map_err(|error| not_packed(error.to_string()))?;
    if size as u64 > LARGEST_BUNDLE {
        return Err(BundleError::TooLarge);
    }
    Ok(text)
}

fn take<T: DeserializeOwned>(
    all: &mut BTreeMap<String, T>,
    list: &str,
    entries: Vec<&RawValue>,
    problems: &mut Vec<Problem>,
    id_of: fn(&T) -> String,
) {
    for raw in entries {
        let place = format!("{list}/{}", name_in(raw));
        let taken =
            entry::<T>(&place, raw).and_then(|value| keep(all, &place, id_of(&value), value));
        problems.extend(taken.err());
    }
}

fn entry<T: DeserializeOwned>(place: &str, raw: &RawValue) -> Result<T, Problem> {
    let mut json = serde_json::Deserializer::from_str(raw.get());
    serde_path_to_error::deserialize(&mut json).map_err(|error| {
        let field = error.path().to_string();
        Problem::at(place, field_of(&field), error.into_inner().to_string())
    })
}

/// The name of an entry, for a problem about it.
fn name_in(raw: &RawValue) -> String {
    #[derive(Deserialize)]
    struct Head {
        id: String,
    }
    let head: Result<Head, _> = serde_json::from_str(raw.get());
    head.map_or_else(|_| "an entry without a name".to_owned(), |head| head.id)
}

/// Leaves out what is written in a version of its kind that this crate does not know.
fn drop_unknown_versions(catalog: &mut Catalog, problems: &mut Vec<Problem>) {
    catalog.providers.retain(|id, provider| {
        let known = has_kind(
            &format!("providers/{id}"),
            "provider",
            &provider.kind,
            provider.version,
        );
        known.map_err(|problem| problems.push(problem)).is_ok()
    });
    catalog.tools.retain(|id, tool| {
        let known = has_kind(&format!("tools/{id}"), "tool", &tool.kind, tool.version);
        known.map_err(|problem| problems.push(problem)).is_ok()
    });
    catalog.recipes.retain(|id, recipe| {
        let known = has_kind(
            &format!("recipes/{id}"),
            "recipe",
            &recipe.kind,
            recipe.version,
        );
        known.map_err(|problem| problems.push(problem)).is_ok()
    });
}
