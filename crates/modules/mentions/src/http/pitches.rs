// SPDX-License-Identifier: Apache-2.0
//! Pitches: prepared for a page a person shortlisted, written by a person or an agent, and closed. Nothing here sends
//! one.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_db::TenantTxn;
use ever_pinler_http::{ApiResult, Body, Paging, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_page_text::visible_text;
use ever_pinler_plugin_api::outbound::Outbound;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use ever_pinler_plugin_api::undo::Undo;
use ever_pinler_text_rules::address::{is_email, is_web_address};
use ever_pinler_text_rules::limits::pitch::PAGE_TEXT;
use sea_orm::ActiveValue::Set;
use serde::{Deserialize, Deserializer};
use utoipa::openapi::extensions::Extensions;
use utoipa::openapi::{KnownFormat, Object, ObjectBuilder, SchemaFormat, Type};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::pitch_views::{PitchDetailView, PitchesView};
use super::prospects::{PAGES, found, no_prospect};
use super::questions::WIDER;
use super::sender::BLANK;
use super::{Opened, open};
use crate::domain::pitches::fields::{Change, Fields, Known, default_kind};
use crate::domain::pitches::kinds::{ConsentRegion, PitchKind, PitchOrigin, PitchState};
use crate::domain::pitches::message::{Sender, footer_text};
use crate::domain::pitches::recipient::default_recipient;
use crate::domain::pitches::refusals::{closed_message, prospect_filter, state_filter};
use crate::domain::pitches::region::{consent_region, page_language_tag};
use crate::domain::pitches::sentences::SHORTLIST_FIRST;
use crate::domain::pitches::view::{PitchView, ProspectLabel};
use crate::domain::reasons::ReasonKind;
use crate::domain::text::cut;
use crate::domain::threads::kinds::PitchPurpose;
use crate::domain::threads::steps::next_step;
use crate::page_reader;
use crate::pitches::facts::{About, Facts, quotable};
use crate::pitches::version::{Held, save};
use crate::pitches::{self as store, NewPitch, Which, fields_of, label_of, view};
use crate::tables::kinds::{PageState, ProspectState};
use crate::tables::{pitch, prospect};
use crate::{prospects, settings, threads};

const NO_PITCH: &str = "This pitch is not in this project.";
pub(super) const NOT_PREPARED: &str = "The pitch could not be prepared. Try again.";
const RECIPIENT: &str = "Give the recipient as an e-mail address.";
const TARGET: &str = "Give the page you propose as a web address.";
const SUBJECT: &str = "Keep the subject under 200 characters.";
const BODY: &str = "Keep the pitch under 5000 characters.";
const DRAFT_SUBJECT: &str = "Keep the subject between 1 and 200 characters.";
const DRAFT_BODY: &str = "Keep the pitch between 1 and 5000 characters.";
const SKIP_REASON: &str = "Say why you skip it, in up to 300 characters.";
/// The protocols of a page a pitch proposes.
pub(super) const WEB: [&str; 2] = ["https", "http"];

pub(super) fn conflict(sentence: impl Into<String>) -> Problem {
    Problem::conflict("pitch_conflict", sentence)
}

pub(super) fn no_pitch() -> Problem {
    Problem::not_found(NO_PITCH)
}

pub(crate) fn prepare_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("prepare_pitch"))
        .undone_by(
            Undo::by(ToolName::from_static("skip_pitch"))
                .answer("pitchId", "id")
                .fixed("reason", "Taken back."),
        )
        .changes(super::shown::prospect("Begins a pitch to this page."))
        .description("Start an empty pitch for a shortlisted prospect. Pinler reads the page once so quotes can be checked against it. The recipient defaults to an address the page shows and the proposed page to the product website. Asking again returns the open pitch, and reads the page again when it could not be read before. Nothing is sent. Once a pitch to the prospect was sent, its thread holds what comes next: see list_outreach.")
        .hints(hints.open_world(true))
        .rename(Member::path("id"), "projectId")
        .differs("recipientName", BLANK)
}

