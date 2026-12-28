// SPDX-License-Identifier: Apache-2.0
//! The destinations people propose for the catalog. A proposal stays in the workspace, where everyone in it reads it:
//! Pinler sends it nowhere and opens no page of it. A proposal shows its destination once the catalog holds it.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_destinations::handoff::site_host;
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use ever_pinler_text_rules::characters::trim;
use sea_orm::sea_query::OnConflict;
use sea_orm::{EntityTrait as _, IntoActiveModel as _, PaginatorTrait as _, QueryOrder as _};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use super::found::FoundKindView;
use crate::catalogue::destinations;
use crate::ranking::{in_catalog, proposed};
use crate::tables::proposal;

/// The most proposals a workspace keeps.
const MOST_PROPOSALS: u64 = 200;
const NOT_AN_ADDRESS: &str =
    "Give the https address of a site, or of a repository on GitHub for a list.";
const NOT_A_PAGE: &str = "Give the page with the rules as an https address.";
const TOO_MANY: &str = "A workspace keeps at most 200 proposals. Remove one first.";
const NOT_HERE: &str = "This proposal does not exist in the workspace.";

pub(crate) fn list_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_destination_proposals"))
        .description("List the destinations this workspace proposed for the catalog, newest first, each with what it takes and its rules page when the person gave them, and with its destination id once the catalog holds it.")
        .hints(ToolHints::reads())
}

pub(crate) fn propose_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("propose_destination"))
        .description("Keep a site or a GitHub list the catalog does not hold as a proposal of this workspace, with what it takes and the page with its rules. The proposal stays in the workspace and is sent nowhere. Propose only what the person asked for.")
        .hints(ToolHints::writes())
}

pub(crate) fn remove_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("remove_destination_proposal"))
        .changes(super::shown::proposal("Takes this proposal back."))
        .description(
            "Remove one proposal of this workspace. The catalog and the site stay as they are.",
        )
        .hints(ToolHints::writes().destructive(true).idempotent(true))
        .rename(Member::path("id"), "proposalId")
}

/// The destination to propose.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = DestinationProposalInput)]
pub(crate) struct ProposalInput {
    /// The https address of the site, or of the repository on GitHub for a list.
    #[schema(min_length = 12, max_length = 2000, format = Uri)]
    url: String,
    /// What it takes, in a sentence.
    #[schema(required = false, max_length = 500)]
    takes: Option<String>,
    /// The page with its rules.
    #[schema(required = false, max_length = 2000)]
    rules_url: Option<String>,
}

/// The destination of the catalog a proposal became.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ProposedDestination)]
pub(crate) struct ProposedView {
    id: String,
    name: String,
}

/// A destination this workspace proposed for the catalog.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = DestinationProposal)]
pub(crate) struct ProposalView {
    id: Uuid,
    kind: FoundKindView,
    /// The host of a site, or `owner/name` of a list.
    key: String,
    url: String,
    #[schema(required = true)]
    takes: Option<String>,
    #[schema(required = true)]
    rules_url: Option<String>,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    proposed_at: OffsetDateTime,
    /// Null until the catalog holds it.
    #[schema(required = true)]
    destination: Option<ProposedView>,
}

fn conflict(sentence: impl Into<String>) -> Problem {
    Problem::conflict("destination_proposal_conflict", sentence)
}

/// The words of an optional member, or none for one left empty.
fn given(value: Option<&str>) -> Option<String> {
    let value = trim(value.unwrap_or_default());
    (!value.is_empty()).then(|| value.to_owned())
}

