// SPDX-License-Identifier: Apache-2.0
//! The press releases of a product: drafted with the facts the person gives, checked for what an editor would miss,
//! approved as read and written out to paste elsewhere. Pinler sends nothing.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_http::{ApiError, ApiResult, Body, Paging, Path, Query};
use ever_pinler_mentions_api::Mentions;
use ever_pinler_module_api::{ModuleContext, Unavailable};
use ever_pinler_plugin_api::decision::Decision;
use ever_pinler_plugin_api::tool::{Member, ToolBody, ToolHints, ToolNote};
use ever_pinler_plugin_api::undo::Undo;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_text_rules::address::{is_email, is_web_address};
use ever_pinler_text_rules::characters::trim;
use ever_pinler_text_rules::limits::press_release::{ABOUT, PER_PROJECT};
use sea_orm::ActiveValue::Set;
use sea_orm::sea_query::{Expr, ExprTrait as _};
use sea_orm::{
    ActiveEnum as _, ColumnTrait as _, DbErr, EntityTrait as _, PaginatorTrait as _,
    QueryFilter as _, QueryOrder as _, QuerySelect as _,
};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};
use time::format_description::well_known::Iso8601;
use time::{Date, OffsetDateTime};
use utoipa::openapi::extensions::Extensions;
use utoipa::openapi::{
    Array, ArrayBuilder, KnownFormat, Object, ObjectBuilder, SchemaFormat, Type,
};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{Opened, open};
use crate::press::{
    Check, Content, FORMATS, KINDS, Quote, Severity, blocking_checks, checks, content_hash,
    press_quotes, written,
};
use crate::tables::kinds::ReleaseState;
use crate::tables::{profile, release};
use crate::views::words;

pub(super) const STALE: &str = "The release changed while it was saved. Read it again.";
const ARCHIVED: &str = "This release is archived. Restore it before changing it.";
const NOT_HERE: &str = "This release does not exist in the project.";
const CHANGED_SINCE_READ: &str =
    "The release changed since you read it. Read it again, then approve it.";
const STATES_SAID: &str = "Give state as draft, approved or archived.";
const FORMATS_SAID: &str = "Give format as markdown, html or text.";
const DATE_SHAPE: &str = "Give the release date as YYYY-MM-DD.";
const DATE_DAY: &str = "releaseDate must be a valid ISO 8601 date string";
const EMAIL: &str = "Give the press contact an e-mail address.";
const PAGE: &str = "Give each page as a web address.";
const QUOTE_TEXT_SAID: &str = "Give each quote a text of up to 600 characters.";
const SPEAKER_SAID: &str = "Keep a speaker under 120 characters and a role under 160.";
const BODY_SAID: &str = "Keep the announcement under 12000 characters.";

/// A release is written only on the person's word, and every change is a new revision.
fn edits() -> ToolHints {
    ToolHints::writes()
        .destructive(false)
        .idempotent(false)
        .open_world(false)
}

/// Approving, archiving and restoring the same release twice leaves it as once.
fn steps() -> ToolHints {
    ToolHints::writes()
        .destructive(false)
        .idempotent(true)
        .open_world(false)
}

pub(crate) fn list_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_press_releases"))
        .description("List the product's press releases, the latest changed first, with their text, checks and state.")
        .hints(ToolHints::reads().open_world(false))
        .rename(Member::path("id"), "projectId")
        .differs("limit", super::destinations::PAGES)
        .differs("offset", super::destinations::PAGES)
}

pub(crate) fn create_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("create_press_release"))
        .undone_by(
            Undo::by(ToolName::from_static("archive_press_release"))
                .answer("releaseId", "id"),
        )
        .description("Start a press release draft for one announcement. The closing paragraph comes from the product profile and the contact name from the outreach sender, when they exist. Ask the person for the facts before writing: what happened, when, where, the figures and who may be quoted. Then fill it in with update_press_release.")
        .hints(edits())
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn get_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_press_release"))
        .description("Read one press release with its checks. A blocking check holds the approval; a warning is advice. Pass revision to update_press_release and contentHash to approve_press_release.")
        .hints(ToolHints::reads().open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn update_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("update_press_release"))
        .changes(super::shown::release("Changes this press release and takes its approval away."))
        .description("Change a press release. Fields you leave out stay as they are; quotes and evidence are replaced whole. Use only facts, figures and quotes the person gave you, and never make up a quote. Any change drops the approval.")
        .hints(edits())
        .rename(Member::path("id"), "projectId")
        .differs("revision", "A revision is a 32-bit number, which the schema now states with its maximum.")
        .differs("quotes", "The defaults of a quote stand in the schema now: an empty speaker and role, and not confirmed, as before.")
}