pub(crate) fn list_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_pitches"))
        .description("List pitches, the latest changed first, with their checks and state (draft, approved, sent, skipped). Counts give how many are in each state.")
        .hints(ToolHints::reads().open_world(false))
        .rename(Member::path("id"), "projectId")
        .differs("limit", PAGES)
        .differs("offset", PAGES)
}

pub(crate) fn get_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_pitch"))
        .description("Read one pitch with its checks, its content hash and the page text it was prepared from. Quote the page word for word: a quote that is not on it blocks the approval.")
        .hints(ToolHints::reads().open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn update_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("update_pitch"))
        .changes(super::shown::pitch("Changes this pitch."))
        .description("Change the kind, the recipient (null removes it), the greeting name, the proposed page of the project's own site, the subject or the text, sending the revision read. A change to what is sent drops the approval.")
        .hints(hints.open_world(false))
        .rename(Member::path("id"), "projectId")
        .differs("revision", WIDER)
        .differs("recipientName", BLANK)
}

pub(crate) fn draft_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("submit_pitch_draft"))
        .changes(super::shown::pitch("Replaces the text of this pitch and takes its approval away."))
        .description("Hand over a pitch you wrote: the subject and plain text body, without a signature (Pinler adds the sender footer), sending the revision read. Quote the page word for word, link the proposed page, offer no money and use only facts the product profile gives.")
        .hints(hints.open_world(false))
        .rename(Member::path("id"), "projectId")
        .differs("revision", WIDER)
}

pub(crate) fn skip_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("skip_pitch"))
        .changes(super::shown::pitch("Leaves this pitch out."))
        .description("Close a draft or approved pitch with the reason the person gave. A new pitch can be prepared later.")
        .hints(hints.open_world(false))
        .rename(Member::path("id"), "projectId")
}

/// Which pitches. A wrong value is refused here, before the page of the list is read.
#[derive(Debug, Clone, Copy, Deserialize, IntoParams)]
#[serde(try_from = "FilterSent")]
pub(crate) struct Asked {
    #[param(schema_with = state_asked, required = false)]
    state: Option<PitchState>,
    /// Only the pitches of this prospect.
    #[serde(rename = "prospectId")]
    #[param(schema_with = id_as_sent, required = false)]
    prospect_id: Option<Uuid>,
}

/// The filters of a list of pitches or threads as they came in the address.
#[derive(Debug, Deserialize)]
pub(super) struct FilterSent {
    pub(super) state: Option<String>,
    #[serde(rename = "prospectId")]
    pub(super) prospect_id: Option<String>,
}

impl TryFrom<FilterSent> for Asked {
    type Error = &'static str;

    fn try_from(sent: FilterSent) -> Result<Self, Self::Error> {
        Ok(Self {
            state: state_filter(sent.state.as_deref())?,
            prospect_id: prospect_filter(sent.prospect_id.as_deref())?,
        })
    }
}

/// The type reads both values itself, because each has a sentence of its own.
pub(super) fn word_as_sent(words: &[&str]) -> Object {
    ObjectBuilder::new()
        .schema_type(Type::String)
        .enum_values(Some(words.iter().copied()))
        .extensions(Some(Extensions::from_iter([("x-as-sent", true)])))
        .build()
}

pub(super) fn id_as_sent() -> Object {
    ObjectBuilder::new()
        .schema_type(Type::String)
        .format(Some(SchemaFormat::KnownFormat(KnownFormat::Uuid)))
        .extensions(Some(Extensions::from_iter([("x-as-sent", true)])))
        .build()
}

fn state_asked() -> Object {
    word_as_sent(&["draft", "approved", "sent", "skipped"])
}

/// The kinds of a pitch, for a member that may be left out and is never null.
fn kind_asked() -> Object {
    ObjectBuilder::new()
        .schema_type(Type::String)
        .enum_values(Some(PitchKind::ALL.iter().map(|kind| kind.as_str())))
        .extensions(Some(Extensions::from_iter([("x-refuses-null", true)])))
        .build()
}

