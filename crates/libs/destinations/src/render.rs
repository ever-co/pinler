// SPDX-License-Identifier: Apache-2.0
//! Templates of a playbook filled with the words of a product profile.

use std::sync::LazyLock;

pub use ever_pinler_destination_api::EntryProfile;
use regex::Regex;
use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization as _;

/// The fields a template may use.
pub const TEMPLATE_FIELDS: [&str; 12] = [
    "name",
    "summary",
    "description",
    "url",
    "websiteUrl",
    "repositoryUrl",
    "fullName",
    "owner",
    "repo",
    "license",
    "slug",
    "category",
];

#[expect(clippy::expect_used, reason = "a pattern written in the code")]
static PLACEHOLDER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\{\{\s*([A-Za-z]+)(\|json|\|url)?\s*\}\}").expect("a pattern"));

#[expect(clippy::expect_used, reason = "a pattern written in the code")]
static GITHUB_REPOSITORY: LazyLock<Regex> = LazyLock::new(|| {
    let pattern = r"(?i)^https://(?:www\.)?github\.com/([A-Za-z0-9][A-Za-z0-9-]{0,38})/([A-Za-z0-9._-]{1,100}?)(?:\.git)?/?$";
    Regex::new(pattern).expect("a pattern")
});

/// A repository on GitHub.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Repository {
    /// The owner.
    pub owner: String,
    /// The name.
    pub repo: String,
}

/// The value of every template field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryValues {
    /// The name.
    pub name: String,
    /// The summary.
    pub summary: String,
    /// The description.
    pub description: String,
    /// The website, else the repository, else empty.
    pub url: String,
    /// The website.
    pub website_url: String,
    /// The repository.
    pub repository_url: String,
    /// `owner/name` of the repository.
    pub full_name: String,
    /// Its owner.
    pub owner: String,
    /// Its name.
    pub repo: String,
    /// The licence.
    pub license: String,
    /// The slug of the repository's name, else of the product's.
    pub slug: String,
    /// The section.
    pub category: String,
}

impl EntryValues {
    /// The value of a field, or nothing for a field no template may use.
    #[must_use]
    pub fn get(&self, field: &str) -> Option<&str> {
        let value = match field {
            "name" => &self.name,
            "summary" => &self.summary,
            "description" => &self.description,
            "url" => &self.url,
            "websiteUrl" => &self.website_url,
            "repositoryUrl" => &self.repository_url,
            "fullName" => &self.full_name,
            "owner" => &self.owner,
            "repo" => &self.repo,
            "license" => &self.license,
            "slug" => &self.slug,
            "category" => &self.category,
            _ => return None,
        };
        Some(value)
    }
}

/// A template that names a field no template may use.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("Unknown template field: {0}")]
pub struct UnknownField(pub String);

/// The words of a name in lower case, without accents, joined by hyphens, at most 80 characters.
#[must_use]
pub fn slugify(value: &str) -> String {
    let lower = value.to_lowercase();
    let decomposed: String = lower.nfkd().collect();
    let mut slug = String::new();
    let mut gap = false;
    for character in decomposed.chars() {
        let kept = character.is_ascii_lowercase() || character.is_ascii_digit();
        if !kept {
            gap = true;
            continue;
        }
        if gap && !slug.is_empty() {
            slug.push('-');
        }
        gap = false;
        slug.push(character);
    }
    slug.chars().take(80).collect()
}

/// The owner and name of a GitHub repository address, or nothing for another address.
#[must_use]
pub fn github_repository(url: Option<&str>) -> Option<Repository> {
    let url = url?;
    let found = GITHUB_REPOSITORY.captures(url)?;
    let owner = found.get(1)?.as_str().to_owned();
    let repo = found.get(2)?.as_str().to_owned();
    if repo == "." || repo == ".." {
        return None;
    }
    Some(Repository { owner, repo })
}

