// SPDX-License-Identifier: Apache-2.0
//! The room that the drafts and the saved versions of a workspace take: staying within it, reading it, and making some.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::principal::WorkspaceKind;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_http::{ApiResult, Body};
use ever_pinler_module_api::ModuleContext;
use sea_orm::SqlErr;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::refusals::{no_room, other_old_versions, too_many_versions};
use crate::items::Moment;
use crate::tables::version;
use crate::versions::room::{self, Old};
use crate::versions::{self, NotSaved, Save};

/// The saved versions that can go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = OldTemplateVersions)]
pub(super) struct OldView {
    versions: i64,
    /// What they take, in bytes.
    bytes: i64,
}

impl From<Old> for OldView {
    fn from(Old { versions, bytes }: Old) -> Self {
        Self { versions, bytes }
    }
}

/// The room for texts and their saved versions in a workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = TemplateRoom)]
pub(super) struct RoomView {
    /// How many bytes the workspace may keep.
    most: i64,
    /// How many bytes its texts and their versions take now, in all projects.
    taken: i64,
    /// The versions that can go: their text has a newer one, nobody ever approved them, and nobody is asked to.
    old: OldView,
}

/// How many old versions somebody read about before they said that these can go.
#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = RemoveOldTemplateVersionsInput)]
pub(super) struct Remove {
    /// The number of old versions, as the room shows it.
    #[schema(minimum = 1)]
    versions: i64,
}

/// Read how much room the texts and their saved versions take
///
/// It counts all templates in all projects of the workspace.
#[utoipa::path(
    get,
    path = "/v1/templates/room",
    operation_id = "readTemplateRoom",
    tag = "Templates",
    responses((status = 200, description = "Successful response.", body = RoomView))
)]
pub(super) async fn read_template_room(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
) -> ApiResult<Json<RoomView>> {
    let txn = cx.db().tenant_txn(&TenantScope::of(&caller)).await?;
    let room = view(&cx, &txn, caller.workspace.kind).await?;
    txn.rollback().await?;
    Ok(Json(room))
}

/// Remove the old versions that nobody approved
///
/// In all projects of the workspace, for good. The newest version of each text stays, and so does every version that was
/// ever approved or that waits for approval. When there are more or fewer old versions by now than somebody read about,
/// none is removed.
#[utoipa::path(
    post,
    path = "/v1/templates/remove-old-versions",
    operation_id = "removeOldTemplateVersions",
    tag = "Templates",
    request_body = Remove,
    responses((status = 200, description = "The room there is now.", body = RoomView))
)]
pub(super) async fn remove_old_template_versions(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Body(input): Body<Remove>,
) -> ApiResult<Json<RoomView>> {
    let scope = TenantScope::of(&caller);
    let txn = cx.db().tenant_txn(&scope).await?;
    let gone = match room::remove_old(&txn).await {
        Ok(gone) => gone,
        // Somebody approved one of them a moment ago, so by now there are fewer.
        Err(error) if is_held_by_a_yes(&error) => {
            txn.rollback().await?;
            let old = room::old(&cx.db().tenant_txn(&scope).await?).await?;
            return Err(other_old_versions(old.versions).into());
        }
        Err(error) => return Err(error.into()),
    };
    if gone != input.versions {
        txn.rollback().await?;
        return Err(other_old_versions(gone).into());
    }
    let room = view(&cx, &txn, caller.workspace.kind).await?;
    txn.commit().await?;
    Ok(Json(room))
}

/// Whether the database kept a version because an approval refers to it.
fn is_held_by_a_yes(error: &DbErr) -> bool {
    matches!(
        error.sql_err(),
        Some(SqlErr::ForeignKeyConstraintViolation(_))
    )
}

async fn view(cx: &ModuleContext, txn: &TenantTxn, kind: WorkspaceKind) -> ApiResult<RoomView> {
    Ok(RoomView {
        most: room::most(cx.env(), kind),
        taken: room::taken(txn).await?,
        old: room::old(txn).await?.into(),
    })
}

/// Refuses what was just written when the workspace has no room for it. The transaction has to be taken back then.
pub(super) async fn stay_within(
    cx: &ModuleContext,
    txn: &TenantTxn,
    kind: WorkspaceKind,
) -> ApiResult<()> {
    let most = room::most(cx.env(), kind);
    if room::taken(txn).await? > most {
        return Err(no_room(most, room::old(txn).await?).into());
    }
    Ok(())
}

/// Saves words as a version, or says why there is no room for it.
pub(super) async fn save_version(
    txn: &TenantTxn,
    save: Save<'_>,
    moment: &Moment,
) -> ApiResult<version::Model> {
    let (language, most) = (save.language, save.most);
    match versions::freeze(txn, save, moment).await? {
        Ok(version) => Ok(version),
        Err(NotSaved::TooMany) => Err(too_many_versions(language).into()),
        Err(NotSaved::NoRoom) => Err(no_room(most, room::old(txn).await?).into()),
    }
}