/// A pitch to start.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = PitchPrepareInput)]
pub(crate) struct PrepareInput {
    prospect_id: Uuid,
    #[schema(inline, nullable = false)]
    kind: Option<PitchKind>,
    #[schema(nullable = false, format = Email, extensions(("x-trim" = json!(true)), ("x-message" = json!(RECIPIENT))))]
    recipient: Option<String>,
    #[schema(max_length = 120, extensions(("x-trim" = json!(true)), ("x-blank-is-null" = json!(true))))]
    recipient_name: Option<String>,
    /// A page of the project's own site.
    #[schema(nullable = false, format = Uri, extensions(("x-message" = json!(TARGET))))]
    target_url: Option<String>,
}

/// A member that is there, null included. One that is left out stays as it was.
#[expect(
    clippy::option_option,
    reason = "a member that is not named stays, and null takes the value away"
)]
pub(super) fn named<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Option<String>>, D::Error> {
    Option::deserialize(deserializer).map(Some)
}

/// A change to a pitch. A member left out keeps its value.
#[expect(
    clippy::option_option,
    reason = "a member that is not named stays, and null takes the value away"
)]
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = PitchUpdateInput)]
pub(crate) struct UpdateInput {
    #[schema(minimum = 1)]
    revision: i32,
    #[schema(schema_with = kind_asked, required = false)]
    kind: Option<PitchKind>,
    /// null removes the recipient.
    #[serde(default, deserialize_with = "named")]
    #[schema(value_type = Option<String>, format = Email, extensions(("x-trim" = json!(true)), ("x-blank-is-null" = json!(true)), ("x-message" = json!(RECIPIENT))))]
    recipient: Option<Option<String>>,
    #[serde(default, deserialize_with = "named")]
    #[schema(value_type = Option<String>, max_length = 120, extensions(("x-trim" = json!(true)), ("x-blank-is-null" = json!(true))))]
    recipient_name: Option<Option<String>>,
    #[schema(nullable = false, format = Uri, extensions(("x-refuses-null" = json!(true)), ("x-message" = json!(TARGET))))]
    target_url: Option<String>,
    #[schema(nullable = false, max_length = 200, extensions(("x-refuses-null" = json!(true)), ("x-message" = json!(SUBJECT))))]
    subject: Option<String>,
    #[schema(nullable = false, max_length = 5000, extensions(("x-refuses-null" = json!(true)), ("x-message" = json!(BODY))))]
    body: Option<String>,
}

/// A text an agent wrote.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = PitchDraftInput)]
pub(crate) struct DraftInput {
    #[schema(minimum = 1)]
    revision: i32,
    #[schema(min_length = 1, max_length = 200, extensions(("x-message" = json!(DRAFT_SUBJECT))))]
    subject: String,
    #[schema(min_length = 1, max_length = 5000, extensions(("x-message" = json!(DRAFT_BODY))))]
    body: String,
}

/// Why a pitch is closed.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = PitchSkipInput)]
pub(crate) struct SkipInput {
    #[schema(min_length = 1, max_length = 300, extensions(("x-trim" = json!(true)), ("x-message" = json!(SKIP_REASON))))]
    reason: String,
}

/// Refuses an address no mail could go to.
fn check_recipient(recipient: Option<&str>) -> Result<(), Problem> {
    let is_wrong = recipient.is_some_and(|recipient| !is_email(recipient));
    if is_wrong {
        return Err(Problem::bad_request(RECIPIENT));
    }
    Ok(())
}

/// Refuses a page no browser opens.
fn check_target(target: Option<&str>) -> Result<(), Problem> {
    let is_wrong = target.is_some_and(|target| !is_web_address(target, &WEB));
    if is_wrong {
        return Err(Problem::bad_request(TARGET));
    }
    Ok(())
}

