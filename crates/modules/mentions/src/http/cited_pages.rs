// SPDX-License-Identifier: Apache-2.0
//! The pages answers cited for a project, and a reading of one of them for the product and its competitors.

use std::collections::HashMap;

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_http::{ApiResult, Paging, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolBody, ToolHints, ToolNote};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_research_data_api::{
    CITATION_WINDOW_DAYS, CitedPageAsked, CitedPagesAsked, LONGEST_CITED_PAGE_DAYS, PageOwner,
    ResearchData, WRONG_CITED_PAGE_DAYS, is_page_id,
};
use sea_orm::ActiveValue::Set;
use sea_orm::sea_query::OnConflict;
use sea_orm::{ColumnTrait as _, EntityTrait as _, QueryFilter as _};
use serde::Deserialize;
use serde_json::{Value, json};
use utoipa::IntoParams;
use utoipa::openapi::extensions::Extensions;
use utoipa::openapi::{Object, ObjectBuilder, Type};
use uuid::Uuid;

use super::open;
use super::views::{CheckView, CitedPageView, CitedPagesView, ReadingView};
use crate::domain::product::Product;
use crate::domain::reading::{PageFindings, page_findings};
use crate::neighbours::profile;
use crate::page_reader;
use crate::questions::competitors;
use crate::tables::kinds::PageState;
use crate::tables::page_check;

const WRONG_OWNER: &str = "Give owner as project, competitor or other.";
const NOT_CITED: &str = "This page is not among the pages answers cited for this project.";
/// Why a list tool names the defaults of its pages.
const PAGES: &str = "The defaults of the pages stand in the schema now; without them an agent gets the first page as before.";
const DAYS: &str =
    "The default stands in the schema now; without it an agent gets the last 90 days as before.";
const ONE_PAGE: &str = "New: an agent and the chat find one page by its id, wherever it stands on the list and whenever it was cited.";
const ANY_ID: &str = "The operation answers an id it does not know with the old sentence, so the tool no longer refuses one first.";

pub(crate) fn list_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_cited_pages"))
        .description("List the pages the project's captured answers cited in the last days (default 90), the pages cited for the most questions first, with the questions, engines, whether the page is the project's, a competitor's or another site's, and its latest reading.")
        .hints(ToolHints::reads().open_world(false))
        .rename(Member::path("id"), "projectId")
        .differs("days", DAYS)
        .differs("pageId", ONE_PAGE)
        .differs("limit", PAGES)
        .differs("offset", PAGES)
}

pub(crate) fn check_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("check_cited_page"))
        .changes(super::shown::cited_page("Reads this page again."))
        .description("Read one cited page from its own site and keep whether it links or names the product and which saved competitors it links or names.")
        .hints(hints.open_world(true))
        .rename(Member::path("id"), "projectId")
        .differs("pageId", ANY_ID)
        .body(ToolBody::EmptyObject)
}

/// Which cited pages.
#[derive(Debug, Clone, Deserialize, IntoParams)]
#[serde(try_from = "Sent", rename_all = "camelCase")]
pub(crate) struct Which {
    /// Pages cited in the last this many days.
    #[param(schema_with = days_asked, required = false)]
    days: u32,
    /// Only the pages of the project, of a competitor or of another site.
    #[param(schema_with = owner_asked, required = false)]
    owner: Option<PageOwner>,
    /// Only the page with this id. It is found whenever it was cited, so days, owner, limit and offset do not count for
    /// it, and an id of no cited page finds nothing.
    #[param(required = false)]
    page_id: Option<String>,
}

/// The values as they came in the address.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Sent {
    days: Option<Value>,
    owner: Option<Value>,
    page_id: Option<String>,
}

impl TryFrom<Sent> for Which {
    type Error = &'static str;

    fn try_from(sent: Sent) -> Result<Self, Self::Error> {
        Ok(Self {
            days: days(sent.days.as_ref())?,
            owner: owner(sent.owner.as_ref())?,
            page_id: sent.page_id,
        })
    }
}

