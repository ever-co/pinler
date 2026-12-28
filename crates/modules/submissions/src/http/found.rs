// SPDX-License-Identifier: Apache-2.0
//! The destinations the weekly look found for a project, newest first, and when it looked.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_http::{ApiResult, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use sea_orm::{
    ColumnTrait as _, EntityTrait as _, QueryFilter as _, QueryOrder as _, QuerySelect as _,
};
use serde::Serialize;
use time::{Duration, OffsetDateTime};
use utoipa::ToSchema;
use uuid::Uuid;

use super::{Opened, open};
use crate::tables::kinds::FoundKind;
use crate::tables::{found, look};

/// The most destinations one answer lists.
const MOST: u64 = 200;

pub(crate) fn found_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_found_destinations"))
        .description("List the destinations Pinler found on its weekly look, newest first: sites the project's answers cite and GitHub lists that prepared lists link to, none of them in the catalog yet. Each says when it was first and last seen. Tell the person which are new; one becomes a destination once it is proposed for the catalog.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

/// What a destination found is.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = FoundDestinationKind)]
pub(crate) enum FoundKindView {
    /// A site the answers of the research cite.
    Site,
    /// A GitHub list that prepared lists link to.
    List,
}

impl FoundKindView {
    pub(crate) const fn of(kind: FoundKind) -> Self {
        match kind {
            FoundKind::Site => Self::Site,
            FoundKind::List => Self::List,
        }
    }
}

/// A destination the weekly look found.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = FoundDestination)]
pub(crate) struct FoundDestinationView {
    kind: FoundKindView,
    /// The host of a site, or `owner/name` of a list.
    key: String,
    url: String,
    /// How often the answers cite the site, or how many catalog lists link to the list.
    mentions: i64,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    first_seen_at: OffsetDateTime,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    last_seen_at: OffsetDateTime,
    /// Seen for the first time in the last seven days, on a look after the first one, which took stock.
    is_new: bool,
}

impl FoundDestinationView {
    fn of(row: found::Model, fresh_after: Option<OffsetDateTime>) -> Self {
        let is_new = fresh_after.is_some_and(|after| row.first_seen_at > after);
        Self {
            is_new,
            kind: FoundKindView::of(row.kind),
            key: row.key,
            url: row.url,
            mentions: row.mentions,
            first_seen_at: row.first_seen_at,
            last_seen_at: row.last_seen_at,
        }
    }
}

/// The destinations the weekly look found.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = FoundDestinations)]
pub(crate) struct FoundDestinationsView {
    /// When Pinler last looked. Null before the first look, which follows the first save of the profile.
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    #[schema(required = true)]
    looked_at: Option<OffsetDateTime>,
    /// When it looks next. Null before the first look.
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    #[schema(required = true)]
    next_look_at: Option<OffsetDateTime>,
    /// At most 200, the first seen most recently first.
    destinations: Vec<FoundDestinationView>,
}

/// List the destinations found on the weekly look
///
/// Sites the project's answers cite and GitHub lists that prepared lists link to, none of them in the catalog, each
/// with when it was first and last seen.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/destination-candidates/found",
    operation_id = "listFoundDestinations",
    tag = "Submissions",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "Successful response.", body = FoundDestinationsView))
)]
pub(crate) async fn list_found_destinations(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<FoundDestinationsView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let rows = found::Entity::find()
        .filter(found::Column::ProjectId.eq(project.uuid()))
        .order_by_desc(found::Column::FirstSeenAt)
        .order_by_asc(found::Column::Kind)
        .order_by_asc(found::Column::Key)
        .limit(MOST)
        .all(txn.conn())
        .await?;
    let looked = look::Entity::find_by_id(project.uuid())
        .one(txn.conn())
        .await?;
    txn.rollback().await?;
    let week_ago = cx.now() - Duration::days(7);
    let fresh_after = looked
        .as_ref()
        .map(|looked| looked.first_looked_at.max(week_ago - Duration::seconds(1)));
    Ok(Json(FoundDestinationsView {
        looked_at: looked.as_ref().map(|looked| looked.looked_at),
        next_look_at: looked.map(|looked| looked.next_at),
        destinations: rows
            .into_iter()
            .map(|row| FoundDestinationView::of(row, fresh_after))
            .collect(),
    }))
}