impl PrepareInput {
    /// What its description cannot say.
    pub(super) fn check(&self) -> Result<(), Problem> {
        check_recipient(self.recipient.as_deref())?;
        check_target(self.target_url.as_deref())
    }
}

impl UpdateInput {
    /// What its description cannot say.
    pub(super) fn check(&self) -> Result<(), Problem> {
        check_recipient(self.recipient.as_ref().and_then(Option::as_deref))?;
        check_target(self.target_url.as_deref())
    }
}

/// What the page of a prospect said when it was read for a pitch.
struct PageRead {
    text: Option<String>,
    consent_region: Option<ConsentRegion>,
}

async fn read_page(outbound: &dyn Outbound, row: &prospect::Model) -> PageRead {
    let page = page_reader::read(outbound, &row.address).await;
    if page.state != PageState::Found {
        return PageRead {
            text: None,
            consent_region: consent_region(&row.host, None),
        };
    }
    let language = page_language_tag(&page.source);
    PageRead {
        text: Some(cut(&visible_text(&page.source), PAGE_TEXT).to_owned()),
        consent_region: consent_region(&row.host, language.as_deref()),
    }
}

/// The open pitch of a prospect that may have one: it is shortlisted, and no thread holds what comes next.
async fn standing(txn: &TenantTxn, row: &prospect::Model) -> ApiResult<Option<pitch::Model>> {
    if row.state != ProspectState::Shortlisted {
        return Err(conflict(SHORTLIST_FIRST).into());
    }
    if let Some(thread) = threads::active_of(txn, row.id).await? {
        return Err(conflict(next_step(thread.state)).into());
    }
    Ok(store::open_of(txn, row.id).await?)
}

/// The request that fits why the page was found and what its last reading says.
fn fitting_kind(row: &prospect::Model) -> PitchKind {
    let found_as = |kind: ReasonKind| row.reasons.0.iter().any(|reason| reason.kind == kind);
    let reading = row.reading.as_ref().map(|reading| &reading.0);
    default_kind(Known {
        is_ranking_list: found_as(ReasonKind::RankingList),
        is_cited: found_as(ReasonKind::Cited),
        names_product: reading.map(|reading| reading.mentions_product),
        links_product: reading.map(|reading| reading.links_product),
    })
}

/// Whom a pitch goes to and how it greets them: as the person says, else as the page shows it.
fn addressed(input: &PrepareInput, row: &prospect::Model) -> (Option<String>, Option<String>) {
    let name = input.recipient_name.clone();
    if let Some(recipient) = &input.recipient {
        return (Some(recipient.to_lowercase()), name);
    }
    let contacts = row.contacts.as_ref();
    let contacts = contacts.map_or(&[][..], |contacts| &contacts.0);
    let Some(contact) = default_recipient(contacts, &row.address) else {
        return (None, name);
    };
    (
        Some(contact.value.clone()),
        name.or_else(|| contact.label.clone()),
    )
}

/// An open pitch whose page could not be read reads it again, so its quotes can be checked from then on. Its text and
/// its approval stay as they are.
async fn read_again(
    cx: &ModuleContext,
    opened: &Opened,
    row: &prospect::Model,
    open: pitch::Model,
) -> ApiResult<PitchView> {
    let page = label_of(row);
    let read = read_page(&cx.outbound_for(&opened.scope), row).await;
    if read.text.is_none() {
        return Ok(view(open, page));
    }
    let facts = Facts::read(cx, &opened.scope, &opened.call, &opened.project).await?;
    let txn = cx.txn(&opened.scope).await?;
    let held = store::hold(&txn, opened.id, open.id).await?;
    let held = held.ok_or_else(no_pitch)?;
    if !held.state.is_open() || held.page_text.is_some() {
        txn.rollback().await?;
        return Ok(view(held, page));
    }
    let settings = settings::find(&txn, opened.id).await?;
    let about = About {
        quotable: read.text.as_deref(),
        consent_region: read.consent_region,
        ..About::of(&held, &page.host, None)
    };
    let draft = fields_of(&held).draft();
    let checks = facts.checks(&draft, about, settings::sender(settings.as_ref()));
    let change = pitch::ActiveModel {
        id: Set(held.id),
        page_text: Set(read.text),
        consent_region: Set(read.consent_region),
        checks: Set(checks),
        updated_at: Set(cx.now()),
        ..Default::default()
    };
    let saved = store::write(&txn, change).await?;
    txn.commit().await?;
    Ok(view(saved, page))
}