/// Every proposal of the workspace, newest first, with its destination once the catalog holds it.
async fn answer(cx: &ModuleContext, txn: TenantTxn) -> ApiResult<Json<Vec<ProposalView>>> {
    let rows = proposal::Entity::find()
        .order_by_desc(proposal::Column::ProposedAt)
        .order_by_desc(proposal::Column::Id)
        .all(txn.conn())
        .await?;
    txn.commit().await?;
    let catalogue = destinations(cx)?;
    let views = rows.into_iter().map(|row| {
        let held = in_catalog(row.kind, &row.key, catalogue.all());
        ProposalView {
            destination: held.map(|held| ProposedView {
                id: held.id.clone(),
                name: held.name.clone(),
            }),
            id: row.id,
            kind: FoundKindView::of(row.kind),
            key: row.key,
            url: row.url,
            takes: row.takes,
            rules_url: row.rules_url,
            proposed_at: row.proposed_at,
        }
    });
    Ok(Json(views.collect()))
}

/// List the destinations this workspace proposed for the catalog
#[utoipa::path(
    get,
    path = "/v1/destination-proposals",
    operation_id = "listDestinationProposals",
    tag = "Submissions",
    responses((status = 200, description = "Successful response.", body = Vec<ProposalView>))
)]
pub(crate) async fn list_destination_proposals(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
) -> ApiResult<Json<Vec<ProposalView>>> {
    let txn = cx.txn(&TenantScope::of(&caller)).await?;
    answer(&cx, txn).await
}

/// Propose a destination for the catalog
///
/// Keeps the site or the GitHub list in the workspace, 200 at most. Nothing is sent anywhere, and no page is opened.
#[utoipa::path(
    post,
    path = "/v1/destination-proposals",
    operation_id = "proposeDestination",
    tag = "Submissions",
    request_body = ProposalInput,
    responses((status = 200, description = "Every proposal of the workspace.", body = Vec<ProposalView>))
)]
pub(crate) async fn propose_destination(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Body(input): Body<ProposalInput>,
) -> ApiResult<Json<Vec<ProposalView>>> {
    let url = trim(&input.url).to_owned();
    let (kind, key) = proposed(&url).ok_or_else(|| Problem::bad_request(NOT_AN_ADDRESS))?;
    let rules_url = given(input.rules_url.as_deref());
    if rules_url
        .as_deref()
        .is_some_and(|page| site_host(page).is_none())
    {
        return Err(Problem::bad_request(NOT_A_PAGE).into());
    }
    if let Some(held) = in_catalog(kind, &key, destinations(&cx)?.all()) {
        return Err(conflict(format!("The catalog has {} already.", held.name)).into());
    }
    let txn = cx.txn(&TenantScope::of(&caller)).await?;
    let already = format!("This workspace proposed {key} already.");
    let row = proposal::Model {
        id: cx.ids().next(),
        workspace_id: caller.workspace.id.uuid(),
        kind,
        key,
        url,
        takes: given(input.takes.as_deref()),
        rules_url,
        proposed_at: cx.now(),
    };
    // Two proposals of one site at the same moment: the table keeps the first, and the other hears so.
    let once = OnConflict::new().do_nothing().to_owned();
    let kept = proposal::Entity::insert(row.into_active_model())
        .on_conflict(once)
        .exec_without_returning(txn.conn())
        .await?;
    if kept == 0 {
        return Err(conflict(already).into());
    }
    // An error leaves the transaction without its insert.
    if proposal::Entity::find().count(txn.conn()).await? > MOST_PROPOSALS {
        return Err(conflict(TOO_MANY).into());
    }
    answer(&cx, txn).await
}

/// Remove a proposed destination
#[utoipa::path(
    delete,
    path = "/v1/destination-proposals/{id}",
    operation_id = "removeDestinationProposal",
    tag = "Submissions",
    params(("id" = Uuid, Path, description = "The proposal.")),
    responses((status = 200, description = "Every proposal of the workspace.", body = Vec<ProposalView>))
)]
pub(crate) async fn remove_destination_proposal(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<ProposalView>>> {
    let txn = cx.txn(&TenantScope::of(&caller)).await?;
    let removed = proposal::Entity::delete_by_id(id).exec(txn.conn()).await?;
    if removed.rows_affected == 0 {
        return Err(Problem::not_found(NOT_HERE).into());
    }
    answer(&cx, txn).await
}
