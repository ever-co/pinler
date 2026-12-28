// SPDX-License-Identifier: Apache-2.0
//! Index states of the pages of a project's site: asking the source about pages, within its daily quota, and listing
//! what it answered.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::contract::Nothing;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::principal::Caller;
use ever_pinler_core::problem::Problem;
use ever_pinler_db::TenantTxn;
use ever_pinler_http::{ApiResult, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{ToolHints, ToolNote};
use ever_pinler_site_source_api::SourceDescription;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::search::{chosen, refused};
use super::{Opened, open, source_failed, unreachable};
use crate::domain::pages::Site;
use crate::domain::quota::kept_for_people;
use crate::index::{self, Queued};
use crate::reach;
use crate::store::connections::connections_of;
use crate::store::index as states;
use crate::tables::kinds::{AskedBy, ConnectionState, IndexState};
use crate::tables::setup::connection;
use crate::tables::work::index_state;

/// The most addresses one call asks about.
const MOST_ADDRESSES: usize = 100;

/// The sentence of the old app when no Search Console property is connected.
const NO_INDEX_SOURCE: &str = "Connect Search Console with a property, then check again.";

/// The pages to check.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct InspectPagesInput {
    /// Up to 100 full addresses on the project's site.
    pub(crate) addresses: Vec<String>,
}

/// What the index knows of a page, or that it waits for its check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct IndexStateView {
    pub(crate) page: String,
    /// `waiting`, `indexed`, `not_indexed` or `failed`: the answer of the check before while a new one waits.
    pub(crate) state: String,
    /// When the page waits for a check, when that check may run.
    pub(crate) waits_until: Option<String>,
    /// The verdict in the source's words, such as `PASS` or `NEUTRAL`.
    pub(crate) verdict: Option<String>,
    /// What the source says about the page's coverage, in its words.
    pub(crate) coverage: Option<String>,
    pub(crate) last_crawl_at: Option<String>,
    pub(crate) checked_at: Option<String>,
    /// The report of the page at the source.
    pub(crate) report_link: Option<String>,
    /// Why the source would not say, or that the page left the index.
    pub(crate) reason: Option<String>,
    /// `person`, `agent`, `schedule` or `module`.
    pub(crate) asked_by: String,
}

/// The pages asked about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct InspectPagesView {
    pub(crate) pages: Vec<IndexStateView>,
    /// The pages checked on the next day, because today's quota is used.
    pub(crate) next_day: Vec<String>,
    /// What a person reads when pages wait for the next day.
    pub(crate) message: Option<String>,
}

/// What a person asks of the list.
#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query, rename_all = "camelCase")]
#[serde(rename_all = "camelCase")]
pub(crate) struct IndexStatesQuery {
    /// `waiting`, `indexed`, `not_indexed` or `failed`.
    #[serde(default)]
    pub(crate) state: Option<String>,
    /// 25 to 1,000 rows, 100 when not given.
    #[serde(default)]
    pub(crate) limit: Option<u64>,
    #[serde(default)]
    pub(crate) offset: Option<u64>,
}

/// A page of index states.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct IndexStatesView {
    pub(crate) states: Vec<IndexStateView>,
    pub(crate) total: u64,
    /// The inspections of today the source allows, and those asked so far.
    pub(crate) quota: QuotaView,
}

/// Today's quota of the connection that checks the index.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct QuotaView {
    pub(crate) per_day: u32,
    pub(crate) used: u32,
    pub(crate) used_by_people: u32,
    /// Kept for people, agents and other modules until 18:00 UTC.
    pub(crate) kept_for_people: u32,
}

fn time_text(at: Option<OffsetDateTime>) -> Option<String> {
    let format = time::format_description::well_known::Rfc3339;
    at.and_then(|at| at.format(&format).ok())
}

fn asked_by_name(by: AskedBy) -> &'static str {
    match by {
        AskedBy::Person => "person",
        AskedBy::Agent => "agent",
        AskedBy::Schedule => "schedule",
        AskedBy::Module => "module",
    }
}

fn state_name(state: IndexState) -> &'static str {
    match state {
        IndexState::Waiting => "waiting",
        IndexState::Indexed => "indexed",
        IndexState::NotIndexed => "not_indexed",
        IndexState::Failed => "failed",
    }
}

