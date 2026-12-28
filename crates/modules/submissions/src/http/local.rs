// SPDX-License-Identifier: Apache-2.0
//! The business of a project on local directories: its name, address and phone number as the person keeps them, the
//! listings the person added, each read to see whether its page shows the same, and the local directories of the
//! catalog that have no listing yet. A person adds and corrects every listing on the directory's own site.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_destination_api::Playbook;
use ever_pinler_destinations::handoff::site_host;
use ever_pinler_destinations::listing::PageState;
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::outbound::Outbound;
use ever_pinler_plugin_api::tool::{Member, ToolBody, ToolHints, ToolNote};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_text_rules::characters::trim;
use sea_orm::ActiveValue::Set;
use sea_orm::{
    ActiveEnum as _, ActiveModelTrait as _, ColumnTrait as _, DbErr, EntityTrait as _,
    IntoActiveModel as _, PaginatorTrait as _, QueryFilter as _, QueryOrder as _,
};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;
use utoipa::openapi::Object;
use uuid::Uuid;

use super::{Opened, open};
use crate::catalogue::destinations;
use crate::local::{Business, Seen, seen};
use crate::read::pages;
use crate::tables::kinds::ListingCheck;
use crate::tables::{business, local_listing};
use crate::views::words;

/// The most listings a project keeps.
const MOST_LISTINGS: u64 = 30;
/// The topic that marks a local directory in the catalog.
const LOCAL_TOPIC: &str = "local business";
const NO_BUSINESS: &str = "Save the name, address and phone number of the business first.";
const NOT_HERE: &str = "This listing does not exist in the project.";
const ONE_A_SITE: &str =
    "The business has a listing on this site already. Remove it to add another.";
const TOO_MANY: &str = "A project keeps at most 30 local listings. Remove one first.";
const NOT_AN_ADDRESS: &str = "Give the listing as an https address of its page.";