pub(crate) fn approve_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("approve_press_release"))
        .description("Approve the exact release the person read, by its contentHash. Show them the whole text first and approve only after they agree. Refused while a blocking check remains. Approving sends nothing. A program with a key is always refused: the person then approves the release in Pinler.")
        .hints(steps())
        .rename(Member::path("id"), "projectId")
        .a_person_decides(
            Decision::new("Approves this press release exactly as it stands here. Approving sends nothing.")
                .read_by(ToolName::from_static("get_press_release"))
                .shows("Headline", "headline")
                .shows("Subheading", "subheading")
                .shows("City", "city")
                .shows("Release date", "releaseDate")
                .shows("Announcement", "body")
                .shows("Quotes", "quotes[].text")
                .shows("Quoted people", "quotes[].speaker")
                .shows("About", "about")
                .shows("Press contact", "contactName")
                .shows("Contact e-mail", "contactEmail")
                .version("contentHash"),
        )
}

pub(crate) fn archive_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("archive_press_release"))
        .undone_by(Undo::by(ToolName::from_static("restore_press_release")))
        .changes(super::shown::release(
            "Moves this press release into the archive.",
        ))
        .description(
            "Put a press release away without deleting it. restore_press_release brings it back.",
        )
        .hints(steps())
        .rename(Member::path("id"), "projectId")
        .body(ToolBody::EmptyObject)
}

pub(crate) fn restore_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("restore_press_release"))
        .undone_by(
            Undo::by(ToolName::from_static("archive_press_release")).answer("releaseId", "id"),
        )
        .changes(super::shown::release("Takes this press release out of the archive."))
        .description("Bring an archived press release back as it was, with its approval when the text still is the approved one.")
        .hints(steps())
        .rename(Member::path("id"), "projectId")
        .body(ToolBody::EmptyObject)
}

pub(crate) fn export_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("export_press_release"))
        .description("Get the whole press release as Markdown, HTML or plain text to paste elsewhere. approved says whether this text is the approved one: give an outlet only an approved release.")
        .hints(ToolHints::reads().open_world(false))
        .rename(Member::path("id"), "projectId")
        .differs("format", "The default of markdown stands in the schema now; without format the release comes as Markdown as before.")
}

/// The sentence a refusal of this value says.
fn said(sentence: &str) -> Extensions {
    Extensions::from_iter([("x-message", json!(sentence))])
}

fn kinds() -> Object {
    words(&KINDS)
}

fn states() -> Object {
    words(&ReleaseState::WORDS)
}

fn severities() -> Object {
    words(&["blocking", "warning"])
}

fn formats() -> Object {
    words(&FORMATS)
}

fn state_asked() -> Object {
    let word = ObjectBuilder::new().schema_type(Type::String);
    let word = word.enum_values(Some(ReleaseState::WORDS));
    word.extensions(Some(said(STATES_SAID))).build()
}

fn format_asked() -> Object {
    let word = ObjectBuilder::new().schema_type(Type::String);
    let word = word
        .enum_values(Some(FORMATS))
        .default(Some(json!("markdown")));
    let word = word.description(Some("Defaults to markdown."));
    word.extensions(Some(said(FORMATS_SAID))).build()
}

/// Which releases the list shows.
#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct StateAsked {
    #[param(schema_with = state_asked)]
    state: Option<String>,
}

/// How the release is written out.
#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct FormatAsked {
    #[param(schema_with = format_asked)]
    format: Option<String>,
}

/// A member of a change that is left out, cleared with null or given.
#[derive(Debug, Clone, Default)]
enum Change<T> {
    #[default]
    Kept,
    Cleared,
    Given(T),
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Change<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let given = Option::<T>::deserialize(deserializer)?;
        Ok(given.map_or(Self::Cleared, Self::Given))
    }
}

