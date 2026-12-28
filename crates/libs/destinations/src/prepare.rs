// SPDX-License-Identifier: Apache-2.0
//! The prepared change for every method, its problems and its hash.

use ever_pinler_destination_api::{
    AgentEntry, AgentRouteEntry, Automation, Base, EntryProblem, FileWrite, FormAddress,
    GeneratedText, IssueText, Method, Playbook, Prepared, PreparedChange, ProblemCode,
    PullRequestText, Sections, Target, TargetFile,
};
use ever_pinler_submissions_api::ProductKind;
use ever_pinler_text_rules::length::utf16_units;
use time::OffsetDateTime;

use crate::eligibility::{FactSource, UnknownRule, check_eligibility};
use crate::form::form_texts;
use crate::freshness::{effective_automation, is_stale};
use crate::markdown::{Placing, Product, find_existing, insert_entry, list_sections};
use crate::registry::mcp_registry_change;
use crate::render::{
    EntryProfile, EntryValues, UnknownField, entry_path, entry_values, render, used_fields,
};
use crate::summary::{takes_list_line, takes_registry_description};

/// What an entry is prepared from.
#[derive(Debug, Clone)]
pub struct PrepareInput<'a> {
    /// The destination.
    pub playbook: &'a Playbook,
    /// The words of the product.
    pub profile: &'a EntryProfile,
    /// Its kind.
    pub kind: ProductKind,
    /// What is known about it.
    pub facts: &'a FactSource,
    /// The section the person chose.
    pub section: Option<&'a str>,
    /// The list file as it is now, for a Markdown list; for one file per entry, the commit it was looked for at.
    pub file: Option<&'a TargetFile>,
    /// The entry's own file exists already, or the registry lists the server.
    pub path_exists: bool,
    /// The destination's own search shows the product already.
    pub listed_in_search: bool,
    /// The line, the description or the summary the person wrote instead.
    pub entry: Option<&'a str>,
    /// The description the person wrote for this destination's form instead of the profile's.
    pub description: Option<&'a str>,
    /// The time of preparing.
    pub now: OffsetDateTime,
}

/// The hash a person approves: SHA-256 over the canonical JSON of the change.
#[must_use]
pub fn change_hash(change: &PreparedChange) -> String {
    let value = serde_json::to_value(change).unwrap_or_default();
    ever_pinler_stable_json::sha256(&value)
}

fn refused_text_rule(own_summary: bool) -> &'static str {
    if own_summary {
        return "This destination refuses generated text. Write its summary in your own words.";
    }
    "This destination refuses generated text. The entry uses only the words in your product profile."
}

fn checklist(
    playbook: &Playbook,
    now: OffsetDateTime,
    unknown: &[UnknownRule],
    own_summary: bool,
) -> Vec<String> {
    let mut items = playbook.policy.checklist.clone();
    match playbook.verified_at.as_deref() {
        None => items.push("Nobody has checked these rules yet. Read the destination's contribution guide before sending.".to_owned()),
        Some(day) if is_stale(playbook, now) => items.push(format!(
            "These rules were last checked on {day}. Read the contribution guide again before sending."
        )),
        Some(_) => {}
    }
    for item in unknown {
        items.push(format!("Could not confirm: {}", item.reason));
    }
    if playbook.policy.generated_text == GeneratedText::Forbidden {
        items.push(refused_text_rule(own_summary).to_owned());
    }
    if let Some(rules) = &playbook.policy.rules_url {
        items.push(format!("Rules: {rules}"));
    }
    items
}

fn disclosed(playbook: &Playbook, body: String) -> String {
    if playbook.policy.generated_text != GeneratedText::Disclose {
        return body;
    }
    format!(
        "{body}\n\nPrepared with Ever Pinler from the author's product profile and reviewed by the author before sending."
    )
}