fn listings_tool(name: &'static str, description: &'static str, hints: ToolHints) -> ToolNote {
    ToolNote::new(ToolName::from_static(name))
        .description(description)
        .hints(hints)
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn get_tool() -> ToolNote {
    listings_tool(
        "get_local_listings",
        "Show the business details kept for local directories (name, address, phone number), each listing the person added with whether its page showed the same details when it was last read, and the local directories of the catalog with no listing yet. A person adds or corrects a listing on the directory's own site; Pinler only reads the pages.",
        ToolHints::reads(),
    )
}

pub(crate) fn save_business_tool() -> ToolNote {
    listings_tool(
        "save_business_details",
        "Save the name, address and phone number of the business exactly as local directories should show them. Every listing is read again on the next check.",
        ToolHints::writes().idempotent(true),
    )
}

pub(crate) fn add_tool() -> ToolNote {
    listings_tool(
        "add_local_listing",
        "Add the https address of the business's listing page on a local directory, then read that page once to see whether it shows the saved name, address and phone number. One listing per site. Ask the person for the address; never create a listing.",
        ToolHints::writes().open_world(true),
    )
}

pub(crate) fn check_tool() -> ToolNote {
    listings_tool(
        "check_local_listings",
        "Read every local listing page of the business again and say for each whether it shows the saved name, address and phone number. A page that refuses to be read is left to the person to check.",
        ToolHints::writes().idempotent(true).open_world(true),
    )
    .body(ToolBody::EmptyObject)
}

pub(crate) fn remove_tool() -> ToolNote {
    listings_tool(
        "remove_local_listing",
        "Stop following one local listing of the business. The listing on the directory stays as it is.",
        ToolHints::writes().destructive(true).idempotent(true),
    )
    .changes(super::shown::listing("Takes this listing off the list."))
}

/// The business as local directories should show it.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = BusinessDetails)]
pub(crate) struct BusinessDetails {
    #[schema(min_length = 1, max_length = 200, extensions(("x-trim" = json!(true))))]
    name: String,
    /// The street and number, as on the business's own site.
    #[schema(min_length = 1, max_length = 200, extensions(("x-trim" = json!(true))))]
    street: String,
    #[schema(min_length = 1, max_length = 120, extensions(("x-trim" = json!(true))))]
    city: String,
    #[schema(required = false, max_length = 120)]
    region: Option<String>,
    #[schema(required = false, max_length = 20)]
    postal_code: Option<String>,
    #[schema(required = false, max_length = 80)]
    country: Option<String>,
    /// With its country code when the business is reached from abroad.
    #[schema(min_length = 6, max_length = 40, pattern = r"^\+?[0-9 ().\-/]+$")]
    phone: String,
}

impl BusinessDetails {
    fn of(row: business::Model) -> Self {
        Self {
            name: row.name,
            street: row.street,
            city: row.city,
            region: row.region,
            postal_code: row.postal_code,
            country: row.country,
            phone: row.phone,
        }
    }

    fn compared(&self) -> Business {
        Business {
            name: self.name.clone(),
            street: self.street.clone(),
            city: self.city.clone(),
            postal_code: self.postal_code.clone(),
            phone: self.phone.clone(),
        }
    }
}

fn checks() -> Object {
    words(&["unchecked", "matches", "differs", "gone", "unreadable"])
}

/// One listing of the business on a local directory.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = LocalListing)]
pub(crate) struct ListingView {
    id: Uuid,
    /// The host of the listing, without www.
    site: String,
    url: String,
    /// matches: the page shows the saved details; differs: it leaves one out or writes another; gone: the page is
    /// gone; unreadable: the site did not let the page be read, so a person checks it; unchecked: not read since the
    /// listing was added or the details changed.
    #[schema(schema_with = checks)]
    state: String,
    #[schema(required = true)]
    name_seen: Option<bool>,
    #[schema(required = true)]
    address_seen: Option<bool>,
    #[schema(required = true)]
    phone_seen: Option<bool>,
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    #[schema(required = true)]
    checked_at: Option<OffsetDateTime>,
}

impl ListingView {
    fn of(row: local_listing::Model) -> Self {
        Self {
            id: row.id,
            site: row.site,
            url: row.url,
            state: row.state.to_value(),
            name_seen: row.name_seen,
            address_seen: row.address_seen,
            phone_seen: row.phone_seen,
            checked_at: row.checked_at,
        }
    }
}

/// A local directory of the catalog where the business has no listing yet.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = LocalDirectory)]
pub(crate) struct DirectoryView {
    destination_id: String,
    name: String,
    /// Where a person adds the business.
    url: String,
}

/// The business on local directories.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = LocalListings)]
pub(crate) struct ListingsView {
    /// Null until the person saves them.
    #[schema(required = true)]
    business: Option<BusinessDetails>,
    /// The listings, by site.
    listings: Vec<ListingView>,
    /// Local directories of the catalog with no listing yet, for a person to add the business by hand.
    to_add: Vec<DirectoryView>,
}

/// The new listing.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = LocalListingInput)]
pub(crate) struct ListingInput {
    /// The https address of the business's page on the directory.
    #[schema(min_length = 12, max_length = 2000, format = Uri)]
    url: String,
}

fn conflict(sentence: &str) -> Problem {
    Problem::conflict("local_listing_conflict", sentence)
}

async fn business_of(
    txn: &TenantTxn,
    project: ProjectId,
) -> Result<Option<BusinessDetails>, DbErr> {
    let found = business::Entity::find_by_id(project.uuid())
        .one(txn.conn())
        .await?;
    Ok(found.map(BusinessDetails::of))
}

async fn listings_of(
    txn: &TenantTxn,
    project: ProjectId,
) -> Result<Vec<local_listing::Model>, DbErr> {
    local_listing::Entity::find()
        .filter(local_listing::Column::ProjectId.eq(project.uuid()))
        .order_by_asc(local_listing::Column::Site)
        .all(txn.conn())
        .await
}

/// Whether a destination of the catalog is a local directory.
fn is_local(playbook: &Playbook) -> bool {
    playbook
        .topics
        .iter()
        .any(|topic| topic.eq_ignore_ascii_case(LOCAL_TOPIC))
}

/// The local directories of the catalog without a listing on their site.
fn to_add(cx: &ModuleContext, listings: &[local_listing::Model]) -> Vec<DirectoryView> {
    let Ok(catalogue) = destinations(cx) else {
        return Vec::new();
    };
    let listed = |playbook: &Playbook| {
        let site = site_host(&playbook.url);
        listings
            .iter()
            .any(|listing| site.as_deref() == Some(listing.site.as_str()))
    };
    let open = catalogue
        .all()
        .iter()
        .filter(|playbook| is_local(playbook) && !listed(playbook));
    let each = open.map(|playbook| DirectoryView {
        destination_id: playbook.id.clone(),
        name: playbook.name.clone(),
        url: playbook
            .form
            .as_ref()
            .map_or_else(|| playbook.url.clone(), |form| form.url.clone()),
    });
    each.collect()
}

async fn answer(
    cx: &ModuleContext,
    txn: TenantTxn,
    project: ProjectId,
) -> ApiResult<Json<ListingsView>> {
    let business = business_of(&txn, project).await?;
    let rows = listings_of(&txn, project).await?;
    txn.commit().await?;
    let to_add = to_add(cx, &rows);
    let listings = rows.into_iter().map(ListingView::of).collect();
    Ok(Json(ListingsView {
        business,
        listings,
        to_add,
    }))
}

/// What one read of a listing page found.
#[derive(Debug, Clone, Copy)]
struct Read {
    state: ListingCheck,
    seen: Option<Seen>,
}

async fn read(outbound: &dyn Outbound, url: &str, business: &Business) -> Read {
    let page = pages::document(outbound, url, url).await;
    match page.state {
        PageState::Found => {
            let shown = seen(&page.body, business);
            let state = if shown.all() {
                ListingCheck::Matches
            } else {
                ListingCheck::Differs
            };
            Read {
                state,
                seen: Some(shown),
            }
        }
        PageState::Gone => Read {
            state: ListingCheck::Gone,
            seen: None,
        },
        PageState::Unreadable => Read {
            state: ListingCheck::Unreadable,
            seen: None,
        },
    }
}

fn noted(row: local_listing::Model, found: Read, at: OffsetDateTime) -> local_listing::ActiveModel {
    let mut row = row.into_active_model();
    row.state = Set(found.state);
    row.name_seen = Set(found.seen.map(|shown| shown.name));
    row.address_seen = Set(found.seen.map(|shown| shown.address));
    row.phone_seen = Set(found.seen.map(|shown| shown.phone));
    row.checked_at = Set(Some(at));
    row
}

fn cleaned(value: Option<&str>) -> Option<String> {
    let value = trim(value.unwrap_or_default());
    (!value.is_empty()).then(|| value.to_owned())
}

/// Show the business on local directories
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/local-listings",
    operation_id = "getLocalListings",
    tag = "Submissions",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "Successful response.", body = ListingsView))
)]
pub(crate) async fn get_local_listings(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<ListingsView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    answer(&cx, txn, project).await
}

