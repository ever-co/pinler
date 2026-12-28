// SPDX-License-Identifier: Apache-2.0
//! The people of a workspace talk about a prompt or an answer here: comments, somebody to act on one, a day it is due.
//! Whoever is asked for gets an alert.

use std::collections::{BTreeMap, BTreeSet};

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::principal::{Caller, Principal, Role};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_http::{ApiResult, Body, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use ever_pinler_plugin_api::undo::Undo;
use ever_pinler_workspaces_api::Memberships;
use schemars::JsonSchema;
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};

use super::{Opened, open};
use crate::domain::comments::{asked, body, due};
use crate::events::CommentAsks;
use crate::store::comments::{ANSWER, PROMPT, Wanted, comment_of, comments, questions};
use crate::tables::work::comment;

const USUAL: u64 = 25;
const MOST: u64 = 100;
const BAD_LIMIT: &str = "Ask for 1 to 100 comments at once.";
const BAD_CURSOR: &str = "The cursor is not one of this list.";
const NO_SUBJECT: &str = "This project has no such prompt or answer.";
const NO_COMMENT: &str = "This project has no such comment.";
const NOT_YOURS: &str = "Only whoever wrote a comment changes its words.";
const STAYS: &str = "Only whoever wrote a comment, or an owner of the workspace, takes it away.";

/// What a comment is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum CommentSubject {
    Prompt,
    Answer,
}

impl CommentSubject {
    const fn key(self) -> &'static str {
        match self {
            Self::Prompt => PROMPT,
            Self::Answer => ANSWER,
        }
    }
}

/// Somebody who works in the workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CommentPersonView {
    pub(crate) id: Uuid,
    /// Empty once the person no longer works here.
    pub(crate) name: Option<String>,
}

/// A comment on a prompt or an answer.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CommentView {
    pub(crate) id: Uuid,
    pub(crate) subject_kind: CommentSubject,
    pub(crate) subject_id: Uuid,
    /// The question it is about; empty once the prompt or the answer is gone.
    pub(crate) question: Option<String>,
    /// Empty when no person wrote it, but an installation without accounts or a key.
    pub(crate) author: Option<CommentPersonView>,
    /// Another program wrote it with a key.
    pub(crate) by_key: bool,
    /// The caller wrote it, and may change its words.
    pub(crate) yours: bool,
    /// The caller may take it away: the comment is theirs, or the workspace is.
    pub(crate) removable: bool,
    pub(crate) body: String,
    /// Who acts on it.
    pub(crate) assignee: Option<CommentPersonView>,
    /// `YYYY-MM-DD`.
    pub(crate) due_on: Option<String>,
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub(crate) done_at: Option<OffsetDateTime>,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    pub(crate) created_at: OffsetDateTime,
}

/// A page of comments.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CommentsView {
    /// The newest first.
    pub(crate) comments: Vec<CommentView>,
    /// Everybody who works in the workspace, and so can be asked; nobody where there are no accounts.
    pub(crate) members: Vec<CommentPersonView>,
    /// Where the next page starts; empty after the last one.
    pub(crate) next: Option<String>,
}

/// Which comments.
#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CommentsQuery {
    /// Only those on prompts, or on answers.
    #[serde(default)]
    #[param(inline)]
    pub(crate) subject_kind: Option<CommentSubject>,
    /// Only those on this prompt or answer.
    #[serde(default)]
    pub(crate) subject_id: Option<Uuid>,
    /// Only those somebody was asked to act on and did not yet.
    #[serde(default)]
    pub(crate) open: Option<bool>,
    /// `next` of the page before.
    #[serde(default)]
    pub(crate) cursor: Option<String>,
    /// 1 to 100; 25 without it.
    #[serde(default)]
    pub(crate) limit: Option<u64>,
}

/// A new comment.
#[derive(Debug, Clone, Deserialize, ToSchema, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct CommentInput {
    pub(crate) subject_kind: CommentSubject,
    pub(crate) subject_id: Uuid,
    /// 1 to 10,000 characters.
    pub(crate) body: String,
    /// The people it asks for: each gets an alert. At most 20, all of them members of the workspace.
    #[serde(default)]
    pub(crate) mentions: Vec<Uuid>,
    /// Who acts on it; gets an alert too.
    #[serde(default)]
    pub(crate) assignee_id: Option<Uuid>,
    /// The day it is due, `YYYY-MM-DD`.
    #[serde(default)]
    pub(crate) due_on: Option<String>,
}

