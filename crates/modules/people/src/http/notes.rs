// SPDX-License-Identifier: Apache-2.0
//! What people of the project write down about somebody or a company.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use ever_pinler_auth::{Permits, SignedIn};
use ever_pinler_core::name::ToolName;
use ever_pinler_core::principal::Principal;
use ever_pinler_http::{ApiResult, Body, Paging, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_people_api::{CompanyId, ContactId};
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use ever_pinler_plugin_api::undo::Undo;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use super::writers::{WriterView, Writers};
use super::{changing, named, open, who};
use crate::people::notes::may_change;
use crate::tables::note;

pub(crate) fn list_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_person_notes"))
        .description(
            "List the notes about a person, the newest first, with who wrote each and when.",
        )
        .hints(ToolHints::reads().open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn add_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("add_person_note"))
        .changes(named::person("Writes a note about this person. Everybody who sees them reads it."))
        .undone_by(Undo::by(ToolName::from_static("remove_note")).answer("noteId", "id"))
        .description("Write a note about a person. Everybody who sees the person reads it, and the person gets it when they ask what is known about them.")
        .hints(ToolHints::writes().destructive(false).open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn list_of_company_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_company_notes"))
        .description(
            "List the notes about a company, the newest first, with who wrote each and when.",
        )
        .hints(ToolHints::reads().open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn add_to_company_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("add_company_note"))
        .changes(named::company("Writes a note about this company. Everybody who sees it reads it."))
        .undone_by(Undo::by(ToolName::from_static("remove_note")).answer("noteId", "id"))
        .description("Write a note about a company. Everybody who sees the company reads it. What is about one person goes into a note about that person.")
        .hints(ToolHints::writes().destructive(false).open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn update_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("update_note"))
        .description("Change the text of a note. Only whoever wrote it may, or an owner.")
        .hints(
            ToolHints::writes()
                .destructive(true)
                .idempotent(true)
                .open_world(false),
        )
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn remove_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("remove_note"))
        .description("Remove a note for good. Only whoever wrote it may, or an owner.")
        .hints(
            ToolHints::writes()
                .destructive(true)
                .idempotent(true)
                .open_world(false),
        )
        .rename(Member::path("id"), "projectId")
}

/// The words of a note.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = PeopleNoteInput)]
pub(crate) struct NoteInput {
    /// Up to 5,000 characters.
    text: String,
}

/// A note about a person or a company.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = PeopleNote)]
pub(crate) struct NoteView {
    id: Uuid,
    text: String,
    written_by: WriterView,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    written_at: OffsetDateTime,
    /// When its text was changed.
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime, required = true)]
    changed_at: Option<OffsetDateTime>,
    /// Whether whoever asks may change and remove it.
    may_change: bool,
}

/// The notes with the names of whoever wrote them.
async fn shown(
    cx: &ModuleContext,
    permits: &Permits,
    caller: &Principal,
    notes: Vec<note::Model>,
) -> ApiResult<Vec<NoteView>> {
    // Whoever wrote one may only read by now.
    let changes = permits.may_call(&changing(), true, Some(caller)).is_ok();
    let writers = notes.iter().map(|note| &note.written_by.0);
    let writers = Writers::of(cx, caller, writers).await?;
    let views = notes.into_iter().map(|note| NoteView {
        id: note.id,
        written_by: writers.view(&note.written_by.0),
        written_at: note.written_at,
        changed_at: note.changed_at,
        may_change: changes && may_change(caller, &note),
        text: note.text,
    });
    Ok(views.collect())
}

async fn one(
    cx: &ModuleContext,
    permits: &Permits,
    caller: &Principal,
    note: note::Model,
) -> ApiResult<NoteView> {
    let mut views = shown(cx, permits, caller, vec![note]).await?;
    let gone = || ever_pinler_core::problem::Problem::internal();
    Ok(views.pop().ok_or_else(gone)?)
}

/// List the notes about a person
///
/// The newest first, with who wrote each.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/people/{personId}/notes",
    operation_id = "listPersonNotes",
    tag = "People",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("personId" = Uuid, Path, description = "The person."),
        Paging
    ),
    responses((status = 200, description = "Successful response.", body = Vec<NoteView>))
)]
pub(crate) async fn list_person_notes(
    State(cx): State<ModuleContext>,
    permits: Permits,
    SignedIn(caller): SignedIn,
    Path((id, person)): Path<(Uuid, Uuid)>,
    Query(paging): Query<Paging>,
) -> ApiResult<Json<Vec<NoteView>>> {
    let opened = open(&cx, &caller, id).await?;
    let people = opened.people(&cx);
    let person = ContactId(person);
    let notes = people.notes_of(person, paging.limit(), paging.offset());
    let notes = notes.await?;
    Ok(Json(shown(&cx, &permits, &caller, notes).await?))
}