impl<T> Change<T> {
    /// The value after the change, from the value before it.
    fn applied(self, current: Option<T>) -> Option<T> {
        match self {
            Self::Kept => current,
            Self::Cleared => None,
            Self::Given(value) => Some(value),
        }
    }
}

/// The announcement to start.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = PressReleaseCreateInput)]
pub(crate) struct CreateInput {
    #[schema(schema_with = kinds)]
    kind: String,
    #[schema(nullable = false, min_length = 1, max_length = 200, extensions(("x-trim" = json!(true))))]
    headline: Option<String>,
}

/// One quote as the person gave it. The speaker and the role may wait while the release is a draft.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = PressQuote)]
pub(crate) struct QuoteView {
    #[schema(min_length = 1, max_length = 600, extensions(("x-message" = json!(QUOTE_TEXT_SAID))))]
    text: String,
    #[schema(required = false, max_length = 120, default = "", extensions(("x-message" = json!(SPEAKER_SAID))))]
    speaker: String,
    /// The speaker's role and organization.
    #[schema(required = false, max_length = 160, default = "", extensions(("x-message" = json!(SPEAKER_SAID))))]
    role: String,
    /// True only when the person told you the speaker agreed to be quoted with exactly these words.
    #[schema(required = false, default = false)]
    confirmed: bool,
}

impl From<Quote> for QuoteView {
    fn from(quote: Quote) -> Self {
        Self {
            text: quote.text,
            speaker: quote.speaker,
            role: quote.role,
            confirmed: quote.confirmed,
        }
    }
}

/// A change to a release. A member left out keeps its value.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = PressReleaseUpdateInput)]
pub(crate) struct UpdateInput {
    /// The revision you read.
    #[schema(minimum = 1)]
    revision: i32,
    #[schema(schema_with = kinds)]
    kind: Option<String>,
    /// 120 characters or fewer, or the approval is refused.
    #[schema(nullable = false, max_length = 200, extensions(("x-trim" = json!(true))))]
    headline: Option<String>,
    #[serde(default)]
    #[schema(value_type = Option<String>, min_length = 1, max_length = 300)]
    subheading: Change<String>,
    #[schema(nullable = false, max_length = 120, extensions(("x-trim" = json!(true))))]
    city: Option<String>,
    /// The day on the date line, as YYYY-MM-DD.
    #[serde(default)]
    #[schema(value_type = Option<String>, format = Date)]
    release_date: Change<String>,
    /// The announcement, 200 to 800 words. A blank line starts a new paragraph. Put quotes in quotes.
    #[schema(nullable = false, max_length = 12000, extensions(("x-message" = json!(BODY_SAID))))]
    body: Option<String>,
    #[schema(value_type = Option<Vec<QuoteView>>, nullable = false, max_items = 5)]
    quotes: Option<Vec<Value>>,
    #[schema(schema_with = evidence_asked)]
    evidence: Option<Vec<String>>,
    /// The closing paragraph about the product or company.
    #[schema(nullable = false, max_length = 2000, extensions(("x-trim" = json!(true))))]
    about: Option<String>,
    #[schema(nullable = false, max_length = 120, extensions(("x-trim" = json!(true))))]
    contact_name: Option<String>,
    #[serde(default)]
    #[schema(value_type = Option<String>, format = Email, extensions(("x-trim" = json!(true)), ("x-message" = json!(EMAIL))))]
    contact_email: Change<String>,
}

/// The approval of the version the person read.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = PressReleaseApproveInput)]
pub(crate) struct ApproveInput {
    #[schema(pattern = "^[a-f0-9]{64}$")]
    content_hash: String,
}

/// One thing an editor would miss.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[schema(as = PressReleaseCheck)]
pub(crate) struct CheckView {
    code: String,
    #[schema(schema_with = severities)]
    severity: String,
    message: String,
}

impl From<Check> for CheckView {
    fn from(check: Check) -> Self {
        let severity = match check.severity {
            Severity::Blocking => "blocking",
            Severity::Warning => "warning",
        };
        Self {
            code: check.code,
            severity: severity.to_owned(),
            message: check.message,
        }
    }
}