/// List pitches
///
/// Pitches, the latest changed first, without the page text. Counts give how many are in each state, whatever the state
/// filter.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/pitches",
    operation_id = "listPitches",
    tag = "Mentions",
    params(("id" = Uuid, Path, description = "The project."), Asked, Paging),
    responses((status = 200, description = "Successful response.", body = PitchesView))
)]
pub(crate) async fn list_pitches(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(asked): Query<Asked>,
    Query(paging): Query<Paging>,
) -> ApiResult<Json<PitchesView>> {
    let which = Which {
        state: asked.state,
        prospect: asked.prospect_id,
    };
    let opened = open(&cx, &caller, id).await?;
    let (limit, offset) = (paging.limit(), paging.offset());
    let txn = cx.txn(&opened.scope).await?;
    let pitches = store::list(&txn, opened.id, which, limit, offset).await?;
    let counts = store::counts(&txn, opened.id, which.prospect).await?;
    txn.rollback().await?;
    Ok(Json(PitchesView {
        pitches,
        total: counts.shown(which.state),
        counts: counts.into(),
        limit,
        offset,
    }))
}

/// Prepare a pitch
///
/// Starts an empty pitch for a shortlisted prospect, reading the page once so quotes can be checked against it. The
/// recipient defaults to an address the page shows, the proposed page to the product website. Asking again returns the
/// open pitch, and reads the page again when it could not be read before. Nothing is sent. Once a pitch to the prospect
/// was sent, preparing another is refused with the next step to take in its thread.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/pitches",
    operation_id = "preparePitch",
    tag = "Mentions",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = PrepareInput,
    responses((status = 200, description = "Successful response.", body = PitchView))
)]
pub(crate) async fn prepare_pitch(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<PrepareInput>,
) -> ApiResult<Json<PitchView>> {
    input.check()?;
    let opened = open(&cx, &caller, id).await?;
    let row = found(&cx, &opened, input.prospect_id).await?;
    let txn = cx.txn(&opened.scope).await?;
    let open = standing(&txn, &row).await?;
    txn.rollback().await?;
    match open {
        Some(open) if open.page_text.is_none() => {
            return Ok(Json(read_again(&cx, &opened, &row, open).await?));
        }
        Some(open) => return Ok(Json(view(open, label_of(&row)))),
        None => {}
    }
    let facts = Facts::read(&cx, &opened.scope, &opened.call, &opened.project).await?;
    let target_url = facts.target(input.target_url.clone())?;
    let read = read_page(&cx.outbound_for(&opened.scope), &row).await;
    let txn = cx.txn(&opened.scope).await?;
    let held = settings::hold(&txn, opened.id, cx.now()).await?;
    let row = prospects::hold(&txn, opened.id, row.id).await?;
    let row = row.ok_or_else(no_prospect)?;
    // Somebody may have prepared, sent or skipped it while the page was read.
    if let Some(open) = standing(&txn, &row).await? {
        return Ok(Json(view(open, label_of(&row))));
    }
    refuse_second_of_site(&txn, &row).await?;
    let sender = settings::sender(Some(&held));
    let (recipient, recipient_name) = addressed(&input, &row);
    let fields = Fields {
        kind: input.kind.unwrap_or_else(|| fitting_kind(&row)),
        recipient,
        recipient_name,
        target_url,
        subject: String::new(),
        body: String::new(),
        footer: footer_text(sender),
    };
    let about = About {
        purpose: PitchPurpose::Pitch,
        host: &row.host,
        quotable: read.text.as_deref(),
        consent_region: read.consent_region,
    };
    let new = NewPitch {
        prospect: row.id,
        thread: None,
        purpose: PitchPurpose::Pitch,
        checks: facts.checks(&fields.draft(), about, sender),
        fields,
        page_text: read.text,
        consent_region: read.consent_region,
    };
    let added = store::add(&cx, &txn, opened.id, new).await?;
    let added = added.ok_or_else(|| conflict(NOT_PREPARED))?;
    txn.commit().await?;
    Ok(Json(view(added, label_of(&row))))
}

