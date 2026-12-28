// SPDX-License-Identifier: Apache-2.0
//! A person asks Pinler to send an approved entry with the workspace's GitHub account. The send runs in the
//! background: Pinler forks the list, writes the entry on a branch of its own and opens the pull request.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::{ApiResult, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::ToolPolicy;
use sea_orm::ActiveValue::Set;
use serde_json::json;
use uuid::Uuid;

use super::entries::{Shown, changed_meanwhile, conflict, not_found};
use super::{Opened, open};
use crate::entries::{Happened, change_of, find, moved};
use crate::entry_views::SubmissionView;
use crate::send_job;
use crate::sending::{self, REQUESTED};
use crate::tables::entry;
use crate::tables::kinds::State as EntryState;
use crate::ways::sender;

pub(crate) fn send_tool() -> ToolPolicy {
    ToolPolicy::exempt(
        "Pinler sends with the workspace GitHub account only from the workspace. An agent sends with its own login through get_submission_handoff.",
    )
}

/// Send an approved entry with the workspace's GitHub account
///
/// Only for a list Pinler may send to. Pinler forks the list, writes the approved entry on its own branch of the fork
/// and opens the pull request, or opens the issue, in the background. One new entry per GitHub account in 24 hours by
/// default (PINLER_SUBMISSION_SENDS_PER_DAY). If the list changed since the approval, the entry returns to draft for a
/// new look. An uncertain entry can be sent again; Pinler looks for what it already opened first.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/submissions/{submissionId}/send",
    operation_id = "sendSubmission",
    tag = "Submissions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("submissionId" = Uuid, Path, description = "The submission."),
    ),
    responses((status = 200, description = "The entry, sending.", body = SubmissionView))
)]
pub(crate) async fn send_submission(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, submission)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<SubmissionView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let row = find(&txn, project, submission).await?;
    let row = row.ok_or_else(not_found)?;
    let shown = Shown::new(&cx);
    if row.state == EntryState::Sending {
        txn.rollback().await?;
        return Ok(Json(shown.view(row)));
    }
    let change = change_of(&row);
    let retrying = sending::may_send(row.state, change.as_ref())?;
    let scope = TenantScope::of(&caller);
    if let Some(change) = &change {
        let call = cx.call(&caller.workspace);
        let way = sender(&cx, &scope, &call, change.method).await;
        way.map_err(conflict)?;
    }
    let account = sending::connected(&cx, &scope).await?;
    let now = cx.now();
    if !retrying {
        let limit = sending::sends_per_day(cx.env().get(sending::SENDS_PER_DAY));
        sending::check_pace(&txn, &account.login, limit, now).await?;
    }
    let change = entry::ActiveModel {
        state: Set(EntryState::Sending),
        error: Set(None),
        last_checked_at: Set(None),
        ..Default::default()
    };
    let happened = Happened::new(REQUESTED).with("login", json!(account.login));
    let event = cx.ids().next();
    let saved = moved(&txn, &row, change, happened, event, now).await?;
    let saved = saved.ok_or_else(changed_meanwhile)?;
    cx.jobs().add(&txn, send_job::job(saved.id, event)).await?;
    txn.commit().await?;
    Ok(Json(shown.view(saved)))
}