/// A press release with what an editor would miss in it.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = PressRelease)]
pub(crate) struct ReleaseView {
    id: Uuid,
    #[schema(schema_with = states)]
    state: String,
    #[schema(schema_with = kinds)]
    kind: String,
    headline: String,
    #[schema(required = true)]
    subheading: Option<String>,
    city: String,
    #[schema(required = true, format = Date)]
    release_date: Option<String>,
    body: String,
    quotes: Vec<QuoteView>,
    evidence: Vec<String>,
    about: String,
    contact_name: String,
    #[schema(required = true)]
    contact_email: Option<String>,
    checks: Vec<CheckView>,
    content_hash: String,
    /// The text is exactly the one that was approved.
    approved: bool,
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime, required = true)]
    approved_at: Option<OffsetDateTime>,
    revision: i32,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    created_at: OffsetDateTime,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    updated_at: OffsetDateTime,
}

/// How many releases of the project are in each state, whatever the list shows.
#[derive(Debug, Clone, Default, Serialize, ToSchema)]
#[schema(as = PressReleaseCounts)]
pub(crate) struct CountsView {
    draft: u64,
    approved: u64,
    archived: u64,
}

/// One page of the project's releases.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[schema(as = PressReleaseList)]
pub(crate) struct ListView {
    releases: Vec<ReleaseView>,
    total: u64,
    counts: CountsView,
    limit: u64,
    offset: u64,
}

/// The release written out.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = PressReleaseExport)]
pub(crate) struct ExportView {
    #[schema(schema_with = formats)]
    format: String,
    approved: bool,
    content_hash: String,
    content: String,
}

/// The pages of a change, each a web address.
fn evidence_asked() -> Array {
    let page = ObjectBuilder::new().schema_type(Type::String);
    let page = page
        .format(Some(SchemaFormat::KnownFormat(KnownFormat::Uri)))
        .max_length(Some(2048))
        .extensions(Some(said(PAGE)));
    let pages = ArrayBuilder::new().items(page).max_items(Some(10));
    let description = "Pages that back the announcement. Funding and partnerships need one. They stay out of the text.";
    pages.description(Some(description)).build()
}

fn conflict(sentence: impl Into<String>) -> Problem {
    Problem::conflict("press_release_conflict", sentence)
}

/// The day as the date line and the hash take it.
fn day_text(day: Date) -> String {
    let month = u8::from(day.month());
    format!("{:04}-{month:02}-{:02}", day.year(), day.day())
}

/// A day of the calendar written as YYYY-MM-DD, or the old refusal.
fn day_of(text: &str) -> Result<Date, Problem> {
    let shaped = text.len() == 10
        && text.char_indices().all(|(at, character)| {
            let dash = at == 4 || at == 7;
            (dash && character == '-') || (!dash && character.is_ascii_digit())
        });
    if !shaped {
        return Err(Problem::bad_request(DATE_SHAPE));
    }
    Date::parse(text, &Iso8601::DATE).map_err(|_| Problem::bad_request(DATE_DAY))
}

/// The first part of a text, at most `most` units long as the old server counted them.
fn cut(text: &str, most: usize) -> String {
    let mut units = 0;
    let kept = text.chars().take_while(|character| {
        units += character.len_utf16();
        units <= most
    });
    kept.collect()
}

fn content_of(row: &release::Model) -> Result<Content, DbErr> {
    let read = |error: serde_json::Error| DbErr::Json(error.to_string());
    Ok(Content {
        kind: row.kind.clone(),
        headline: row.headline.clone(),
        subheading: row.subheading.clone(),
        city: row.city.clone(),
        release_date: row.release_date.map(day_text),
        body: row.body.clone(),
        quotes: serde_json::from_value(row.quotes.clone()).map_err(read)?,
        evidence: serde_json::from_value(row.evidence.clone()).map_err(read)?,
        about: row.about.clone(),
        contact_name: row.contact_name.clone(),
        contact_email: row.contact_email.clone(),
    })
}

fn is_approved(row: &release::Model) -> bool {
    row.approved_hash.as_deref() == Some(row.content_hash.as_str())
}