impl From<index_state::Model> for IndexStateView {
    fn from(state: index_state::Model) -> Self {
        Self {
            page: state.page,
            state: state_name(state.state).to_owned(),
            waits_until: time_text(state.next_check_at),
            verdict: state.verdict,
            coverage: state.coverage,
            last_crawl_at: time_text(state.last_crawl_at),
            checked_at: time_text(state.checked_at),
            report_link: state.report_link,
            reason: state.reason,
            asked_by: asked_by_name(state.asked_by).to_owned(),
        }
    }
}

/// The connection of the project that checks the index, while it reads.
async fn index_connection(txn: &TenantTxn, opened: &Opened) -> ApiResult<connection::Model> {
    let connections = connections_of(txn, opened.id()).await?;
    let reads = |row: &connection::Model| {
        let open = matches!(
            row.state,
            ConnectionState::FirstImport | ConnectionState::Ready
        );
        row.gives_index && open
    };
    let found = connections.into_iter().find(reads);
    found.ok_or_else(|| Problem::conflict("no_index_source", NO_INDEX_SOURCE).into())
}

/// What the source of the connection allows.
async fn description_of(
    cx: &ModuleContext,
    opened: &Opened,
    connection: &connection::Model,
) -> ApiResult<SourceDescription> {
    let plugin = &connection.plugin_id;
    let source = match reach::source(cx, &opened.scope, plugin, connection.account_id).await {
        Ok(source) => source,
        Err(why) => return Err(unreachable(cx, opened, plugin, why).await),
    };
    let description = source.describe(&opened.call, Nothing {}).await;
    description.map_err(|failed| source_failed(&failed))
}

/// The asked addresses, each once, in order, or the refusal of the first one off the property's site.
fn addresses_asked(
    input: InspectPagesInput,
    connection: &connection::Model,
) -> Result<Vec<String>, Problem> {
    if !(1..=MOST_ADDRESSES).contains(&input.addresses.len()) {
        return Err(refused(
            "invalid_addresses",
            "Ask about 1 to 100 addresses.",
        ));
    }
    let prefix = connection.scope_kind == "prefix";
    let site = Site {
        host: &connection.site_host,
        prefix: prefix.then_some(connection.scope_value.as_str()),
    };
    let mut asked: Vec<String> = Vec::with_capacity(input.addresses.len());
    for address in input.addresses {
        let address = address.trim().to_owned();
        if !site.keeps_address(&address) {
            let property = &connection.property;
            let sentence = format!(
                "The connected Search Console property {property} does not cover {address}."
            );
            return Err(refused("not_covered", &sentence));
        }
        if !asked.contains(&address) {
            asked.push(address);
        }
    }
    Ok(asked)
}

/// Queues a check of the pages asked, within today's quota of the project's index source.
pub(super) async fn queue(
    cx: &ModuleContext,
    opened: &Opened,
    addresses: Vec<String>,
    by: AskedBy,
) -> ApiResult<Queued> {
    let txn = cx.txn(&opened.scope).await?;
    let connection = index_connection(&txn, opened).await?;
    txn.rollback().await?;
    let addresses = addresses_asked(InspectPagesInput { addresses }, &connection)?;
    let description = description_of(cx, opened, &connection).await?;
    let Some(per_day) = description.inspections_per_day else {
        return Err(Problem::conflict("no_index_source", NO_INDEX_SOURCE).into());
    };
    let txn = cx.txn(&opened.scope).await?;
    let queued = index::ask(cx, &txn, &connection, &addresses, by, per_day).await?;
    txn.commit().await?;
    Ok(queued)
}

/// The pages asked, each once and in order, with what the index source of the project last found of each.
pub(super) async fn known(
    cx: &ModuleContext,
    opened: &Opened,
    addresses: Vec<String>,
) -> ApiResult<Vec<(String, Option<index_state::Model>)>> {
    let txn = cx.txn(&opened.scope).await?;
    let connection = index_connection(&txn, opened).await?;
    let addresses = addresses_asked(InspectPagesInput { addresses }, &connection)?;
    let mut found = states::states_of(&txn, connection.id, &addresses).await?;
    txn.rollback().await?;
    let with_state = |page: String| {
        let state = found.remove(&page);
        (page, state)
    };
    Ok(addresses.into_iter().map(with_state).collect())
}