/// Write a note about a person
///
/// A person has at most 500 notes of up to 5,000 characters.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/people/{personId}/notes",
    operation_id = "addPersonNote",
    tag = "People",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("personId" = Uuid, Path, description = "The person.")
    ),
    request_body = NoteInput,
    responses((status = 201, description = "The note.", body = NoteView))
)]
pub(crate) async fn add_person_note(
    State(cx): State<ModuleContext>,
    permits: Permits,
    SignedIn(caller): SignedIn,
    Path((id, person)): Path<(Uuid, Uuid)>,
    Body(input): Body<NoteInput>,
) -> ApiResult<(StatusCode, Json<NoteView>)> {
    let actor = who(&caller)?;
    let opened = open(&cx, &caller, id).await?;
    let people = opened.people(&cx);
    let note = people.add_note(ContactId(person), &input.text, actor);
    let note = note.await?;
    opened.txn.commit().await?;
    let view = one(&cx, &permits, &caller, note).await?;
    Ok((StatusCode::CREATED, Json(view)))
}

/// List the notes about a company
///
/// The newest first, with who wrote each.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/companies/{companyId}/notes",
    operation_id = "listCompanyNotes",
    tag = "People",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("companyId" = Uuid, Path, description = "The company."),
        Paging
    ),
    responses((status = 200, description = "Successful response.", body = Vec<NoteView>))
)]
pub(crate) async fn list_company_notes(
    State(cx): State<ModuleContext>,
    permits: Permits,
    SignedIn(caller): SignedIn,
    Path((id, company)): Path<(Uuid, Uuid)>,
    Query(paging): Query<Paging>,
) -> ApiResult<Json<Vec<NoteView>>> {
    let opened = open(&cx, &caller, id).await?;
    let people = opened.people(&cx);
    let company = CompanyId(company);
    let notes = people.notes_of_company(company, paging.limit(), paging.offset());
    let notes = notes.await?;
    Ok(Json(shown(&cx, &permits, &caller, notes).await?))
}

/// Write a note about a company
///
/// A company has at most 500 notes of up to 5,000 characters.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/companies/{companyId}/notes",
    operation_id = "addCompanyNote",
    tag = "People",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("companyId" = Uuid, Path, description = "The company.")
    ),
    request_body = NoteInput,
    responses((status = 201, description = "The note.", body = NoteView))
)]
pub(crate) async fn add_company_note(
    State(cx): State<ModuleContext>,
    permits: Permits,
    SignedIn(caller): SignedIn,
    Path((id, company)): Path<(Uuid, Uuid)>,
    Body(input): Body<NoteInput>,
) -> ApiResult<(StatusCode, Json<NoteView>)> {
    let actor = who(&caller)?;
    let opened = open(&cx, &caller, id).await?;
    let people = opened.people(&cx);
    let note = people.add_note_about_company(CompanyId(company), &input.text, actor);
    let note = note.await?;
    opened.txn.commit().await?;
    let view = one(&cx, &permits, &caller, note).await?;
    Ok((StatusCode::CREATED, Json(view)))
}

/// Change a note
///
/// Only whoever wrote it may, or an owner. It says when it was changed.
#[utoipa::path(
    patch,
    path = "/v1/projects/{id}/people/notes/{noteId}",
    operation_id = "updateNote",
    tag = "People",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("noteId" = Uuid, Path, description = "The note.")
    ),
    request_body = NoteInput,
    responses((status = 200, description = "Successful response.", body = NoteView))
)]
pub(crate) async fn update_note(
    State(cx): State<ModuleContext>,
    permits: Permits,
    SignedIn(caller): SignedIn,
    Path((id, note)): Path<(Uuid, Uuid)>,
    Body(input): Body<NoteInput>,
) -> ApiResult<Json<NoteView>> {
    let opened = open(&cx, &caller, id).await?;
    let people = opened.people(&cx);
    let note = people.change_note(&caller, note, &input.text).await?;
    opened.txn.commit().await?;
    Ok(Json(one(&cx, &permits, &caller, note).await?))
}

/// Remove a note
///
/// Only whoever wrote it may, or an owner. It is gone for good.
#[utoipa::path(
    delete,
    path = "/v1/projects/{id}/people/notes/{noteId}",
    operation_id = "removeNote",
    tag = "People",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("noteId" = Uuid, Path, description = "The note.")
    ),
    responses((status = 204, description = "The note is gone."))
)]
pub(crate) async fn remove_note(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, note)): Path<(Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    let opened = open(&cx, &caller, id).await?;
    opened.people(&cx).remove_note(&caller, note).await?;
    opened.txn.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