fn view_of(row: release::Model) -> Result<ReleaseView, DbErr> {
    let content = content_of(&row)?;
    let found = checks(&content).into_iter().map(CheckView::from).collect();
    Ok(ReleaseView {
        id: row.id,
        state: row.state.to_value(),
        approved: is_approved(&row),
        kind: content.kind,
        headline: content.headline,
        subheading: content.subheading,
        city: content.city,
        release_date: content.release_date,
        body: content.body,
        quotes: content.quotes.into_iter().map(QuoteView::from).collect(),
        evidence: content.evidence,
        about: content.about,
        contact_name: content.contact_name,
        contact_email: content.contact_email,
        checks: found,
        content_hash: row.content_hash,
        approved_at: row.approved_at,
        revision: row.revision,
        created_at: row.created_at,
        updated_at: row.updated_at,
    })
}

/// The columns that hold what a release says.
fn written_into(content: &Content, row: &mut release::ActiveModel) -> Result<(), DbErr> {
    let stored = |error: serde_json::Error| DbErr::Json(error.to_string());
    let day = content.release_date.as_deref().map(|day| day_of(day).ok());
    row.kind = Set(content.kind.clone());
    row.headline = Set(content.headline.clone());
    row.subheading = Set(content.subheading.clone());
    row.city = Set(content.city.clone());
    row.release_date = Set(day.flatten());
    row.body = Set(content.body.clone());
    row.quotes = Set(serde_json::to_value(&content.quotes).map_err(stored)?);
    row.evidence = Set(serde_json::to_value(&content.evidence).map_err(stored)?);
    row.about = Set(content.about.clone());
    row.contact_name = Set(content.contact_name.clone());
    row.contact_email = Set(content.contact_email.clone());
    row.content_hash = Set(content_hash(content));
    Ok(())
}

/// The release of the project, or the old refusal.
async fn found(txn: &TenantTxn, project: ProjectId, id: Uuid) -> ApiResult<release::Model> {
    let row = release::Entity::find_by_id(id)
        .filter(release::Column::ProjectId.eq(project.uuid()))
        .one(txn.conn())
        .await?;
    row.ok_or_else(|| Problem::not_found(NOT_HERE))
        .map_err(ApiError::from)
}

/// Saves a new revision, unless someone saved one since the release was read.
pub(super) async fn save(
    txn: &TenantTxn,
    row: &release::Model,
    mut change: release::ActiveModel,
    now: OffsetDateTime,
) -> ApiResult<release::Model> {
    change.revision = Set(row.revision + 1);
    change.updated_at = Set(now);
    let update = release::Entity::update_many().set(change);
    let this_one = update.filter(release::Column::Id.eq(row.id));
    let unchanged = this_one.filter(release::Column::Revision.eq(row.revision));
    let saved = unchanged.exec(txn.conn()).await?;
    if saved.rows_affected == 0 {
        return Err(conflict(STALE).into());
    }
    let saved = release::Entity::find_by_id(row.id).one(txn.conn()).await?;
    saved.ok_or_else(|| conflict(STALE).into())
}

/// Answers with the release as it is now, leaving nothing changed.
async fn as_is(txn: TenantTxn, row: release::Model) -> ApiResult<Json<ReleaseView>> {
    txn.rollback().await?;
    Ok(Json(view_of(row)?))
}

/// Answers with the release as it was saved.
async fn as_saved(txn: TenantTxn, row: release::Model) -> ApiResult<Json<ReleaseView>> {
    let shown = view_of(row)?;
    txn.commit().await?;
    Ok(Json(shown))
}

/// How many releases of the project are in each state.
async fn counts_of(txn: &TenantTxn, project: ProjectId) -> Result<CountsView, DbErr> {
    let tallies: Vec<(ReleaseState, i64)> = release::Entity::find()
        .select_only()
        .column(release::Column::State)
        .column_as(Expr::col(release::Column::Id).count(), "total")
        .filter(release::Column::ProjectId.eq(project.uuid()))
        .group_by(release::Column::State)
        .into_tuple()
        .all(txn.conn())
        .await?;
    let mut counts = CountsView::default();
    for (state, total) in tallies {
        let total = u64::try_from(total).unwrap_or_default();
        match state {
            ReleaseState::Draft => counts.draft = total,
            ReleaseState::Approved => counts.approved = total,
            ReleaseState::Archived => counts.archived = total,
        }
    }
    Ok(counts)
}