/// A site gets one pitch at a time, whatever page of it the pitch is about.
async fn refuse_second_of_site(txn: &TenantTxn, row: &prospect::Model) -> ApiResult<()> {
    let Some(other) = store::open_beside(txn, row).await? else {
        return Ok(());
    };
    let pages = store::labels(txn, [other.prospect_id]).await?;
    let address = pages.get(&other.prospect_id).map(|page| &page.address);
    let address = address.map_or(row.host.as_str(), String::as_str);
    let (host, id) = (&row.host, other.id);
    let sentence = format!(
        "{host} already has an open pitch, for {address} (pitch {id}). Send or skip that one first, so the site gets one pitch at a time."
    );
    Err(conflict(sentence).into())
}

/// Read a pitch
///
/// One pitch with its checks and the page text it was prepared from, to quote word for word.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/pitches/{pitchId}",
    operation_id = "getPitch",
    tag = "Mentions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("pitchId" = Uuid, Path, description = "The pitch.")
    ),
    responses((status = 200, description = "Successful response.", body = PitchDetailView))
)]
pub(crate) async fn get_pitch(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, pitch_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<PitchDetailView>> {
    let opened = open(&cx, &caller, id).await?;
    let txn = cx.txn(&opened.scope).await?;
    let row = store::find(&txn, opened.id, pitch_id).await?;
    let row = row.ok_or_else(no_pitch)?;
    let page = page_of(&txn, &row).await?;
    let page_text = row.page_text.clone();
    let mut pitch = view(row, page);
    store::tell_when_written(&txn, opened.id, std::slice::from_mut(&mut pitch)).await?;
    txn.rollback().await?;
    Ok(Json(PitchDetailView { pitch, page_text }))
}

pub(super) async fn page_of(txn: &TenantTxn, row: &pitch::Model) -> ApiResult<ProspectLabel> {
    let mut pages = store::labels(txn, [row.prospect_id]).await?;
    Ok(pages.remove(&row.prospect_id).ok_or_else(no_prospect)?)
}

/// An open pitch at the revision the caller read, held for a new version.
struct Editable {
    row: pitch::Model,
    page: ProspectLabel,
    sender: Option<Sender>,
    quotable: Option<String>,
}

impl Editable {
    async fn take(txn: &TenantTxn, opened: &Opened, id: Uuid, revision: i32) -> ApiResult<Self> {
        let row = store::hold(txn, opened.id, id).await?;
        let row = row.ok_or_else(no_pitch)?;
        if !row.state.is_open() {
            return Err(conflict(closed_message(row.state)).into());
        }
        if row.revision != revision {
            let sentence = format!("The pitch changed since revision {revision}. Read it again.");
            return Err(conflict(sentence).into());
        }
        let page = page_of(txn, &row).await?;
        let settings = settings::find(txn, opened.id).await?;
        let sender = settings::sender(settings.as_ref()).cloned();
        let quotable = quotable(txn, &row).await?;
        Ok(Self {
            row,
            page,
            sender,
            quotable,
        })
    }

    fn held<'a>(&'a self, facts: &'a Facts) -> Held<'a> {
        Held {
            row: &self.row,
            page: &self.page,
            facts,
            sender: self.sender.as_ref(),
            quotable: self.quotable.as_deref(),
        }
    }
}

/// Change a pitch
///
/// Changes the kind, recipient, greeting name, proposed page, subject or text. The revision sent must be the current one.
/// A change to what is sent drops the approval.
#[utoipa::path(
    patch,
    path = "/v1/projects/{id}/pitches/{pitchId}",
    operation_id = "updatePitch",
    tag = "Mentions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("pitchId" = Uuid, Path, description = "The pitch.")
    ),
    request_body = UpdateInput,
    responses((status = 200, description = "Successful response.", body = PitchView))
)]
pub(crate) async fn update_pitch(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, pitch_id)): Path<(Uuid, Uuid)>,
    Body(input): Body<UpdateInput>,
) -> ApiResult<Json<PitchView>> {
    input.check()?;
    let opened = open(&cx, &caller, id).await?;
    let facts = Facts::read(&cx, &opened.scope, &opened.call, &opened.project).await?;
    let txn = cx.txn(&opened.scope).await?;
    let pitch = Editable::take(&txn, &opened, pitch_id, input.revision).await?;
    let target_url = input.target_url.map(|target| facts.target(Some(target)));
    let change = Change {
        kind: input.kind,
        recipient: input.recipient,
        recipient_name: input.recipient_name,
        target_url: target_url.transpose()?,
        subject: input.subject,
        body: input.body,
    };
    let next = fields_of(&pitch.row).changed(change);
    let held = pitch.held(&facts);
    let saved = save(&cx, &opened.call, &txn, held, next, PitchOrigin::Person).await?;
    txn.commit().await?;
    Ok(Json(view(saved, pitch.page)))
}

