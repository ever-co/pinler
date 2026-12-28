// SPDX-License-Identifier: Apache-2.0
//! Where a summary written for one destination goes, and how long it may be.

use ever_pinler_destination_api::{EntryTemplate, Playbook, Target};

use crate::registry::REGISTRY_DESCRIPTION_MAX_LENGTH;
use crate::render::{EntryProfile, UnknownField, entry_values, render};

fn list_line(playbook: &Playbook) -> Option<&EntryTemplate> {
    let is_list = matches!(playbook.target, Some(Target::MarkdownList { .. }));
    if !is_list {
        return None;
    }
    playbook.entry.as_ref()
}

/// The destination takes a line of a Markdown list.
#[must_use]
pub fn takes_list_line(playbook: &Playbook) -> bool {
    list_line(playbook).is_some()
}

/// The destination takes a description for the registry.
#[must_use]
pub fn takes_registry_description(playbook: &Playbook) -> bool {
    playbook
        .registry
        .as_ref()
        .is_some_and(|registry| registry.api == "mcp-registry")
}

/// The longest summary the destination shows, or nothing when it sets no limit of its own.
#[must_use]
pub fn summary_max_length(playbook: &Playbook) -> Option<usize> {
    if let Some(line) = list_line(playbook) {
        return usize::try_from(line.summary_max_length).ok();
    }
    if takes_registry_description(playbook) {
        return Some(REGISTRY_DESCRIPTION_MAX_LENGTH);
    }
    None
}

/// The draft's entry that carries a summary: the whole line for a Markdown list, the summary itself anywhere else.
///
/// # Errors
///
/// When the template of the line names a field no template may use.
pub fn entry_with_summary(
    playbook: &Playbook,
    profile: &EntryProfile,
    summary: &str,
    section: Option<&str>,
) -> Result<String, UnknownField> {
    let Some(line) = list_line(playbook) else {
        return Ok(summary.to_owned());
    };
    let written = EntryProfile {
        summary: summary.to_owned(),
        ..profile.clone()
    };
    render(
        &line.template,
        &entry_values(&written, section.unwrap_or_default()),
    )
}