/// The values of every field for a profile, with the section as `category`.
#[must_use]
pub fn entry_values(profile: &EntryProfile, category: &str) -> EntryValues {
    let repository = github_repository(profile.repository_url.as_deref());
    let website = profile.website_url.clone().unwrap_or_default();
    let repository_url = profile.repository_url.clone().unwrap_or_default();
    let url = profile
        .website_url
        .clone()
        .or_else(|| profile.repository_url.clone())
        .unwrap_or_default();
    let repo = repository.as_ref().map_or_default(|one| one.repo.clone());
    let owner = repository.as_ref().map_or_default(|one| one.owner.clone());
    let full_name = repository
        .as_ref()
        .map_or_default(|one| format!("{}/{}", one.owner, one.repo));
    let slug_source = if repo.is_empty() {
        &profile.name
    } else {
        &repo
    };
    EntryValues {
        name: profile.name.clone(),
        summary: profile.summary.clone(),
        description: profile.description.clone(),
        url,
        website_url: website,
        repository_url,
        full_name,
        owner,
        slug: slugify(slug_source),
        repo,
        license: profile.license.clone().unwrap_or_default(),
        category: category.to_owned(),
    }
}

/// A template filled in. `|json` writes a value as a JSON string, `|url` encodes it for an address.
///
/// # Errors
///
/// When the template names a field no template may use.
pub fn render(template: &str, values: &EntryValues) -> Result<String, UnknownField> {
    let mut written = String::with_capacity(template.len());
    let mut from = 0;
    for found in PLACEHOLDER.captures_iter(template) {
        let Some(whole) = found.get(0) else {
            continue;
        };
        written.push_str(&template[from..whole.start()]);
        let field = found.get(1).map_or("", |one| one.as_str());
        let value = values
            .get(field)
            .ok_or_else(|| UnknownField(field.to_owned()))?;
        match found.get(2).map(|filter| filter.as_str()) {
            Some("|json") => written.push_str(&json_string(value)),
            Some("|url") => written.push_str(&encode_component(value)),
            _ => written.push_str(value),
        }
        from = whole.end();
    }
    written.push_str(&template[from..]);
    Ok(written)
}

/// The fields a template uses, in their order, each as often as it stands there.
#[must_use]
pub fn used_fields(template: &str) -> Vec<String> {
    let found = PLACEHOLDER.captures_iter(template);
    let names = found.filter_map(|one| one.get(1).map(|field| field.as_str().to_owned()));
    names.collect()
}

/// A path inside the destination's repository. Nothing when a value adds a folder, or a segment is empty or climbs out.
#[must_use]
pub fn entry_path(template: &str, values: &EntryValues) -> Option<String> {
    let fields = used_fields(template);
    let nested = fields.iter().any(|field| {
        let value = values.get(field).unwrap_or_default();
        value.contains('/') || value.contains('\\')
    });
    if nested {
        return None;
    }
    let path = render(template, values).ok()?;
    let unsafe_segment = path
        .split('/')
        .any(|segment| segment.is_empty() || segment == "." || segment == "..");
    if unsafe_segment {
        return None;
    }
    Some(path)
}

/// The destination's own search for this product.
///
/// # Errors
///
/// When the template names a field no template may use.
pub fn search_address(template: &str, profile: &EntryProfile) -> Result<String, UnknownField> {
    render(template, &entry_values(profile, ""))
}

/// The text a results page shows for this product, or nothing when the profile lacks a field it needs.
#[must_use]
pub fn search_match(template: &str, profile: &EntryProfile) -> Option<String> {
    let values = entry_values(profile, "");
    let missing = used_fields(template)
        .iter()
        .any(|field| values.get(field).unwrap_or_default().is_empty());
    if missing {
        return None;
    }
    render(template, &values).ok()
}

/// A text as a JSON string, written as the old language writes it.
fn json_string(value: &str) -> String {
    serde_json::Value::String(value.to_owned()).to_string()
}

/// A text encoded for a part of an address: everything but letters, digits and `-_.!~*'()` as `%XX` of its UTF-8 bytes.
#[must_use]
pub fn encode_component(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        let kept = byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte);
        if kept {
            encoded.push(char::from(byte));
            continue;
        }
        encoded.push('%');
        encoded.push(hex_digit(byte >> 4));
        encoded.push(hex_digit(byte & 0x0f));
    }
    encoded
}

fn hex_digit(nibble: u8) -> char {
    let digits = b"0123456789ABCDEF";
    char::from(digits[usize::from(nibble & 0x0f)])
}