/// List press releases
///
/// Press releases, the latest changed first. Counts give how many are in each state, whatever the state filter.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/press-releases",
    operation_id = "listPressReleases",
    tag = "Submissions",
    params(("id" = Uuid, Path, description = "The project."), StateAsked, Paging),
    responses((status = 200, description = "Successful response.", body = ListView))
)]
pub(crate) async fn list_press_releases(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(asked): Query<StateAsked>,
    Query(paging): Query<Paging>,
) -> ApiResult<Json<ListView>> {
    let state = asked.state.as_deref().map(ReleaseState::parse);
    let state = state.map(|found| found.ok_or_else(|| Problem::bad_request(STATES_SAID)));
    let state = state.transpose()?;
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let mut shown = release::Entity::find().filter(release::Column::ProjectId.eq(project.uuid()));
    if let Some(state) = state {
        shown = shown.filter(release::Column::State.eq(state));
    }
    let rows = shown
        .order_by_desc(release::Column::UpdatedAt)
        .order_by_asc(release::Column::Id)
        .limit(paging.limit())
        .offset(paging.offset())
        .all(txn.conn())
        .await?;
    let counts = counts_of(&txn, project).await?;
    txn.rollback().await?;
    let total = match state {
        None => counts.draft + counts.approved + counts.archived,
        Some(ReleaseState::Draft) => counts.draft,
        Some(ReleaseState::Approved) => counts.approved,
        Some(ReleaseState::Archived) => counts.archived,
    };
    let releases = rows.into_iter().map(view_of);
    Ok(Json(ListView {
        releases: releases.collect::<Result<_, _>>()?,
        total,
        counts,
        limit: paging.limit(),
        offset: paging.offset(),
    }))
}

/// The name under which the project writes to other sites. Nothing without the module that keeps it.
async fn outreach_sender(
    cx: &ModuleContext,
    caller: &Principal,
    project: ProjectId,
) -> ApiResult<Option<String>> {
    match cx.service::<dyn Mentions>(&TenantScope::of(caller)).await {
        Ok(mentions) => Ok(mentions
            .sender_name(&cx.call(&caller.workspace), project)
            .await?),
        Err(Unavailable::Failed(why)) => Err(Unavailable::Failed(why).into()),
        Err(_) => Ok(None),
    }
}

/// Start a press release
///
/// Starts a draft. The closing paragraph comes from the product profile and the contact name from the outreach sender,
/// when they exist. A project keeps at most 200 releases.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/press-releases",
    operation_id = "createPressRelease",
    tag = "Submissions",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = CreateInput,
    responses((status = 201, description = "Successful response.", body = ReleaseView))
)]
pub(crate) async fn create_press_release(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<CreateInput>,
) -> ApiResult<(StatusCode, Json<ReleaseView>)> {
    let contact_name = outreach_sender(&cx, &caller, ProjectId(id)).await?;
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let kept = release::Entity::find()
        .filter(release::Column::ProjectId.eq(project.uuid()))
        .count(txn.conn())
        .await?;
    if kept >= u64::try_from(PER_PROJECT).unwrap_or(u64::MAX) {
        let sentence =
            format!("A project keeps at most {PER_PROJECT} releases. Reuse an older one.");
        return Err(conflict(sentence).into());
    }
    let profile = profile::Entity::find_by_id(project.uuid())
        .one(txn.conn())
        .await?;
    let content = Content {
        kind: input.kind,
        headline: input.headline.unwrap_or_default(),
        subheading: None,
        city: String::new(),
        release_date: None,
        body: String::new(),
        quotes: Vec::new(),
        evidence: Vec::new(),
        about: profile.map_or_else(String::new, |found| cut(&found.description, ABOUT)),
        contact_name: contact_name.unwrap_or_default(),
        contact_email: None,
    };
    let now = cx.now();
    let mut row = release::ActiveModel {
        id: Set(cx.ids().next()),
        workspace_id: Set(caller.workspace.id.uuid()),
        project_id: Set(project.uuid()),
        state: Set(ReleaseState::Draft),
        approved_hash: Set(None),
        approved_at: Set(None),
        revision: Set(1),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    };
    written_into(&content, &mut row)?;
    let saved = release::Entity::insert(row)
        .exec_with_returning(txn.conn())
        .await?;
    let shown = view_of(saved)?;
    txn.commit().await?;
    Ok((StatusCode::CREATED, Json(shown)))
}