/// The templates whose fields the profile must fill.
fn templates(playbook: &Playbook) -> Vec<&str> {
    let mut all = Vec::new();
    all.extend(playbook.entry.as_ref().map(|entry| entry.template.as_str()));
    all.extend(
        playbook
            .pull_request
            .as_ref()
            .map(|text| text.title.as_str()),
    );
    all.extend(playbook.issue.as_ref().map(|text| text.title.as_str()));
    if let Some(Target::FilePerEntry { path, content, .. }) = &playbook.target {
        all.push(path);
        all.push(content);
    }
    all
}

fn missing_fields(playbook: &Playbook, values: &EntryValues) -> Vec<String> {
    let mut fields: Vec<String> = Vec::new();
    for field in templates(playbook).into_iter().flat_map(used_fields) {
        if !fields.contains(&field) {
            fields.push(field);
        }
    }
    let empty = fields
        .into_iter()
        .filter(|field| field != "category" && values.get(field).is_some_and(str::is_empty));
    empty.collect()
}

fn new_change(
    playbook: &Playbook,
    automation: Automation,
    checklist: Vec<String>,
) -> PreparedChange {
    PreparedChange {
        destination_id: playbook.id.clone(),
        destination_revision: playbook.revision,
        method: playbook.method,
        automation,
        repository: playbook
            .target
            .as_ref()
            .map(|target| target.repository().to_owned()),
        base: None,
        branch: None,
        file: None,
        entry: None,
        line: None,
        before: None,
        after: None,
        section: None,
        content: None,
        pull_request: None,
        issue: None,
        form: None,
        checklist,
        summary: None,
        description: None,
        registry: None,
        agent: None,
    }
}

fn base_of(file: &TargetFile) -> Base {
    Base {
        branch: file.branch.clone(),
        sha: file.sha.clone(),
    }
}

/// What preparing writes beside the change.
#[derive(Default)]
struct Extra {
    problems: Vec<EntryProblem>,
    duplicates: Vec<ever_pinler_destination_api::Duplicate>,
    sections: Vec<ever_pinler_destination_api::Section>,
    write: Option<FileWrite>,
}