/// Hand over a pitch an agent wrote
///
/// Saves the subject and text an agent wrote, as a new draft to check and approve. The revision sent must be the current
/// one.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/pitches/{pitchId}/draft",
    operation_id = "submitPitchDraft",
    tag = "Mentions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("pitchId" = Uuid, Path, description = "The pitch.")
    ),
    request_body = DraftInput,
    responses((status = 200, description = "Successful response.", body = PitchView))
)]
pub(crate) async fn submit_pitch_draft(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, pitch_id)): Path<(Uuid, Uuid)>,
    Body(input): Body<DraftInput>,
) -> ApiResult<Json<PitchView>> {
    let opened = open(&cx, &caller, id).await?;
    let facts = Facts::read(&cx, &opened.scope, &opened.call, &opened.project).await?;
    let txn = cx.txn(&opened.scope).await?;
    let pitch = Editable::take(&txn, &opened, pitch_id, input.revision).await?;
    let next = Fields {
        subject: input.subject,
        body: input.body,
        ..fields_of(&pitch.row)
    };
    let held = pitch.held(&facts);
    let saved = save(&cx, &opened.call, &txn, held, next, PitchOrigin::Agent).await?;
    txn.commit().await?;
    Ok(Json(view(saved, pitch.page)))
}

/// Skip a pitch
///
/// Closes a draft or approved pitch with a reason. A new pitch can be prepared for the prospect afterwards.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/pitches/{pitchId}/skip",
    operation_id = "skipPitch",
    tag = "Mentions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("pitchId" = Uuid, Path, description = "The pitch.")
    ),
    request_body = SkipInput,
    responses((status = 200, description = "Successful response.", body = PitchView))
)]
pub(crate) async fn skip_pitch(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, pitch_id)): Path<(Uuid, Uuid)>,
    Body(input): Body<SkipInput>,
) -> ApiResult<Json<PitchView>> {
    let opened = open(&cx, &caller, id).await?;
    let txn = cx.txn(&opened.scope).await?;
    let row = store::hold(&txn, opened.id, pitch_id).await?;
    let row = row.ok_or_else(no_pitch)?;
    let page = page_of(&txn, &row).await?;
    if row.state == PitchState::Skipped {
        txn.rollback().await?;
        return Ok(Json(view(row, page)));
    }
    if !row.state.is_open() {
        return Err(conflict(closed_message(row.state)).into());
    }
    let skipped = store::skip(&cx, &txn, &row, &input.reason).await?;
    txn.commit().await?;
    Ok(Json(view(skipped, page)))
}