/// Read a press release and its checks
///
/// The checks are computed from the release as it is now. A blocking check holds the approval; a warning is advice.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/press-releases/{releaseId}",
    operation_id = "getPressRelease",
    tag = "Submissions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("releaseId" = Uuid, Path, description = "The release.")
    ),
    responses((status = 200, description = "Successful response.", body = ReleaseView))
)]
pub(crate) async fn get_press_release(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, release_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<ReleaseView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let row = found(&txn, project, release_id).await?;
    as_is(txn, row).await
}

/// The refusals the old server gave before it looked for the release.
fn checked_change(input: &UpdateInput) -> Result<(), Problem> {
    if let Change::Given(day) = &input.release_date {
        day_of(day)?;
    }
    let wrong_email = matches!(&input.contact_email, Change::Given(email) if !is_email(email));
    if wrong_email {
        return Err(Problem::bad_request(EMAIL));
    }
    let mut pages = input.evidence.iter().flatten();
    if pages.any(|page| !is_web_address(page, &["https", "http"])) {
        return Err(Problem::bad_request(PAGE));
    }
    Ok(())
}

/// What the release says after the change. A subheading of spaces alone is none.
fn changed(input: UpdateInput, current: Content) -> Result<Content, Problem> {
    let quotes = match input.quotes {
        None => current.quotes,
        Some(items) => press_quotes(&items).map_err(Problem::bad_request)?,
    };
    let subheading = input.subheading.applied(current.subheading);
    let subheading = subheading.map(|text| trim(&text).to_owned());
    Ok(Content {
        kind: input.kind.unwrap_or(current.kind),
        headline: input.headline.unwrap_or(current.headline),
        subheading: subheading.filter(|text| !text.is_empty()),
        city: input.city.unwrap_or(current.city),
        release_date: input.release_date.applied(current.release_date),
        body: input.body.unwrap_or(current.body),
        quotes,
        evidence: input.evidence.unwrap_or(current.evidence),
        about: input.about.unwrap_or(current.about),
        contact_name: input.contact_name.unwrap_or(current.contact_name),
        contact_email: input.contact_email.applied(current.contact_email),
    })
}

/// Change a press release
///
/// Leaving a field out keeps it. Any change puts the release back to draft and drops its approval. Refused when the
/// revision is not the current one or the release is archived.
#[utoipa::path(
    patch,
    path = "/v1/projects/{id}/press-releases/{releaseId}",
    operation_id = "updatePressRelease",
    tag = "Submissions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("releaseId" = Uuid, Path, description = "The release.")
    ),
    request_body = UpdateInput,
    responses((status = 200, description = "Successful response.", body = ReleaseView))
)]
pub(crate) async fn update_press_release(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, release_id)): Path<(Uuid, Uuid)>,
    Body(input): Body<UpdateInput>,
) -> ApiResult<Json<ReleaseView>> {
    checked_change(&input)?;
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let row = found(&txn, project, release_id).await?;
    if row.state == ReleaseState::Archived {
        return Err(conflict(ARCHIVED).into());
    }
    if input.revision != row.revision {
        let sentence = format!(
            "The release changed since revision {}. Read it again.",
            input.revision
        );
        return Err(conflict(sentence).into());
    }
    let next = changed(input, content_of(&row)?)?;
    if content_hash(&next) == row.content_hash {
        return as_is(txn, row).await;
    }
    let mut change = release::ActiveModel {
        state: Set(ReleaseState::Draft),
        approved_hash: Set(None),
        approved_at: Set(None),
        ..Default::default()
    };
    written_into(&next, &mut change)?;
    let saved = save(&txn, &row, change, cx.now()).await?;
    as_saved(txn, saved).await
}

