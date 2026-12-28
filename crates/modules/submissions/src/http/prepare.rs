// SPDX-License-Identifier: Apache-2.0
//! Preparing an entry for a destination, changing its draft, and preparing it again against the destination as it is
//! now. Nothing is sent: a person reads the change, the problems and the checklist, and approves the exact version.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_destination_api::Playbook;
use ever_pinler_http::{ApiResult, Body, Path, SentKey};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolBody, ToolHints, ToolNote};
use ever_pinler_plugin_api::undo::Undo;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_submissions_api::no_profile;
use uuid::Uuid;

use super::entries::{Shown, conflict, not_found};
use super::{Opened, open};
use crate::build::{Draft, Readers};
use crate::catalogue::{destinations, playbook};
use crate::entries::{NewEntry, Rebuild, add, by_request_key, find, rebuilt};
use crate::entry_views::{DraftInput, PrepareInput, SubmissionView};
use crate::profiles;
use crate::tables::entry;
use crate::tables::kinds::State as EntryState;

/// What the demo says instead of reading GitHub.
pub(crate) const NOT_IN_DEMO: &str =
    "The demo does not use GitHub. Open your own workspace to prepare, send and check submissions.";

/// The states whose entry can still be prepared again.
const EDITABLE: [EntryState; 4] = [
    EntryState::Draft,
    EntryState::Approved,
    EntryState::NeedsYou,
    EntryState::Uncertain,
];

pub(super) fn reads_the_destination() -> ToolHints {
    ToolHints::writes().destructive(false).open_world(true)
}

pub(crate) fn prepare_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("prepare_submission"))
        .undone_by(
            Undo::by(ToolName::from_static("withdraw_submission"))
                .answer("submissionId", "id"),
        )
        .description("Prepare the exact entry for one destination from the product profile. Nothing is sent. Show the person the change, the problems and the checklist. A duplicate problem means the destination already shows the product, in its list or in its own search: tell the person instead of sending it again.")
        .hints(reads_the_destination().idempotent(false))
        .rename(Member::path("id"), "projectId")
        .rename(Member::header("Idempotency-Key"), "requestKey")
        .differs(
            "requestKey",
            "The tool takes the key with the length and characters of the operation's header, written as the operation writes them.",
        )
}

pub(crate) fn update_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("update_submission_draft"))
        .changes(super::shown::entry("Changes the text of this entry."))
        .description("Choose the list section or rewrite the entry of a draft. For a Markdown list the entry is the line itself, without the bullet. For the MCP registry it is the description in server.json. For any other destination it is the summary that destination shows, so it can follow the checklist of that destination. Where the checklist says the destination refuses generated text, use only words the person wrote. The change is prepared again and a different result clears an earlier approval. A null entry returns to the generated one.")
        .hints(reads_the_destination().idempotent(true))
        .rename(Member::path("id"), "projectId")
        .differs("description", "Added: the description a web form uses for this destination alone. Left out, the draft keeps the one it has.")
}

pub(crate) fn refresh_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("refresh_submission"))
        .changes(super::shown::entry("Reads again where this entry stands."))
        .description("Prepare a draft again against the destination as it is now, for example after the list changed. Where the destination has a public search, it is searched again for the product.")
        .hints(reads_the_destination().idempotent(true))
        .rename(Member::path("id"), "projectId")
        .body(ToolBody::EmptyObject)
}

/// The entry an earlier request with the same key made. The same key for another destination is refused.
async fn replayed(
    txn: &ever_pinler_db::TenantTxn,
    project: ProjectId,
    key: Option<&str>,
    playbook: &Playbook,
) -> ApiResult<Option<entry::Model>> {
    let Some(key) = key else {
        return Ok(None);
    };
    let Some(found) = by_request_key(txn, project, key).await? else {
        return Ok(None);
    };
    if found.destination_id != playbook.id {
        let sentence = "This idempotency key belongs to another request.";
        return Err(Problem::conflict("request_key_taken", sentence).into());
    }
    Ok(Some(found))
}

