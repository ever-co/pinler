// SPDX-License-Identifier: Apache-2.0
//! What the operations on entries take and answer, in the old shapes.

use ever_pinler_destination_api::Playbook;
use ever_pinler_destinations::handoff::Receipt;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};
use time::OffsetDateTime;
use utoipa::openapi::extensions::Extensions;
use utoipa::openapi::schema::{Array, Object, ObjectBuilder, Type};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::entries::{detail_of, receipt_of};
use crate::tables::entry;
use crate::tables::event;
use crate::tables::kinds::{Route, State};
use crate::terms::PlanView;
use crate::views::{DestinationSummaryView, free_object};

/// The sentence for a state that is not one of the list.
pub(crate) const UNKNOWN_STATE: &str = "Unknown submission state.";

pub(crate) fn states() -> Object {
    let all = State::ALL.map(State::word);
    let word = ObjectBuilder::new().schema_type(Type::String);
    word.enum_values(Some(all)).build()
}

/// A state asked for in a list: a word of the list, or the old sentence.
fn state_asked() -> Object {
    let all = State::ALL.map(State::word);
    let word = ObjectBuilder::new().schema_type(Type::String);
    let word = word.enum_values(Some(all));
    let said = Extensions::from_iter([("x-message", json!(UNKNOWN_STATE))]);
    word.extensions(Some(said)).build()
}

/// A schema written as the old document wrote it.
pub(crate) fn written<T: DeserializeOwned + Default>(schema: &Value) -> T {
    serde_json::from_value(schema.clone()).unwrap_or_default()
}

/// What would be sent, as the old document described it.
fn prepared_change() -> Object {
    let text_or_null = json!({ "type": ["string", "null"] });
    written(&json!({
        "type": "object",
        "description": "What would be sent. Its hash is what an approval names.",
        "additionalProperties": true,
        "properties": {
            "destinationId": { "type": "string" },
            "destinationRevision": { "type": "integer" },
            "method": { "type": "string" },
            "automation": { "type": "string" },
            "repository": text_or_null,
            "base": { "type": ["object", "null"], "properties": {
                "branch": { "type": "string" }, "sha": { "type": "string" } } },
            "branch": text_or_null,
            "file": text_or_null,
            "entry": text_or_null,
            "line": { "type": ["integer", "null"] },
            "before": text_or_null,
            "after": text_or_null,
            "section": text_or_null,
            "content": text_or_null,
            "pullRequest": { "type": ["object", "null"], "properties": {
                "title": { "type": "string" }, "body": { "type": "string" } } },
            "issue": { "type": ["object", "null"], "properties": {
                "repository": { "type": "string" }, "title": { "type": "string" },
                "body": { "type": "string" }, "form": text_or_null } },
            "form": { "type": ["object", "null"], "properties": {
                "url": { "type": "string", "format": "uri" },
                "fields": { "type": "array", "description": "The fields whose length the site publishes. Absent when it publishes none.", "items": {
                    "type": "object", "required": ["name"], "properties": {
                        "name": { "type": "string", "enum": ["name", "tagline", "short", "description", "feature", "story", "priceText", "message"] },
                        "text": { "type": "string", "description": "The words for the field. Absent when the person writes them on the form." },
                        "min": { "type": "integer" },
                        "max": { "type": "integer" } } } } } },
            "checklist": { "type": "array", "items": { "type": "string" } },
            "summary": { "type": "string", "description": "The summary written for this destination alone. Absent when the entry uses the profile's summary." },
            "description": { "type": "string", "description": "The description written for this destination's form alone. Absent when the entry uses the profile's description." },
        },
    }))
}

/// The problems that keep an entry from being approved.
fn problems() -> Array {
    let codes = [
        "closed",
        "not-accepted",
        "ineligible",
        "duplicate",
        "section-required",
        "entry-too-long",
        "missing-field",
        "file-unavailable",
        "invalid-path",
        "invalid-entry",
    ];
    let problem = json!({
        "type": "object",
        "properties": {
            "code": { "type": "string", "enum": codes },
            "message": { "type": "string" },
        },
        "required": ["code", "message"],
    });
    written(&json!({ "type": "array", "items": problem }))
}

/// Where the entry went, or null.
fn receipt() -> Object {
    written(&json!({
        "type": ["object", "null"],
        "properties": {
            "kind": { "type": "string" },
            "url": { "type": "string", "format": "uri" },
            "number": { "type": "integer" },
        },
    }))
}

