// SPDX-License-Identifier: Apache-2.0
//! The summary a writing model proposes for one entry: the question, as the old server asked it, and the reading of
//! the answer. Nothing here is saved; the person keeps the summary with a change of the draft.

use ever_pinler_core::contract::Answer;
use ever_pinler_core::problem::Problem;
use ever_pinler_destination_api::{GeneratedText, Playbook};
use ever_pinler_destinations::EntryProfile;
use ever_pinler_destinations::summary::{entry_with_summary, summary_max_length};
use ever_pinler_model_api::{ChatReply, ChatRequest, Message, Role};
use ever_pinler_submissions_api::ProductProfile;
use ever_pinler_text_rules::characters::{is_space, trim};
use ever_pinler_text_rules::length::utf16_units;
use serde_json::{Value, json};
use time::Duration;

use crate::refusals::no_destination;
use crate::tables::kinds::State;

/// The most tokens the answer may have.
const MAX_TOKENS: u32 = 1024;
/// How long the person waits for the answer.
pub(crate) const ANSWER_WAIT: Duration = Duration::seconds(60);
/// The longest summary of a destination that sets no limit of its own: the profile's.
pub(crate) const PROFILE_SUMMARY: usize = 500;

const SENT: &str = "Only a submission that has not been sent can get a new summary.";
const DID_NOT_ANSWER: &str = "The writing model did not answer. Try again.";
const NOT_A_SUMMARY: &str = "The model answered with something other than a summary. Try again.";
const EMPTY: &str = "The model returned an empty summary. Try again.";

/// What the model proposed for an entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Suggestion {
    pub(crate) summary: String,
    /// The draft entry that carries it: the whole line for a Markdown list.
    pub(crate) entry: String,
    pub(crate) max_length: usize,
    pub(crate) model: Option<String>,
    pub(crate) input_tokens: Option<u64>,
    pub(crate) output_tokens: Option<u64>,
}

/// The destination of an entry that may still get a summary from a model: one not sent yet, that the catalog still
/// has, and that takes generated text.
pub(crate) fn may_suggest(state: State, playbook: Option<&Playbook>) -> Result<&Playbook, Problem> {
    if !matches!(state, State::Draft | State::Approved) {
        return Err(Problem::conflict("entry_sent", SENT));
    }
    let playbook = playbook.ok_or_else(no_destination)?;
    if playbook.policy.generated_text == GeneratedText::Forbidden {
        let sentence = format!(
            "{} refuses generated text. Write its summary in your own words.",
            playbook.name
        );
        return Err(Problem::conflict("generated_text_refused", sentence));
    }
    Ok(playbook)
}

/// The longest summary the destination takes: its own limit, else the profile's.
pub(crate) fn max_length(playbook: &Playbook) -> usize {
    summary_max_length(playbook).unwrap_or(PROFILE_SUMMARY)
}

/// The suggestion of the model's answer, or the sentence of a failed or unreadable one.
pub(crate) fn written(
    answer: Answer<ChatReply>,
    playbook: &Playbook,
    profile: &EntryProfile,
    section: Option<&str>,
    max_length: usize,
) -> Result<Suggestion, Problem> {
    let reply = answer.map_err(|error| {
        let said = error.person.filter(|sentence| !sentence.is_empty());
        let sentence = said.unwrap_or_else(|| DID_NOT_ANSWER.to_owned());
        Problem::new(502, "model_failed", sentence)
    })?;
    let unreadable = |sentence| Problem::new(502, "unreadable_summary", sentence);
    let summary = summary_of(&reply.text, max_length).map_err(unreadable)?;
    let entry = entry_with_summary(playbook, profile, &summary, section);
    let entry = entry.map_err(|_| Problem::internal())?;
    Ok(Suggestion {
        summary,
        entry,
        max_length,
        model: reply.model,
        input_tokens: reply.input_tokens,
        output_tokens: reply.output_tokens,
    })
}

/// The one object the answer must be. Every object sets `additionalProperties` to false, as structured output requires.
fn schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "summary": {
                "type": "string",
                "description": "The summary the destination shows, one line of plain text.",
            },
        },
        "required": ["summary"],
        "additionalProperties": false,
    })
}

