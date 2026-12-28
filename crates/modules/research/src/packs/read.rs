// SPDX-License-Identifier: Apache-2.0
//! Reads a pack from its JSON and checks what the old server checked. A pack that breaks a rule is refused as a whole.

use std::collections::BTreeSet;

use serde::Deserialize;
use serde_json::{Map, Value};

use super::template::{Template, UNKNOWN_FIELD, Wrong};
use super::{Category, Check, Given, Pack};
use crate::views::WatchKind;

const NO_PLACE: &str = "A locale pack requires a language or market.";
const LONGEST_NAME: usize = 160;
const LONGEST_DESCRIPTION: usize = 480;
const LONGEST_ID: usize = 64;
const LONGEST_VALUE: usize = 2_000;
const MOST_CHECKS: usize = 40;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PackFile {
    schema_version: u8,
    id: String,
    revision: u32,
    name: String,
    description: String,
    category: CategoryName,
    market: Option<String>,
    language: Option<String>,
    checks: Vec<CheckFile>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum CategoryName {
    Industry,
    Locale,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CheckFile {
    id: String,
    name: String,
    kind: WatchKind,
    provider_id: String,
    capability: String,
    input: Map<String, Value>,
}

/// The pack in this text, or the sentence that says what is wrong with it.
pub(super) fn pack(text: &str) -> Result<Pack, String> {
    let file: PackFile = serde_json::from_str(text)
        .map_err(|error| format!("This file is no research pack: {error}"))?;
    if let Some(member) = wrong_member(&file) {
        return Err(format!("Invalid {member} in research pack {}.", file.id));
    }
    let category = match file.category {
        CategoryName::Industry => Category::Industry,
        CategoryName::Locale => Category::Locale,
    };
    if category == Category::Locale && file.language.is_none() && file.market.is_none() {
        return Err(NO_PLACE.to_owned());
    }
    let mut used = BTreeSet::new();
    let mut checks = Vec::new();
    for check in file.checks {
        if !used.insert(check.id.clone()) {
            return Err(format!("Duplicate research pack check: {}", check.id));
        }
        checks.push(check_of(&file.id, check)?);
    }
    Ok(Pack {
        id: file.id,
        revision: file.revision,
        name: file.name.trim().to_owned(),
        description: file.description.trim().to_owned(),
        category,
        market: file.market,
        language: file.language,
        checks,
        file: None,
    })
}

fn wrong_member(file: &PackFile) -> Option<&'static str> {
    let is_market = |market: &String| is_country(market);
    let rules = [
        ("schemaVersion", file.schema_version == 1),
        ("id", is_id(&file.id)),
        ("revision", file.revision > 0),
        ("name", is_text(&file.name, LONGEST_NAME)),
        (
            "description",
            is_text(&file.description, LONGEST_DESCRIPTION),
        ),
        ("market", file.market.as_ref().is_none_or(is_market)),
        ("language", file.language.as_deref().is_none_or(is_language)),
        ("checks", (1..=MOST_CHECKS).contains(&file.checks.len())),
    ];
    let broken = rules.into_iter().find(|(_, holds)| !holds);
    broken.map(|(member, _)| member)
}

fn check_of(pack: &str, file: CheckFile) -> Result<Check, String> {
    let rules = [
        ("check id", is_id(&file.id)),
        ("check name", is_text(&file.name, LONGEST_NAME)),
        ("providerId", is_id(&file.provider_id)),
        ("capability", is_id(&file.capability)),
    ];
    if let Some((member, _)) = rules.into_iter().find(|(_, holds)| !holds) {
        return Err(format!("Invalid {member} in research pack {pack}."));
    }
    let template = |text: &str| Template::read(text).map_err(|wrong| sentence(wrong, pack));
    let name = template(file.name.trim())?;
    let mut input = Vec::new();
    for (key, value) in file.input {
        let given = match value {
            Value::String(text) if fits(&text, LONGEST_VALUE) => Given::Text(template(&text)?),
            Value::Number(number) => Given::Number(number),
            _ => return Err(format!("Invalid operation field in pack {pack}: {key}")),
        };
        input.push((key, given));
    }
    Ok(Check {
        id: file.id,
        name,
        kind: file.kind,
        provider: file.provider_id,
        capability: file.capability,
        input,
    })
}

fn sentence(wrong: Wrong, pack: &str) -> String {
    match wrong {
        Wrong::UnknownField => UNKNOWN_FIELD.to_owned(),
        Wrong::Malformed => format!("Malformed project field in pack {pack}"),
    }
}

/// A text with something in it, counted as the old server counted.
fn fits(text: &str, most: usize) -> bool {
    !text.is_empty() && text.encode_utf16().count() <= most
}

fn is_text(text: &str, most: usize) -> bool {
    fits(text.trim(), most)
}

/// A small letter, then small letters, digits and dashes.
fn is_id(id: &str) -> bool {
    let is_sign = |sign: char| sign.is_ascii_lowercase() || sign.is_ascii_digit() || sign == '-';
    id.starts_with(|first: char| first.is_ascii_lowercase())
        && id.len() <= LONGEST_ID
        && id.chars().all(is_sign)
}

fn is_country(code: &str) -> bool {
    code.len() == 2 && code.chars().all(|sign| sign.is_ascii_uppercase())
}

/// `es`, or `es-ES`.
fn is_language(code: &str) -> bool {
    let (language, country) = match code.split_once('-') {
        Some((language, country)) => (language, Some(country)),
        None => (code, None),
    };
    (2..=3).contains(&language.len())
        && language.chars().all(|sign| sign.is_ascii_lowercase())
        && country.is_none_or(is_country)
}