/// How the entry went out, or null.
pub(crate) fn route() -> Object {
    written(&json!({
        "type": ["string", "null"],
        "enum": ["agent", "manual", "connection", null],
    }))
}

fn hash() -> Object {
    let text = ObjectBuilder::new().schema_type(Type::String);
    text.pattern(Some("^[a-f0-9]{64}$")).build()
}

/// Only entries in one state.
#[derive(Debug, Clone, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct EntryFilter {
    /// Only submissions in this state.
    #[param(schema_with = state_asked)]
    pub(crate) state: Option<String>,
}

/// Where the entry went.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ReceiptView {
    pub(crate) kind: String,
    #[schema(format = Uri)]
    pub(crate) url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) number: Option<u64>,
}

impl From<Receipt> for ReceiptView {
    fn from(receipt: Receipt) -> Self {
        Self {
            kind: receipt.kind,
            url: receipt.url,
            number: receipt.number,
        }
    }
}

/// One entry, as the list and every step answer it.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = Submission)]
pub(crate) struct SubmissionView {
    pub(crate) id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) destination_id: String,
    pub(crate) destination_revision: i32,
    pub(crate) profile_revision: i32,
    #[schema(schema_with = states)]
    pub(crate) state: String,
    #[schema(schema_with = route)]
    pub(crate) route: Option<String>,
    pub(crate) section: Option<String>,
    pub(crate) entry_override: Option<String>,
    /// The description the person wrote for the destination's form instead of the profile's.
    pub(crate) description_override: Option<String>,
    /// The name of the destination's plan the person picked. Null until somebody picks one.
    pub(crate) plan: Option<String>,
    #[schema(schema_with = prepared_change)]
    pub(crate) change: Value,
    #[schema(schema_with = hash)]
    pub(crate) content_hash: String,
    #[schema(schema_with = problems)]
    pub(crate) problems: Value,
    /// Headings of the list that hold entries.
    pub(crate) sections: Vec<String>,
    pub(crate) approved_hash: Option<String>,
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub(crate) approved_at: Option<OffsetDateTime>,
    #[schema(schema_with = receipt)]
    pub(crate) receipt: Option<ReceiptView>,
    pub(crate) error: Option<String>,
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub(crate) last_checked_at: Option<OffsetDateTime>,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    pub(crate) created_at: OffsetDateTime,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    pub(crate) updated_at: OffsetDateTime,
    pub(crate) destination: Option<DestinationSummaryView>,
}

pub(crate) fn route_word(route: Route) -> String {
    match route {
        Route::Agent => "agent",
        Route::Manual => "manual",
        Route::Connection => "connection",
    }
    .to_owned()
}

impl SubmissionView {
    /// The entry with its destination as the catalog describes it now, or none when the catalog no longer has it.
    pub(crate) fn of(row: entry::Model, playbook: Option<&Playbook>, now: OffsetDateTime) -> Self {
        let receipt = receipt_of(&row).map(ReceiptView::from);
        let destination = playbook.map(|playbook| DestinationSummaryView::of(playbook, now));
        Self {
            id: row.id,
            project_id: row.project_id,
            destination_id: row.destination_id,
            destination_revision: row.destination_revision,
            profile_revision: row.profile_revision,
            state: row.state.word(),
            route: row.route.map(route_word),
            section: row.section,
            entry_override: row.entry_override,
            description_override: row.description_override,
            plan: row.plan,
            change: row.change,
            content_hash: row.content_hash,
            problems: row.problems,
            sections: row.sections,
            approved_hash: row.approved_hash,
            approved_at: row.approved_at,
            receipt,
            error: row.error,
            last_checked_at: row.last_checked_at,
            created_at: row.created_at,
            updated_at: row.updated_at,
            destination,
        }
    }
}

/// What happened to an entry.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = SubmissionEvent)]
pub(crate) struct EventView {
    pub(crate) id: Uuid,
    pub(crate) submission_id: Uuid,
    pub(crate) kind: String,
    #[schema(schema_with = states)]
    pub(crate) state: String,
    /// What the step read or changed.
    #[schema(schema_with = free_object)]
    pub(crate) detail: Value,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    pub(crate) created_at: OffsetDateTime,
}

impl From<event::Model> for EventView {
    fn from(event: event::Model) -> Self {
        let detail = detail_of(&event);
        Self {
            id: event.id,
            submission_id: event.submission_id,
            kind: event.kind,
            state: event.state.word(),
            detail,
            created_at: event.created_at,
        }
    }
}