fn rules(playbook: &Playbook, max_length: usize) -> Vec<String> {
    let mut lines = vec![
        format!(
            "Write at most {max_length} characters, on one line, in plain text without Markdown or links."
        ),
        "Leave out the product name: the destination shows it next to the summary.".to_owned(),
        "Say what the product does and for whom. No superlatives, prices or calls to action."
            .to_owned(),
        "Use only what the product profile says. Never invent customers, numbers, awards or results."
            .to_owned(),
    ];
    let asks = playbook.policy.checklist.iter();
    lines.extend(asks.map(|item| format!("The destination asks: {item}")));
    lines
}

fn product_lines(profile: &ProductProfile) -> Vec<String> {
    let mut lines = vec![
        format!("Name: {}", profile.name),
        format!("Kind: {}", profile.kind.as_str()),
        format!("Summary: {}", profile.summary),
        format!("Description: {}", profile.description),
        format!("Pricing: {}", profile.pricing.as_str()),
    ];
    if !profile.categories.is_empty() {
        lines.push(format!("Categories: {}", profile.categories.join(", ")));
    }
    let license = profile
        .license
        .as_deref()
        .filter(|license| !license.is_empty());
    if let Some(license) = license {
        lines.push(format!("License: {license}"));
    }
    if profile.open_source {
        lines.push("Open source: yes".to_owned());
    }
    lines
}

/// The question to the model: the destination and its rules first, then the product profile alone.
pub(crate) fn request(
    playbook: &Playbook,
    profile: &ProductProfile,
    max_length: usize,
) -> ChatRequest {
    let kind = playbook.kind.as_str().replace('-', " ");
    let topics = playbook.topics.join(", ");
    let rules: Vec<String> = rules(playbook, max_length)
        .into_iter()
        .map(|line| format!("- {line}"))
        .collect();
    let system = format!(
        "You write the summary {}, a {kind} about {topics}, shows for a product. Answer with one JSON object holding the summary.\n\n{}",
        playbook.name,
        rules.join("\n")
    );
    let messages = vec![
        Message::new(Role::System, system),
        Message::new(Role::User, product_lines(profile).join("\n")),
    ];
    let mut asked = ChatRequest::new(messages, MAX_TOKENS);
    asked.schema = Some(schema());
    asked
}

/// The summary of the model's answer on one line, or the sentence a person reads when there is none that fits.
fn summary_of(reply: &str, max_length: usize) -> Result<String, String> {
    let value: Value = serde_json::from_str(reply).map_err(|_| NOT_A_SUMMARY.to_owned())?;
    let written = value.get("summary").and_then(Value::as_str);
    let summary = one_line(written.unwrap_or_default());
    if summary.is_empty() {
        return Err(EMPTY.to_owned());
    }
    let length = utf16_units(&summary);
    if length > max_length {
        return Err(format!(
            "The model wrote {length} characters and this destination takes up to {max_length}. Ask again or write it yourself."
        ));
    }
    Ok(summary)
}

/// Every run of spaces that holds a line end becomes one space, as the old pattern `\s*[\r\n]+\s*` made it.
fn one_line(text: &str) -> String {
    let mut written = String::with_capacity(text.len());
    let mut run = String::new();
    for sign in text.chars() {
        if is_space(sign) {
            run.push(sign);
            continue;
        }
        close_run(&mut written, &mut run);
        written.push(sign);
    }
    close_run(&mut written, &mut run);
    trim(&written).to_owned()
}

fn close_run(written: &mut String, run: &mut String) {
    let breaks = run.contains(['\r', '\n']);
    if breaks {
        written.push(' ');
    } else {
        written.push_str(run);
    }
    run.clear();
}

#[cfg(test)]
mod golden {
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::Path;
    use std::sync::LazyLock;

    use ever_pinler_core::contract::Answer;
    use ever_pinler_destination_api::Playbook;
    use ever_pinler_destinations::check::read_playbook;
    use ever_pinler_golden_cases::{GoldenError, cases, check_refusals};
    use ever_pinler_model_api::{ChatReply, ModelError};
    use ever_pinler_projects_api::ProjectId;
    use ever_pinler_submissions_api::{Pricing, ProductKind, ProductProfile};
    use sea_orm::ActiveEnum as _;
    use serde_json::{Value, json};
    use time::OffsetDateTime;

    use super::{max_length, may_suggest, request, written};
    use crate::build::entry_profile;
    use crate::tables::kinds::State;

    /// The destinations the old code shipped, by id.
    static SHIPPED: LazyLock<BTreeMap<String, Playbook>> = LazyLock::new(|| {
        let folder =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../packages/destinations/catalog");
        let mut shipped = BTreeMap::new();
        read_folder(&folder, &mut shipped);
        shipped
    });