/// A comment as it is from now on.
#[derive(Debug, Clone, Deserialize, ToSchema, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct CommentChange {
    /// Its words; only whoever wrote it changes them.
    pub(crate) body: String,
    /// Who acts on it; somebody new gets an alert.
    pub(crate) assignee_id: Option<Uuid>,
    /// The day it is due, `YYYY-MM-DD`.
    pub(crate) due_on: Option<String>,
    pub(crate) done: bool,
}

pub(crate) fn list_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_visibility_comments"))
        .description("List what the people of the workspace wrote about the prompts and answers of a project, the newest first, with who acts on it and until when. Ask for one prompt or answer, or for what is still open.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn add_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(false);
    ToolNote::new(ToolName::from_static("add_visibility_comment"))
        .undone_by(
            Undo::by(ToolName::from_static("remove_visibility_comment")).answer("commentId", "id"),
        )
        .changes(super::shown::asked_for("Writes this comment."))
        .description("Write a comment on a prompt or an answer of a project. Name members of the workspace with `mentions`, or one who acts on it with `assigneeId`; each of them gets an alert. list_visibility_comments gives the members.")
        .hints(hints.open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn change_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("change_visibility_comment"))
        .changes(super::shown::comment_changed("Changes this comment."))
        .description("Say who acts on a comment and until when, or that it is done. Only whoever wrote it changes its words.")
        .hints(hints.open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn remove_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(true).idempotent(true);
    ToolNote::new(ToolName::from_static("remove_visibility_comment"))
        .changes(super::shown::comment("Takes this comment away for good."))
        .description("Take a comment away for good. Only whoever wrote it, or an owner of the workspace, can.")
        .hints(hints.open_world(false))
        .rename(Member::path("id"), "projectId")
}

/// Who writes: a person, or a key by the id of its own. Without accounts there is only one, the nil id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Writer {
    pub(super) id: Uuid,
    pub(super) is_key: bool,
}

impl Writer {
    pub(super) fn of(caller: &Principal) -> Self {
        let person = caller.person().map(|person| person.id.uuid());
        let key = match &caller.caller {
            Caller::IntegrationKey { id, .. } => Some(id.0),
            _ => None,
        };
        Self {
            id: person.or(key).unwrap_or_default(),
            is_key: key.is_some(),
        }
    }

    fn wrote(self, row: &comment::Model) -> bool {
        (self.id, self.is_key) == (row.author_id, row.author_is_key)
    }
}

/// Whether the caller may take a comment away: their own, or any as an owner of the workspace.
fn may_remove(caller: &Principal, row: &comment::Model) -> bool {
    Writer::of(caller).wrote(row) || caller.role() == Some(Role::Owner)
}

/// The names of the people who work in the workspace.
async fn people(cx: &ModuleContext, caller: &Principal) -> ApiResult<BTreeMap<Uuid, String>> {
    let scope = TenantScope::of(caller);
    let members = cx.service::<dyn Memberships>(&scope).await?;
    let call = cx.call(&caller.workspace);
    let members = members.people_of(&call, caller.workspace.id).await?;
    let named = members.into_iter().map(|one| (one.person.uuid(), one.name));
    Ok(named.collect())
}

/// A comment is about a prompt or an answer: the table takes other kinds, which no operation writes yet.
fn subject_of(row: &comment::Model) -> Option<(CommentSubject, Uuid)> {
    let id = row.subject_id.parse().ok()?;
    match row.subject_kind.as_str() {
        PROMPT => Some((CommentSubject::Prompt, id)),
        ANSWER => Some((CommentSubject::Answer, id)),
        _ => None,
    }
}

async fn views(
    txn: &TenantTxn,
    project: Uuid,
    rows: Vec<comment::Model>,
    people: &BTreeMap<Uuid, String>,
    caller: &Principal,
) -> Result<Vec<CommentView>, DbErr> {
    let rows: Vec<_> = rows
        .into_iter()
        .filter_map(|row| Some((subject_of(&row)?, row)))
        .collect();
    let subjects: Vec<(String, Uuid)> = rows
        .iter()
        .map(|((kind, id), _)| (kind.key().to_owned(), *id))
        .collect();
    let questions = questions(txn, project, &subjects).await?;
    let writer = Writer::of(caller);
    let person = |id: Uuid| CommentPersonView {
        id,
        name: people.get(&id).cloned(),
    };
    let views = rows
        .into_iter()
        .map(|((subject_kind, subject_id), row)| CommentView {
            id: row.id,
            subject_kind,
            subject_id,
            question: questions
                .get(&(subject_kind.key().to_owned(), subject_id))
                .cloned(),
            author: (!row.author_is_key && !row.author_id.is_nil()).then(|| person(row.author_id)),
            by_key: row.author_is_key,
            yours: writer.wrote(&row),
            removable: may_remove(caller, &row),
            body: row.body,
            assignee: row.assignee_id.map(person),
            due_on: row.due_on.map(|day| day.to_string()),
            done_at: row.done_at,
            created_at: row.created_at,
        });
    Ok(views.collect())
}

