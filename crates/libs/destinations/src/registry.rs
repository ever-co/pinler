// SPDX-License-Identifier: Apache-2.0
//! The official registry of servers for the model context protocol: the name of a server and the fields of its
//! `server.json` that follow from the profile.

use ever_pinler_destination_api::{EntryProblem, ProblemCode, RegistryEntry};
use ever_pinler_text_rules::length::utf16_units;
use serde::Serialize;

use crate::render::{EntryProfile, encode_component, github_repository};

/// The official registry.
pub const MCP_REGISTRY_ORIGIN: &str = "https://registry.modelcontextprotocol.io";
/// The form of `server.json`.
const SERVER_SCHEMA: &str =
    "https://static.modelcontextprotocol.io/schemas/2025-12-11/server.schema.json";
/// The longest description the registry takes.
pub const REGISTRY_DESCRIPTION_MAX_LENGTH: usize = 100;

/// The name the registry gives a server whose owner proves the namespace by signing in with GitHub.
#[must_use]
pub fn mcp_server_name(repository_url: Option<&str>) -> Option<String> {
    let repository = github_repository(repository_url)?;
    Some(format!(
        "io.github.{}/{}",
        repository.owner, repository.repo
    ))
}

/// The address of the newest version of a server in the official registry.
#[must_use]
pub fn mcp_listing_url(name: &str) -> String {
    format!(
        "{MCP_REGISTRY_ORIGIN}/v0.1/servers/{}/versions/latest",
        encode_component(name)
    )
}

/// The parts of a change for the registry.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RegistryChange {
    /// The description.
    pub entry: String,
    /// Always `server.json`.
    pub file: String,
    /// The fields of `server.json`, written with two spaces.
    pub content: Option<String>,
    /// The registry and the name of the server.
    pub registry: Option<RegistryEntry>,
}

/// The fields of `server.json` that follow from the profile. The version, packages and remotes come from the server's
/// own release, so the person's agent keeps them from the file it generates in the repository.
#[must_use]
pub fn mcp_registry_change(
    profile: &EntryProfile,
    entry: Option<&str>,
    exists: bool,
    problems: &mut Vec<EntryProblem>,
) -> RegistryChange {
    let description = entry.unwrap_or(&profile.summary).to_owned();
    if description.contains(['\r', '\n']) {
        problems.push(EntryProblem::new(
            ProblemCode::InvalidEntry,
            "Keep the description on one line.",
        ));
    }
    if utf16_units(&description) > REGISTRY_DESCRIPTION_MAX_LENGTH {
        let message = format!(
            "The registry takes descriptions up to {REGISTRY_DESCRIPTION_MAX_LENGTH} characters. Shorten the entry before approving it."
        );
        problems.push(EntryProblem::new(ProblemCode::EntryTooLong, message));
    }
    let mut change = RegistryChange {
        entry: description.clone(),
        file: "server.json".to_owned(),
        content: None,
        registry: None,
    };
    let repository = github_repository(profile.repository_url.as_deref());
    let name = mcp_server_name(profile.repository_url.as_deref());
    let (Some(repository), Some(name)) = (repository, name) else {
        let message = "Add the GitHub repository of the server to the profile. The registry names the server after it, as io.github.<owner>/<repository>.";
        problems.push(EntryProblem::new(ProblemCode::MissingField, message));
        return change;
    };
    if exists {
        let message = format!(
            "The registry already lists {name}. Publish a new version from the server's own release."
        );
        problems.push(EntryProblem::new(ProblemCode::Duplicate, message));
    }
    let address = format!(
        "https://github.com/{}/{}",
        repository.owner, repository.repo
    );
    let website = profile.website_url.as_deref().filter(|one| !one.is_empty());
    let file = ServerFile {
        schema: SERVER_SCHEMA,
        name: &name,
        description: &description,
        repository: Source {
            url: address,
            source: "github",
        },
        website_url: website,
    };
    change.content = Some(two_spaces(&file));
    change.registry = Some(RegistryEntry {
        api: "mcp-registry".to_owned(),
        name,
    });
    change
}

/// The fields of `server.json` in the order the old code wrote them.
#[derive(Serialize)]
struct ServerFile<'a> {
    #[serde(rename = "$schema")]
    schema: &'a str,
    name: &'a str,
    description: &'a str,
    repository: Source,
    #[serde(rename = "websiteUrl", skip_serializing_if = "Option::is_none")]
    website_url: Option<&'a str>,
}

#[derive(Serialize)]
struct Source {
    url: String,
    source: &'static str,
}

/// A value written as the old language writes it with two spaces, and a last line break.
fn two_spaces(value: &ServerFile<'_>) -> String {
    let mut written = serde_json::to_string_pretty(value).unwrap_or_default();
    written.push('\n');
    written
}