/// Prepares the entry for a destination without writing anything.
///
/// # Errors
///
/// When a template of the playbook names a field no template may use; a checked playbook never does.
#[expect(
    clippy::too_many_lines,
    reason = "one old function, its steps in the order they run"
)]
pub fn prepare_submission(input: &PrepareInput<'_>) -> Result<Prepared, UnknownField> {
    let playbook = input.playbook;
    let profile = input.profile;
    let mut extra = Extra::default();
    let automation = effective_automation(playbook, input.now);
    if automation == Automation::Closed {
        let message = format!("{} does not take submissions now.", playbook.name);
        extra
            .problems
            .push(EntryProblem::new(ProblemCode::Closed, message));
    }
    if !playbook.accepts(input.kind) {
        let message = format!("{} does not list this kind of product.", playbook.name);
        extra
            .problems
            .push(EntryProblem::new(ProblemCode::NotAccepted, message));
    }
    let eligibility = check_eligibility(playbook, input.facts, input.now);
    for rule in &eligibility.unmet {
        let later = rule
            .qualifies_on
            .as_ref()
            .map_or_default(|day| format!(" The product qualifies from {day}."));
        let message = format!("{}{later}", rule.reason);
        extra
            .problems
            .push(EntryProblem::new(ProblemCode::Ineligible, message));
    }
    // A Markdown list takes the rewritten entry as its line and a registry as its description. Any other destination
    // takes it as its own summary.
    let takes_line = takes_list_line(playbook);
    let takes_description = takes_registry_description(playbook);
    let own_summary = input.entry.filter(|_| !takes_line && !takes_description);
    // Only a form takes a description of its own.
    let own_description = input.description.filter(|_| playbook.form.is_some());
    let mut written = profile.clone();
    if let Some(summary) = own_summary {
        summary.clone_into(&mut written.summary);
    }
    if let Some(description) = own_description {
        description.clone_into(&mut written.description);
    }
    let values = entry_values(&written, input.section.unwrap_or_default());
    for field in missing_fields(playbook, &values) {
        let message = format!("Add the product {field} to the profile.");
        extra
            .problems
            .push(EntryProblem::new(ProblemCode::MissingField, message));
    }
    let list = checklist(
        playbook,
        input.now,
        &eligibility.unknown,
        own_summary.is_some(),
    );
    let mut change = new_change(playbook, automation, list);
    change.summary = own_summary.map(str::to_owned);
    change.description = own_description.map(str::to_owned);
    match &playbook.target {
        Some(Target::MarkdownList { .. }) => {
            markdown_list(input, &values, &mut change, &mut extra)?;
        }
        Some(Target::FilePerEntry { path, content, .. }) => {
            file_per_entry(input, &values, path, content, &mut change, &mut extra)?;
        }
        None => {}
    }
    if let Some(text) = &playbook.pull_request {
        change.branch = Some(format!("pinler/add-{}", values.slug));
        let body = match &text.body {
            Some(body) => render(body, &values)?,
            None => format!("Adds {}: {}", profile.name, written.summary),
        };
        change.pull_request = Some(PullRequestText {
            title: render(&text.title, &values)?,
            body: disclosed(playbook, body),
        });
    }
    if let Some(text) = &playbook.issue {
        change.issue = Some(IssueText {
            repository: text.repository.clone(),
            title: render(&text.title, &values)?,
            body: disclosed(playbook, render(&text.body, &values)?),
            form: text.form.clone(),
        });
    }
    if let Some(form) = &playbook.form {
        let fields = form.fields.as_deref().unwrap_or_default();
        change.form = Some(FormAddress {
            url: form.url.clone(),
            fields: form_texts(fields, &written, &mut extra.problems),
        });
    }
    if input.listed_in_search {
        let message = format!(
            "{} already shows this product in its search.",
            playbook.name
        );
        extra
            .problems
            .push(EntryProblem::new(ProblemCode::Duplicate, message));
    }
    if takes_description {
        let registry =
            mcp_registry_change(profile, input.entry, input.path_exists, &mut extra.problems);
        change.entry = Some(registry.entry);
        change.file = Some(registry.file);
        if registry.content.is_some() {
            change.content = registry.content;
        }
        change.registry = registry.registry;
    }
    change.agent = agent_entry(playbook);
    let hash = change_hash(&change);
    Ok(Prepared {
        change,
        problems: extra.problems,
        duplicates: extra.duplicates,
        sections: extra.sections,
        hash,
        write: extra.write,
    })
}

/// The routes for an agent, on an entry for a destination that is reached through them.
fn agent_entry(playbook: &Playbook) -> Option<AgentEntry> {
    if playbook.method != Method::AgentApi {
        return None;
    }
    let routes = playbook.agents.as_ref()?;
    let routes = routes.iter().map(|route| AgentRouteEntry {
        kind: route.kind.clone(),
        docs: route.docs.clone(),
        url: route.url.clone(),
        draft_only: route.draft_only.unwrap_or(false),
    });
    Some(AgentEntry {
        routes: routes.collect(),
    })
}