/// A place as a cursor: the microseconds of its time, and its id.
fn cursor_of(row: &comment::Model) -> String {
    let micros = row.created_at.unix_timestamp_nanos() / 1000;
    format!("{micros}.{}", row.id)
}

fn place_at(cursor: &str) -> Option<(OffsetDateTime, Uuid)> {
    let (micros, id) = cursor.split_once('.')?;
    let nanos = micros.parse::<i128>().ok()?.checked_mul(1000)?;
    let at = OffsetDateTime::from_unix_timestamp_nanos(nanos).ok()?;
    Some((at, id.parse().ok()?))
}

/// List the comments of a project
///
/// All of them, the newest first, are what the people of the workspace did lately.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/visibility/comments",
    operation_id = "listVisibilityComments",
    params(("id" = Uuid, Path, description = "The project."), CommentsQuery),
    responses(
        (status = 200, description = "A page of comments.", body = CommentsView),
        (status = 422, description = "The cursor or the limit does not read.")
    )
)]
pub(crate) async fn list_visibility_comments(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(query): Query<CommentsQuery>,
) -> ApiResult<Json<CommentsView>> {
    let most = query.limit.unwrap_or(USUAL);
    if !(1..=MOST).contains(&most) {
        return Err(Problem::new(422, "invalid_limit", BAD_LIMIT).into());
    }
    let cursor = query.cursor.as_deref().filter(|cursor| !cursor.is_empty());
    let after = cursor.map(|cursor| {
        place_at(cursor).ok_or_else(|| Problem::new(422, "invalid_cursor", BAD_CURSOR))
    });
    let after = after.transpose()?;
    let Opened { txn, project, .. } = open(&cx, &caller, id).await?;
    let wanted = Wanted {
        project,
        kind: query.subject_kind.map(CommentSubject::key),
        subject: query.subject_id,
        open: query.open.unwrap_or_default(),
        after,
        most: most + 1,
    };
    let mut rows = comments(&txn, &wanted).await?;
    let shown = usize::try_from(most).unwrap_or(usize::MAX);
    let more = rows.len() > shown;
    rows.truncate(shown);
    let next = rows.last().filter(|_| more).map(cursor_of);
    let people = people(&cx, &caller).await?;
    let comments = views(&txn, project, rows, &people, &caller).await?;
    let mut members: Vec<CommentPersonView> = people
        .into_iter()
        .map(|(id, name)| CommentPersonView {
            id,
            name: Some(name),
        })
        .collect();
    members.sort_by(|one, other| one.name.cmp(&other.name));
    Ok(Json(CommentsView {
        comments,
        members,
        next,
    }))
}

/// Tells each of these people that a comment asks for them.
async fn tell(
    cx: &ModuleContext,
    txn: &TenantTxn,
    row: &comment::Model,
    people: BTreeSet<Uuid>,
) -> ApiResult<()> {
    for person in people {
        let asks = CommentAsks {
            project: row.project_id,
            comment: row.id,
            person,
        };
        cx.events().emit(txn, &asks).await?;
    }
    Ok(())
}