/// One entry with its latest events.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = SubmissionDetail)]
pub(crate) struct SubmissionDetailView {
    #[serde(flatten)]
    #[schema(inline)]
    pub(crate) submission: SubmissionView,
    pub(crate) events: Vec<EventView>,
}

/// The version the person reviewed.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = ApproveSubmissionInput)]
pub(crate) struct ApproveInput {
    /// The contentHash of the version the person reviewed.
    #[schema(schema_with = hash)]
    pub(crate) content_hash: String,
}

/// The address a person or their agent brought back.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = SubmissionResultInput)]
pub(crate) struct ResultInput {
    /// Pull request or issue address on the destination's repository, or an https listing or confirmation page.
    #[schema(min_length = 8, max_length = 500)]
    pub(crate) url: String,
    #[schema(schema_with = sent_routes)]
    pub(crate) route: Option<String>,
}

fn sent_routes() -> Object {
    let word = ObjectBuilder::new().schema_type(Type::String);
    let word = word.enum_values(Some(["agent", "manual"]));
    word.default(Some(json!("manual"))).build()
}

/// Everything the person's own agent needs to send the approved entry.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = SubmissionHandoff)]
pub(crate) struct HandoffView {
    pub(crate) submission_id: Uuid,
    #[schema(schema_with = states)]
    pub(crate) state: String,
    #[schema(schema_with = hash)]
    pub(crate) content_hash: String,
    pub(crate) destination: Option<DestinationSummaryView>,
    /// The change without its checklist, which stands beside it.
    #[schema(schema_with = prepared_change)]
    pub(crate) change: Value,
    pub(crate) checklist: Vec<String>,
    /// The plan of the destination the person picked, with its price now. Null when nobody picked one: ask the person,
    /// and never buy a plan for them.
    #[schema(required = true)]
    pub(crate) plan: Option<PlanView>,
    /// What the agent does with the GitHub login on its own machine. Empty once the entry is sent.
    pub(crate) steps: Vec<String>,
    /// The page where the person sends the entry by hand, prefilled where GitHub allows it. Null once the entry is sent.
    #[schema(format = Uri)]
    pub(crate) manual_link: Option<String>,
    #[schema(schema_with = receipt)]
    pub(crate) receipt: Option<ReceiptView>,
}

/// The destination to prepare an entry for.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = PrepareSubmissionInput)]
pub(crate) struct PrepareInput {
    /// Destination id from search_destinations or recommend_destinations, such as github:owner/repo.
    #[schema(pattern = "^(github|registry|directory|platform):[a-z0-9][a-z0-9._/-]{0,158}$")]
    pub(crate) destination_id: String,
    /// Heading of the list section the product belongs in.
    #[schema(min_length = 1, max_length = 160, nullable = false)]
    pub(crate) section: Option<String>,
}

/// A member that may be left out, given, or given as null.
#[expect(
    clippy::option_option,
    reason = "a member left out keeps the draft, and null clears it"
)]
fn present<'de, D: Deserializer<'de>>(given: D) -> Result<Option<Option<String>>, D::Error> {
    Option::<String>::deserialize(given).map(Some)
}

fn draft_section() -> Object {
    written(&json!({ "type": ["string", "null"], "minLength": 1, "maxLength": 160 }))
}

fn draft_description() -> Object {
    written(&json!({
        "type": ["string", "null"],
        "minLength": 1,
        "maxLength": 4000,
        "description": "For a destination with a web form, the description its form uses instead of the profile's. Null returns to the profile's description.",
    }))
}

fn draft_entry() -> Object {
    written(&json!({
        "type": ["string", "null"],
        "minLength": 1,
        "maxLength": 1000,
        "description": "For a Markdown list, the entry line in the list's own format, without the bullet. For the MCP registry, the server description. For any other destination, the summary its issue, file, pull request or form uses instead of the profile's. Null returns to the generated entry.",
    }))
}

/// The section or the entry the person chose for a draft. A member left out keeps what the draft has.
#[expect(
    clippy::option_option,
    reason = "a member left out keeps the draft, and null clears it"
)]
#[derive(Debug, Clone, Default, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = SubmissionDraftInput)]
pub(crate) struct DraftInput {
    #[serde(default, deserialize_with = "present")]
    #[schema(schema_with = draft_section)]
    pub(crate) section: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(schema_with = draft_entry)]
    pub(crate) entry: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(schema_with = draft_description)]
    pub(crate) description: Option<Option<String>>,
}