/// Approve the exact release that was read
///
/// Pass the contentHash of the version the person read. Refused while a blocking check remains or when the release
/// changed since. Approving sends nothing.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/press-releases/{releaseId}/approve",
    operation_id = "approvePressRelease",
    tag = "Submissions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("releaseId" = Uuid, Path, description = "The release.")
    ),
    request_body = ApproveInput,
    responses((status = 200, description = "Successful response.", body = ReleaseView))
)]
pub(crate) async fn approve_press_release(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, release_id)): Path<(Uuid, Uuid)>,
    Body(input): Body<ApproveInput>,
) -> ApiResult<Json<ReleaseView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let row = found(&txn, project, release_id).await?;
    if row.state == ReleaseState::Archived {
        return Err(conflict(ARCHIVED).into());
    }
    if input.content_hash != row.content_hash {
        return Err(conflict(CHANGED_SINCE_READ).into());
    }
    if row.state == ReleaseState::Approved {
        return as_is(txn, row).await;
    }
    let holding = blocking_checks(checks(&content_of(&row)?));
    if let Some(problem) = holding.into_iter().next() {
        return Err(Problem::bad_request(problem.message).into());
    }
    let now = cx.now();
    let change = release::ActiveModel {
        state: Set(ReleaseState::Approved),
        approved_hash: Set(Some(row.content_hash.clone())),
        approved_at: Set(Some(now)),
        ..Default::default()
    };
    let saved = save(&txn, &row, change, now).await?;
    as_saved(txn, saved).await
}

/// Archive a press release
///
/// Puts the release away without deleting it. restorePressRelease brings it back.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/press-releases/{releaseId}/archive",
    operation_id = "archivePressRelease",
    tag = "Submissions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("releaseId" = Uuid, Path, description = "The release.")
    ),
    responses((status = 200, description = "Successful response.", body = ReleaseView))
)]
pub(crate) async fn archive_press_release(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, release_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<ReleaseView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let row = found(&txn, project, release_id).await?;
    if row.state == ReleaseState::Archived {
        return as_is(txn, row).await;
    }
    let change = release::ActiveModel {
        state: Set(ReleaseState::Archived),
        ..Default::default()
    };
    let saved = save(&txn, &row, change, cx.now()).await?;
    as_saved(txn, saved).await
}

/// Restore an archived press release
///
/// Brings the release back as it was: approved when its text still is the approved one, else a draft.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/press-releases/{releaseId}/restore",
    operation_id = "restorePressRelease",
    tag = "Submissions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("releaseId" = Uuid, Path, description = "The release.")
    ),
    responses((status = 200, description = "Successful response.", body = ReleaseView))
)]
pub(crate) async fn restore_press_release(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, release_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<ReleaseView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let row = found(&txn, project, release_id).await?;
    if row.state != ReleaseState::Archived {
        return as_is(txn, row).await;
    }
    let state = if is_approved(&row) {
        ReleaseState::Approved
    } else {
        ReleaseState::Draft
    };
    let change = release::ActiveModel {
        state: Set(state),
        ..Default::default()
    };
    let saved = save(&txn, &row, change, cx.now()).await?;
    as_saved(txn, saved).await
}

/// Export a press release as Markdown, HTML or plain text
///
/// The whole release: headline, date line, text, quotes with their speakers, closing paragraph and press contact.
/// Evidence pages are left out. approved says whether this text is the approved one.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/press-releases/{releaseId}/export",
    operation_id = "exportPressRelease",
    tag = "Submissions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("releaseId" = Uuid, Path, description = "The release."),
        FormatAsked
    ),
    responses((status = 200, description = "Successful response.", body = ExportView))
)]
pub(crate) async fn export_press_release(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, release_id)): Path<(Uuid, Uuid)>,
    Query(asked): Query<FormatAsked>,
) -> ApiResult<Json<ExportView>> {
    let format = asked.format.unwrap_or_else(|| "markdown".to_owned());
    if !FORMATS.contains(&format.as_str()) {
        return Err(Problem::bad_request(FORMATS_SAID).into());
    }
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let row = found(&txn, project, release_id).await?;
    txn.rollback().await?;
    let content = written(&content_of(&row)?, &format);
    Ok(Json(ExportView {
        approved: is_approved(&row),
        content_hash: row.content_hash,
        format,
        content,
    }))
}