fn days(sent: Option<&Value>) -> Result<u32, &'static str> {
    let Some(sent) = sent else {
        return Ok(CITATION_WINDOW_DAYS);
    };
    let text = sent.as_str().unwrap_or_default();
    let is_digits = text.bytes().all(|byte| byte.is_ascii_digit());
    let number = text.parse::<u32>().ok().filter(|_| is_digits);
    let number = number.filter(|days| (1..=LONGEST_CITED_PAGE_DAYS).contains(days));
    number.ok_or(WRONG_CITED_PAGE_DAYS)
}

fn owner(sent: Option<&Value>) -> Result<Option<PageOwner>, &'static str> {
    let Some(sent) = sent else {
        return Ok(None);
    };
    match sent.as_str() {
        Some("project") => Ok(Some(PageOwner::Project)),
        Some("competitor") => Ok(Some(PageOwner::Competitor)),
        Some("other") => Ok(Some(PageOwner::Other)),
        _ => Err(WRONG_OWNER),
    }
}

/// The type reads these values itself, because each has a sentence of its own.
fn as_sent() -> Extensions {
    Extensions::from_iter([("x-as-sent", true)])
}

fn days_asked() -> Object {
    ObjectBuilder::new()
        .schema_type(Type::Integer)
        .minimum(Some(1))
        .maximum(Some(LONGEST_CITED_PAGE_DAYS))
        .default(Some(json!(CITATION_WINDOW_DAYS)))
        .extensions(Some(as_sent()))
        .build()
}

fn owner_asked() -> Object {
    ObjectBuilder::new()
        .schema_type(Type::String)
        .enum_values(Some(["project", "competitor", "other"]))
        .extensions(Some(as_sent()))
        .build()
}

/// The latest reading of each of these pages, by page.
pub(super) async fn checks(
    txn: &TenantTxn,
    project: ProjectId,
    pages: impl IntoIterator<Item = String>,
) -> Result<HashMap<String, page_check::Model>, DbErr> {
    let found = page_check::Entity::find()
        .filter(page_check::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(page_check::Column::ProjectId.eq(project.uuid()))
        .filter(page_check::Column::PageId.is_in(pages))
        .all(txn.conn())
        .await?;
    let by_page = found
        .into_iter()
        .map(|check| (check.page_id.clone(), check));
    Ok(by_page.collect())
}

/// List cited pages
///
/// The pages the project's captured answers cited in the last days, the pages cited for the most questions first. Each has
/// the questions and engines, whose page it is, and its latest reading. A page belongs to a competitor when an answer's run
/// named it or when its site is a saved competitor. With the id of a page the list has that page alone. Only stored
/// evidence is used; nothing is asked of a supplier. Without the research module, which holds the evidence, this is
/// refused.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/cited-pages",
    operation_id = "listCitedPages",
    tag = "Mentions",
    params(("id" = Uuid, Path, description = "The project."), Which, Paging),
    responses((status = 200, description = "Successful response.", body = CitedPagesView))
)]
pub(crate) async fn list_cited_pages(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(which): Query<Which>,
    Query(paging): Query<Paging>,
) -> ApiResult<Json<CitedPagesView>> {
    let opened = open(&cx, &caller, id).await?;
    let mut answer = CitedPagesView {
        days: which.days,
        total: 0,
        limit: paging.limit(),
        offset: paging.offset(),
        pages: Vec::new(),
    };
    let research = cx.service::<dyn ResearchData>(&opened.scope).await?;
    let txn = cx.txn(&opened.scope).await?;
    let competitor_sites = competitors(&txn, opened.id).await?;
    txn.rollback().await?;
    let asked = CitedPagesAsked {
        project: opened.id,
        days: which.days,
        owner: which.owner,
        competitor_sites,
        limit: u32::try_from(answer.limit).unwrap_or(u32::MAX),
        offset: u32::try_from(answer.offset).unwrap_or(u32::MAX),
        page_id: which.page_id,
    };
    let found = research.cited_pages(&opened.call, asked).await??;
    answer.total = found.total;
    let txn = cx.txn(&opened.scope).await?;
    let ids = found.pages.iter().map(|page| page.page_id.clone());
    let mut readings = checks(&txn, opened.id, ids).await?;
    txn.rollback().await?;
    let pages = found.pages.into_iter().map(|page| {
        let reading = readings.remove(&page.page_id);
        CitedPageView::of(page, reading)
    });
    answer.pages = pages.collect();
    Ok(Json(answer))
}