#[expect(
    clippy::too_many_lines,
    reason = "one old function, its steps in the order they run"
)]
fn markdown_list(
    input: &PrepareInput<'_>,
    values: &EntryValues,
    change: &mut PreparedChange,
    extra: &mut Extra,
) -> Result<(), UnknownField> {
    let playbook = input.playbook;
    let (
        Some(Target::MarkdownList {
            file,
            sections,
            section,
            ordering,
            ..
        }),
        Some(line),
    ) = (&playbook.target, &playbook.entry)
    else {
        return Ok(());
    };
    let entry = match input.entry {
        Some(entry) => entry.to_owned(),
        None => render(&line.template, values)?,
    };
    let multiline = entry.contains(['\r', '\n']);
    if multiline {
        let message = "Keep the entry on one line. The list takes one line per product.";
        extra
            .problems
            .push(EntryProblem::new(ProblemCode::InvalidEntry, message));
    }
    let maximum = usize::try_from(line.summary_max_length).unwrap_or_default();
    // A rewritten entry gets the room of the generated one with a summary at the list's limit.
    let without_summary = EntryValues {
        summary: String::new(),
        ..values.clone()
    };
    let longest = utf16_units(&render(&line.template, &without_summary)?) + maximum;
    let own = input.entry.is_some_and(|entry| !entry.is_empty());
    if !own && utf16_units(&input.profile.summary) > maximum {
        let message = format!(
            "This list takes summaries up to {maximum} characters. Shorten the entry before approving it."
        );
        extra
            .problems
            .push(EntryProblem::new(ProblemCode::EntryTooLong, message));
    }
    if own && utf16_units(&entry) > longest {
        let message = format!(
            "This list takes entries up to {longest} characters. Shorten the entry before approving it."
        );
        extra
            .problems
            .push(EntryProblem::new(ProblemCode::EntryTooLong, message));
    }
    change.entry = Some(entry.clone());
    change.file = Some(file.clone());
    let Some(target) = input.file else {
        let message = format!("The list file {file} could not be read.");
        extra
            .problems
            .push(EntryProblem::new(ProblemCode::FileUnavailable, message));
        return Ok(());
    };
    extra.sections = list_sections(&target.content);
    let product = Product {
        name: &input.profile.name,
        repository_url: input.profile.repository_url.as_deref(),
        website_url: input.profile.website_url.as_deref(),
    };
    extra.duplicates = find_existing(&target.content, &product);
    if let Some(first) = extra.duplicates.first() {
        let message = format!(
            "The list already mentions this product on line {}.",
            first.line
        );
        extra
            .problems
            .push(EntryProblem::new(ProblemCode::Duplicate, message));
    }
    let chosen = match sections {
        Sections::Single => section.as_deref(),
        Sections::ByHeading => input.section,
    };
    match chosen {
        None => {
            let message = "Choose the section of the list this product belongs in.";
            extra
                .problems
                .push(EntryProblem::new(ProblemCode::SectionRequired, message));
        }
        Some(_) if multiline => {}
        Some(chosen) => {
            let placing = Placing {
                section: Some(chosen),
                ordering: *ordering,
                sort_key: &input.profile.name,
            };
            match insert_entry(&target.content, &entry, &placing) {
                Ok(inserted) => {
                    change.line = Some(inserted.line);
                    change.before = inserted.before;
                    change.after = inserted.after;
                    change.section = inserted.section;
                    change.entry = Some(inserted.text);
                    extra.write = Some(FileWrite {
                        path: file.clone(),
                        content: inserted.content,
                    });
                }
                Err(refused) => {
                    extra
                        .problems
                        .push(EntryProblem::new(ProblemCode::SectionRequired, refused.0));
                }
            }
        }
    }
    change.base = Some(base_of(target));
    Ok(())
}

fn file_per_entry(
    input: &PrepareInput<'_>,
    values: &EntryValues,
    path_template: &str,
    content_template: &str,
    change: &mut PreparedChange,
    extra: &mut Extra,
) -> Result<(), UnknownField> {
    let uses_category = used_fields(path_template)
        .iter()
        .any(|field| field == "category");
    let needs_section = uses_category && input.section.is_none_or(str::is_empty);
    let path = entry_path(path_template, values);
    if needs_section {
        let message = "Choose the section of the list this product belongs in.";
        extra
            .problems
            .push(EntryProblem::new(ProblemCode::SectionRequired, message));
    } else if path.is_none() {
        let message = "This section or product name makes a file path the list cannot take. Choose another section.";
        extra
            .problems
            .push(EntryProblem::new(ProblemCode::InvalidPath, message));
    }
    let content = render(content_template, values)?;
    change.file.clone_from(&path);
    change.content = Some(content.clone());
    if let Some(path) = &path {
        extra.write = Some(FileWrite {
            path: path.clone(),
            content,
        });
    }
    if input.path_exists {
        let shown = path.as_deref().unwrap_or("null");
        let message = format!("The list already has a file at {shown}.");
        extra
            .problems
            .push(EntryProblem::new(ProblemCode::Duplicate, message));
    }
    if let Some(target) = input.file {
        change.base = Some(base_of(target));
    }
    Ok(())
}