/// Prepare an entry for one destination
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/submissions",
    operation_id = "prepareSubmission",
    tag = "Submissions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        (
            "Idempotency-Key" = Option<String>,
            Header,
            description = "Reuse to retrieve an already submitted run with identical inputs.",
            min_length = 1,
            max_length = 160,
            pattern = "^[A-Za-z0-9_:.\\-]+$",
            nullable = false,
        ),
    ),
    request_body = PrepareInput,
    responses((status = 201, description = "Prepared draft.", body = SubmissionView))
)]
pub(crate) async fn prepare_submission(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    SentKey(key): SentKey,
    Path(id): Path<Uuid>,
    Body(input): Body<PrepareInput>,
) -> ApiResult<(StatusCode, Json<SubmissionView>)> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let profile = profiles::find(&txn, project)
        .await?
        .ok_or_else(no_profile)?;
    let catalogue = destinations(&cx)?;
    let playbook = playbook(&catalogue, &input.destination_id)?;
    let shown = Shown::new(&cx);
    if let Some(earlier) = replayed(&txn, project, key.as_deref(), &playbook).await? {
        txn.rollback().await?;
        return Ok((StatusCode::CREATED, Json(shown.view(earlier))));
    }
    txn.rollback().await?;
    let draft = Draft {
        section: input.section,
        entry: None,
        description: None,
    };
    let readers = Readers::new(&cx, TenantScope::of(&caller), cx.call(&caller.workspace));
    let built = readers.build(&playbook, &profile, &draft, false).await?;
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let new = NewEntry {
        id: cx.ids().next(),
        project,
        destination: &playbook.id,
        destination_revision: playbook.revision,
        profile_revision: profile.revision,
        draft: &draft,
        built: &built,
        request_key: key.clone(),
    };
    let added = add(&txn, new, cx.ids().next(), cx.now()).await?;
    if let Some(row) = added {
        txn.commit().await?;
        return Ok((StatusCode::CREATED, Json(shown.view(row))));
    }
    if let Some(earlier) = replayed(&txn, project, key.as_deref(), &playbook).await? {
        txn.rollback().await?;
        return Ok((StatusCode::CREATED, Json(shown.view(earlier))));
    }
    let sentence = format!(
        "{} already has an open submission for this product. Open it instead of preparing a new one.",
        playbook.name
    );
    Err(conflict(sentence).into())
}

/// An entry written on one line.
fn one_line(entry: Option<&str>) -> Result<(), Problem> {
    let breaks = entry.is_some_and(|entry| entry.contains(['\r', '\n']));
    if !breaks {
        return Ok(());
    }
    let sentence = "Keep the entry on one line.";
    let field = FieldProblem {
        path: "entry".to_owned(),
        message: sentence.to_owned(),
    };
    Err(Problem::invalid(sentence, vec![field]))
}

/// Prepares an entry again with this draft. Only an entry that was not sent can be prepared again.
async fn prepare_again(
    cx: &ModuleContext,
    caller: &ever_pinler_core::principal::Principal,
    (id, submission): (Uuid, Uuid),
    draft_of: impl FnOnce(&entry::Model) -> Draft,
    kind: &'static str,
) -> ApiResult<Json<SubmissionView>> {
    let Opened { txn, project } = open(cx, caller, id).await?;
    let row = find(&txn, project, submission)
        .await?
        .ok_or_else(not_found)?;
    let draft = draft_of(&row);
    if !EDITABLE.contains(&row.state) {
        return Err(
            conflict("Only a submission that has not been sent can be prepared again.").into(),
        );
    }
    let profile = profiles::find(&txn, project)
        .await?
        .ok_or_else(no_profile)?;
    let catalogue = destinations(cx)?;
    let playbook = playbook(&catalogue, &row.destination_id)?;
    txn.rollback().await?;
    let approved = row.state == EntryState::Approved;
    let readers = Readers::new(cx, TenantScope::of(caller), cx.call(&caller.workspace));
    let built = readers.build(&playbook, &profile, &draft, approved).await?;
    let Opened { txn, .. } = open(cx, caller, id).await?;
    let rebuild = Rebuild {
        kind,
        draft: &draft,
        built: &built,
        destination_revision: playbook.revision,
        profile_revision: profile.revision,
        error: None,
    };
    let saved = rebuilt(&txn, &row, rebuild, cx.ids().next(), cx.now()).await?;
    let saved = saved.ok_or_else(|| {
        conflict("The submission changed while it was being prepared. Read it again.")
    })?;
    txn.commit().await?;
    Ok(Json(Shown::new(cx).view(saved)))
}

/// Choose the section or rewrite the entry of a draft
#[utoipa::path(
    patch,
    path = "/v1/projects/{id}/submissions/{submissionId}",
    operation_id = "updateSubmissionDraft",
    tag = "Submissions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("submissionId" = Uuid, Path, description = "The submission."),
    ),
    request_body = DraftInput,
    responses((status = 200, description = "Successful response.", body = SubmissionView))
)]
pub(crate) async fn update_submission_draft(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(ids): Path<(Uuid, Uuid)>,
    Body(input): Body<DraftInput>,
) -> ApiResult<Json<SubmissionView>> {
    let written = input.entry.clone().flatten();
    one_line(written.as_deref())?;
    let draft_of = |row: &entry::Model| Draft {
        section: input.section.unwrap_or_else(|| row.section.clone()),
        entry: input.entry.unwrap_or_else(|| row.entry_override.clone()),
        description: input
            .description
            .unwrap_or_else(|| row.description_override.clone()),
    };
    prepare_again(&cx, &caller, ids, draft_of, "edited").await
}

/// Prepare a draft again against the destination as it is now
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/submissions/{submissionId}/refresh",
    operation_id = "refreshSubmission",
    tag = "Submissions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("submissionId" = Uuid, Path, description = "The submission."),
    ),
    responses((status = 200, description = "Successful response.", body = SubmissionView))
)]
pub(crate) async fn refresh_submission(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(ids): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<SubmissionView>> {
    let draft_of = |row: &entry::Model| Draft {
        section: row.section.clone(),
        entry: row.entry_override.clone(),
        description: row.description_override.clone(),
    };
    prepare_again(&cx, &caller, ids, draft_of, "refreshed").await
}