/// Read a cited page
///
/// Reads one cited page from its own site, never following a link to another site, and keeps whether it links or names
/// the product and which saved competitors it links or names. The page must be one an answer cited for this project.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/cited-pages/{pageId}/check",
    operation_id = "checkCitedPage",
    tag = "Mentions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("pageId" = String, Path, description = "The page, as the list of cited pages names it.")
    ),
    responses((status = 200, description = "Successful response.", body = ReadingView))
)]
pub(crate) async fn check_cited_page(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, page_id)): Path<(Uuid, String)>,
) -> ApiResult<Json<ReadingView>> {
    let opened = open(&cx, &caller, id).await?;
    let missing = || Problem::not_found(NOT_CITED);
    if !is_page_id(&page_id) {
        return Err(missing().into());
    }
    let research = cx.service::<dyn ResearchData>(&opened.scope).await?;
    let asked = CitedPageAsked {
        project: opened.id,
        page_id: page_id.clone(),
    };
    let found = research.cited_page(&opened.call, asked).await??;
    let url = found.ok_or_else(missing)?;
    let profile = profile(&cx, &opened.scope, &opened.call, opened.id).await?;
    let txn = cx.txn(&opened.scope).await?;
    let competitors = competitors(&txn, opened.id).await?;
    txn.rollback().await?;
    let read = page_reader::read(&cx.outbound_for(&opened.scope), &url).await;
    let findings = match read.state {
        PageState::Found => {
            let terms = Product::of(&opened.project, profile.as_ref()).terms();
            page_findings(&read.source, &read.url, &terms, &competitors)
        }
        PageState::Gone | PageState::Unreadable => PageFindings::default(),
    };
    let row = page_check::ActiveModel {
        id: Set(cx.ids().next()),
        workspace_id: Set(opened.scope.workspace().uuid()),
        project_id: Set(opened.id.uuid()),
        page_id: Set(page_id.clone()),
        url: Set(url.clone()),
        state: Set(read.state),
        links_product: Set(findings.links_product),
        mentions_product: Set(findings.mentions_product),
        competitors_linked: Set(findings.competitors_linked),
        competitors_mentioned: Set(findings.competitors_mentioned),
        checked_at: Set(cx.now()),
    };
    let txn = cx.txn(&opened.scope).await?;
    let kept = keep(&txn, row).await?;
    txn.commit().await?;
    Ok(Json(ReadingView {
        page_id,
        url,
        check: CheckView::from(kept),
    }))
}

/// Keeps a reading in place of the one before it.
async fn keep(txn: &TenantTxn, row: page_check::ActiveModel) -> Result<page_check::Model, DbErr> {
    let one_a_page = [page_check::Column::ProjectId, page_check::Column::PageId];
    let replaced = [
        page_check::Column::Url,
        page_check::Column::State,
        page_check::Column::LinksProduct,
        page_check::Column::MentionsProduct,
        page_check::Column::CompetitorsLinked,
        page_check::Column::CompetitorsMentioned,
        page_check::Column::CheckedAt,
    ];
    let conflict = OnConflict::columns(one_a_page)
        .update_columns(replaced)
        .to_owned();
    page_check::Entity::insert(row)
        .on_conflict(conflict)
        .exec_with_returning(txn.conn())
        .await
}