/// Save the business details for local directories
///
/// Saves the name, address and phone number as directories should show them. Every listing waits for its next check.
#[utoipa::path(
    put,
    path = "/v1/projects/{id}/local-listings/business",
    operation_id = "saveBusinessDetails",
    tag = "Submissions",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = BusinessDetails,
    responses((status = 200, description = "Successful response.", body = ListingsView))
)]
pub(crate) async fn save_business_details(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<BusinessDetails>,
) -> ApiResult<Json<ListingsView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let row = business::ActiveModel {
        project_id: Set(project.uuid()),
        workspace_id: Set(caller.workspace.id.uuid()),
        name: Set(trim(&input.name).to_owned()),
        street: Set(trim(&input.street).to_owned()),
        city: Set(trim(&input.city).to_owned()),
        region: Set(cleaned(input.region.as_deref())),
        postal_code: Set(cleaned(input.postal_code.as_deref())),
        country: Set(cleaned(input.country.as_deref())),
        phone: Set(trim(&input.phone).to_owned()),
        updated_at: Set(cx.now()),
    };
    let kept = business::Entity::find_by_id(project.uuid())
        .one(txn.conn())
        .await?;
    if kept.is_some() {
        row.update(txn.conn()).await?;
    } else {
        row.insert(txn.conn()).await?;
    }
    let waiting = local_listing::ActiveModel {
        state: Set(ListingCheck::Unchecked),
        ..Default::default()
    };
    local_listing::Entity::update_many()
        .set(waiting)
        .filter(local_listing::Column::ProjectId.eq(project.uuid()))
        .exec(txn.conn())
        .await?;
    answer(&cx, txn, project).await
}