/// Check pages in the index
///
/// Asks the source whether up to 100 pages of the project's site are in its index. Each page waits for its check,
/// keeping the answer of the check before; the checks run within the daily quota of the source, of which a fifth is
/// kept for people, agents and other modules until 18:00 UTC. Pages past today's quota wait for the next day, and the
/// answer says so.
#[utoipa::path(
    post,
    path = "/v1/projects/{projectId}/site-data/index/inspections",
    operation_id = "inspectPages",
    params(("projectId" = Uuid, Path, description = "The project.")),
    request_body = InspectPagesInput,
    responses(
        (status = 200, description = "Where each page stands.", body = InspectPagesView),
        (status = 409, description = "No connected source checks the index."),
        (status = 422, description = "No address, more than 100, or an address off the property's site.")
    )
)]
pub(crate) async fn inspect_pages(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(project): Path<Uuid>,
    Json(input): Json<InspectPagesInput>,
) -> ApiResult<Json<InspectPagesView>> {
    let opened = open(&cx, &caller, project).await?;
    let by = match caller.caller {
        Caller::IntegrationKey { .. } | Caller::Assistant { .. } => AskedBy::Agent,
        _ => AskedBy::Person,
    };
    let Queued { states, next_day } = queue(&cx, &opened, input.addresses, by).await?;
    let message = (!next_day.is_empty()).then(|| {
        let count = next_day.len();
        format!("Today's inspections are used; {count} pages are checked tomorrow.")
    });
    Ok(Json(InspectPagesView {
        pages: states.into_iter().map(IndexStateView::from).collect(),
        next_day,
        message,
    }))
}

pub(crate) fn inspect_pages_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("inspect_pages"))
        .description("Ask the connected source whether up to 100 pages of a project's site are in its index. The checks run within the source's daily quota; pages past it wait for the next day.")
        .hints(ToolHints::writes().idempotent(true))
}

fn state_asked(state: Option<&str>) -> Result<Option<IndexState>, Problem> {
    let choices = [
        ("waiting", Some(IndexState::Waiting)),
        ("indexed", Some(IndexState::Indexed)),
        ("not_indexed", Some(IndexState::NotIndexed)),
        ("failed", Some(IndexState::Failed)),
    ];
    let sentence = "Choose waiting, indexed, not_indexed or failed.";
    chosen(state, &choices, None, sentence)
}

/// List the index states of pages
///
/// The pages of the project asked about or checked by the schedule, the waiting ones first, then the newest checks,
/// with the verdict, the coverage, the last crawl and the link to the report at the source; and today's quota.
#[utoipa::path(
    get,
    path = "/v1/projects/{projectId}/site-data/index",
    operation_id = "listIndexStates",
    params(("projectId" = Uuid, Path, description = "The project."), IndexStatesQuery),
    responses(
        (status = 200, description = "A page of index states.", body = IndexStatesView),
        (status = 409, description = "No connected source checks the index.")
    )
)]
pub(crate) async fn list_index_states(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(project): Path<Uuid>,
    Query(query): Query<IndexStatesQuery>,
) -> ApiResult<Json<IndexStatesView>> {
    let state = state_asked(query.state.as_deref())?;
    let limit = query.limit.unwrap_or(100);
    if !(25..=1_000).contains(&limit) {
        return Err(refused("invalid_limit", "A page holds 25 to 1,000 rows.").into());
    }
    let opened = open(&cx, &caller, project).await?;
    let txn = cx.txn(&opened.scope).await?;
    let connection = index_connection(&txn, &opened).await?;
    let page = states::list(
        &txn,
        &[connection.id],
        state,
        limit,
        query.offset.unwrap_or(0),
    )
    .await?;
    let now = cx.now();
    let used = states::used(&txn, connection.id, now.date()).await?;
    txn.rollback().await?;
    let description = description_of(&cx, &opened, &connection).await?;
    let per_day = description.inspections_per_day.unwrap_or_default();
    Ok(Json(IndexStatesView {
        states: page.states.into_iter().map(IndexStateView::from).collect(),
        total: page.total,
        quota: QuotaView {
            per_day,
            used: used.all,
            used_by_people: used.by_people,
            kept_for_people: kept_for_people(per_day),
        },
    }))
}

pub(crate) fn list_index_states_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_index_states"))
        .description("List what the index of the connected source said about the pages of a project's site: waiting, indexed, not indexed or failed, with the verdict, coverage, last crawl and report link, and today's inspection quota.")
        .hints(ToolHints::reads())
}