/// Write a comment on a prompt or an answer
///
/// Everybody it names, and whoever is to act on it, gets an alert.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/visibility/comments",
    operation_id = "addVisibilityComment",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = CommentInput,
    responses(
        (status = 201, description = "The comment.", body = CommentView),
        (status = 404, description = "The project has no such prompt or answer."),
        (status = 422, description = "The words, the day or one of the people do not fit.")
    )
)]
pub(crate) async fn add_visibility_comment(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<CommentInput>,
) -> ApiResult<(StatusCode, Json<CommentView>)> {
    let body = body(&input.body)?;
    let due_on = due(input.due_on.as_deref())?;
    let people = people(&cx, &caller).await?;
    let author = Writer::of(&caller);
    let members = people.keys().copied().collect();
    let heard = asked(&input.mentions, input.assignee_id, author.id, &members)?;
    let Opened { txn, project, .. } = open(&cx, &caller, id).await?;
    let subject = (input.subject_kind.key().to_owned(), input.subject_id);
    if questions(&txn, project, &[subject]).await?.is_empty() {
        return Err(Problem::not_found(NO_SUBJECT).into());
    }
    let now = cx.now();
    let row = comment::ActiveModel {
        id: Set(cx.ids().next()),
        workspace_id: Set(txn.scope().workspace().uuid()),
        project_id: Set(project),
        subject_kind: Set(input.subject_kind.key().to_owned()),
        subject_id: Set(input.subject_id.to_string()),
        author_id: Set(author.id),
        author_is_key: Set(author.is_key),
        body: Set(body),
        assignee_id: Set(input.assignee_id),
        due_on: Set(due_on),
        done_at: Set(None),
        created_at: Set(now),
        updated_at: Set(now),
    };
    let row = row.insert(txn.conn()).await?;
    tell(&cx, &txn, &row, heard).await?;
    let view = views(&txn, project, vec![row], &people, &caller).await?;
    txn.commit().await?;
    let view = view.into_iter().next();
    let view = view.ok_or_else(|| Problem::not_found(NO_SUBJECT))?;
    Ok((StatusCode::CREATED, Json(view)))
}

/// Change a comment
///
/// Everybody who may write sets who acts on it, until when, and that it is done. Its words belong to whoever wrote it.
#[utoipa::path(
    put,
    path = "/v1/projects/{id}/visibility/comments/{commentId}",
    operation_id = "changeVisibilityComment",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("commentId" = Uuid, Path, description = "The comment.")
    ),
    request_body = CommentChange,
    responses(
        (status = 200, description = "The comment as it is now.", body = CommentView),
        (status = 403, description = "Somebody else wrote it."),
        (status = 404, description = "The project has no such comment."),
        (status = 422, description = "The words, the day or the person do not fit.")
    )
)]
pub(crate) async fn change_visibility_comment(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, comment)): Path<(Uuid, Uuid)>,
    Body(input): Body<CommentChange>,
) -> ApiResult<Json<CommentView>> {
    let body = body(&input.body)?;
    let due_on = due(input.due_on.as_deref())?;
    let people = people(&cx, &caller).await?;
    let Opened { txn, project, .. } = open(&cx, &caller, id).await?;
    let found = comment_of(&txn, project, comment).await?;
    let found = found.ok_or_else(|| Problem::not_found(NO_COMMENT))?;
    let writer = Writer::of(&caller);
    if found.body != body && !writer.wrote(&found) {
        return Err(Problem::forbidden("not_yours", NOT_YOURS).into());
    }
    // Whoever had it before may have left the workspace; only somebody new must work here and hears of it.
    let new = input
        .assignee_id
        .filter(|_| input.assignee_id != found.assignee_id);
    let members = people.keys().copied().collect();
    let heard = asked(&[], new, writer.id, &members)?;
    let now = cx.now();
    let done_at = input.done.then(|| found.done_at.unwrap_or(now));
    let mut row: comment::ActiveModel = found.into();
    row.body = Set(body);
    row.assignee_id = Set(input.assignee_id);
    row.due_on = Set(due_on);
    row.done_at = Set(done_at);
    row.updated_at = Set(now);
    let row = row.update(txn.conn()).await?;
    tell(&cx, &txn, &row, heard).await?;
    let view = views(&txn, project, vec![row], &people, &caller).await?;
    txn.commit().await?;
    let view = view.into_iter().next();
    Ok(Json(view.ok_or_else(|| Problem::not_found(NO_COMMENT))?))
}

/// Take a comment away
///
/// Whoever wrote it can, and an owner of the workspace: also one of somebody who left.
#[utoipa::path(
    delete,
    path = "/v1/projects/{id}/visibility/comments/{commentId}",
    operation_id = "removeVisibilityComment",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("commentId" = Uuid, Path, description = "The comment.")
    ),
    responses(
        (status = 204, description = "It is gone."),
        (status = 403, description = "Somebody else wrote it, and the caller is no owner.")
    )
)]
pub(crate) async fn remove_visibility_comment(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, comment)): Path<(Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    let Opened { txn, project, .. } = open(&cx, &caller, id).await?;
    if let Some(found) = comment_of(&txn, project, comment).await? {
        if !may_remove(&caller, &found) {
            return Err(Problem::forbidden("not_yours", STAYS).into());
        }
        found.delete(txn.conn()).await?;
        txn.commit().await?;
    }
    Ok(StatusCode::NO_CONTENT)
}