/// Add a local listing of the business
///
/// Adds the page of the business on a local directory and reads it once. One listing per site, 30 at most.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/local-listings",
    operation_id = "addLocalListing",
    tag = "Submissions",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = ListingInput,
    responses((status = 200, description = "Successful response.", body = ListingsView))
)]
pub(crate) async fn add_local_listing(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<ListingInput>,
) -> ApiResult<Json<ListingsView>> {
    let url = trim(&input.url).to_owned();
    let Some(site) = site_host(&url) else {
        return Err(Problem::bad_request(NOT_AN_ADDRESS).into());
    };
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let Some(kept) = business_of(&txn, project).await? else {
        return Err(conflict(NO_BUSINESS).into());
    };
    let of_project = local_listing::Column::ProjectId.eq(project.uuid());
    let count = local_listing::Entity::find()
        .filter(of_project.clone())
        .count(txn.conn())
        .await?;
    if count >= MOST_LISTINGS {
        return Err(conflict(TOO_MANY).into());
    }
    let same_site = local_listing::Column::Site.eq(site.as_str());
    let taken = local_listing::Entity::find()
        .filter(of_project)
        .filter(same_site)
        .one(txn.conn())
        .await?;
    if taken.is_some() {
        return Err(conflict(ONE_A_SITE).into());
    }
    // The page is read before the row is written, so a slow site holds no transaction open.
    txn.rollback().await?;
    let outbound = cx.outbound_for(&TenantScope::of(&caller));
    let found = read(&outbound, &url, &kept.compared()).await;
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let now = cx.now();
    let row = local_listing::Model {
        id: cx.ids().next(),
        workspace_id: caller.workspace.id.uuid(),
        project_id: project.uuid(),
        site,
        url,
        state: ListingCheck::Unchecked,
        name_seen: None,
        address_seen: None,
        phone_seen: None,
        checked_at: None,
        added_at: now,
    };
    noted(row, found, now).insert(txn.conn()).await?;
    answer(&cx, txn, project).await
}

/// Check the local listings of the business
///
/// Reads every listing page again and notes what each shows.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/local-listings/check",
    operation_id = "checkLocalListings",
    tag = "Submissions",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "Successful response.", body = ListingsView))
)]
pub(crate) async fn check_local_listings(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<ListingsView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let Some(kept) = business_of(&txn, project).await? else {
        return Err(conflict(NO_BUSINESS).into());
    };
    let rows = listings_of(&txn, project).await?;
    txn.rollback().await?;
    let compared = kept.compared();
    let outbound = cx.outbound_for(&TenantScope::of(&caller));
    let mut read_rows = Vec::with_capacity(rows.len());
    for row in rows {
        let found = read(&outbound, &row.url, &compared).await;
        read_rows.push((row.id, noted(row, found, cx.now())));
    }
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    for (listing, row) in read_rows {
        // A listing removed while the pages were read stays removed: the update finds no row and changes nothing.
        local_listing::Entity::update_many()
            .set(row)
            .filter(local_listing::Column::ProjectId.eq(project.uuid()))
            .filter(local_listing::Column::Id.eq(listing))
            .exec(txn.conn())
            .await?;
    }
    answer(&cx, txn, project).await
}

/// Stop following a local listing
#[utoipa::path(
    delete,
    path = "/v1/projects/{id}/local-listings/{listingId}",
    operation_id = "removeLocalListing",
    tag = "Submissions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("listingId" = Uuid, Path, description = "The listing."),
    ),
    responses((status = 200, description = "Successful response.", body = ListingsView))
)]
pub(crate) async fn remove_local_listing(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, listing)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<ListingsView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let removed = local_listing::Entity::delete_many()
        .filter(local_listing::Column::ProjectId.eq(project.uuid()))
        .filter(local_listing::Column::Id.eq(listing))
        .exec(txn.conn())
        .await?;
    if removed.rows_affected == 0 {
        return Err(Problem::not_found(NOT_HERE).into());
    }
    answer(&cx, txn, project).await
}