    fn read_folder(folder: &Path, shipped: &mut BTreeMap<String, Playbook>) {
        for entry in fs::read_dir(folder).expect("the folder of the catalog") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                read_folder(&path, shipped);
                continue;
            }
            if path.extension().is_none_or(|ending| ending != "json") {
                continue;
            }
            let text = fs::read_to_string(&path).expect("a file");
            let value: Value = serde_json::from_str(&text).expect("JSON");
            if let Ok(playbook) = read_playbook(&value) {
                shipped.insert(playbook.id.clone(), playbook);
            }
        }
    }

    /// The profile the old cases read.
    fn profile() -> ProductProfile {
        ProductProfile {
            project_id: ProjectId::from(uuid::Uuid::nil()),
            revision: 3,
            name: "Pg Bridge".to_owned(),
            kind: ProductKind::parse("mcp-server").expect("a kind"),
            summary: "Reads PostgreSQL databases for AI agents.".to_owned(),
            description: "A server that answers questions about a PostgreSQL database.".to_owned(),
            website_url: Some("https://pg-bridge.example.com".to_owned()),
            repository_url: Some("https://github.com/example-org/pg-bridge".to_owned()),
            license: Some("MIT".to_owned()),
            pricing: Pricing::parse("free").expect("a price"),
            open_source: true,
            categories: vec!["databases".to_owned(), "developer tools".to_owned()],
            facts: None,
            facts_read_at: None,
            created_at: OffsetDateTime::UNIX_EPOCH,
            updated_at: OffsetDateTime::UNIX_EPOCH,
        }
    }

    /// What the old harness let the writing model answer.
    fn answered(answers: &Value) -> Answer<ChatReply> {
        if let Some(said) = answers["writerError"].as_str() {
            return Err(ModelError::Unavailable.error("failed").person(said));
        }
        if answers.get("writerThrows").is_some() {
            return Err(ModelError::Unavailable.error("threw"));
        }
        let recorded = &answers["reply"];
        let mut reply = ChatReply::text(recorded["text"].as_str().unwrap_or_default());
        reply.model = recorded["model"].as_str().map(str::to_owned);
        reply.input_tokens = recorded["inputTokens"].as_u64();
        reply.output_tokens = recorded["outputTokens"].as_u64();
        Ok(reply)
    }

    /// The suggestion, with the question as the old harness wrote down the call of the model.
    fn suggested(row: &Value, answers: &Value) -> Result<Value, String> {
        let word = row["state"].as_str().unwrap_or_default().to_owned();
        let state = State::try_from_value(&word).map_err(|error| error.to_string())?;
        let destination = row["destinationId"].as_str().unwrap_or_default();
        let shown = SHIPPED.get(destination);
        let playbook = may_suggest(state, shown).map_err(|problem| problem.message)?;
        let profile = profile();
        let longest = max_length(playbook);
        let asked = request(playbook, &profile, longest);
        let section = row["section"].as_str();
        let entry = entry_profile(&profile);
        let answer = answered(answers);
        let suggestion = written(answer, playbook, &entry, section, longest);
        let suggestion = suggestion.map_err(|problem| problem.message)?;
        let messages: Vec<Value> = asked
            .messages
            .iter()
            .map(|message| json!({ "role": message.role, "content": message.content }))
            .collect();
        let context = json!({ "tenantId": "tenant-1", "accountId": "account-of-writer-1" });
        let call = json!({
            "writerId": "writer-1",
            "messages": messages,
            "maxTokens": asked.max_tokens,
            "schema": asked.schema,
            "signal": "AbortSignal",
            "context": context,
        });
        let answer = json!({
            "writerId": "writer-1",
            "summary": suggestion.summary,
            "entry": suggestion.entry,
            "maxLength": suggestion.max_length,
            "model": suggestion.model,
            "inputTokens": suggestion.input_tokens,
            "outputTokens": suggestion.output_tokens,
        });
        Ok(json!({ "answer": answer, "asked": [{ "runWriter": call }] }))
    }

    #[test]
    fn a_summary_is_asked_for_and_read_as_before() -> Result<(), GoldenError> {
        check_refusals(
            cases!("submissions/suggest-summary"),
            |(row, answers): (Value, Value)| suggested(&row, &answers),
        )
    }
}
