// SPDX-License-Identifier: Apache-2.0
//! The counts of a project's entries by stage, with the product's own site before the first entry went out and now.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::contract::Call;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_http::{ApiResult, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use ever_pinler_projects_api::{ProjectId, Projects};
use ever_pinler_research_data_api::{ResearchData, SiteReading, SiteReadingsAsked};
use sea_orm::sea_query::{Expr, ExprTrait as _};
use sea_orm::{ColumnTrait as _, DbErr, EntityTrait as _, QueryFilter as _, QuerySelect as _};
use serde::Serialize;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::profiles;
use crate::summary::{Counts, Figures, counts, target_site};
use crate::tables::kinds::State as EntryState;
use crate::tables::{entry, event};

pub(crate) fn summary_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_submission_summary"))
        .no_outside_text()
        .description("Count submissions by stage: prepared, sending, waiting on the person, sent, accepted, listed and closed. ownSite gives the referring domains and monthly visits of the product site before the first entry went out and now; measure the site with estimate_research and run_research (backlinks and domain, target ownSite.site) to add a reading.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

/// The number a run read, the day it read it and the run.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = SiteReading)]
pub(crate) struct SiteReadingView {
    #[schema(value_type = f64)]
    value: serde_json::Number,
    /// Day the run read the value.
    #[schema(format = Date)]
    read_at: String,
    /// The run that read the value.
    run_id: Uuid,
}

impl SiteReadingView {
    pub(crate) fn of(reading: SiteReading) -> Self {
        Self {
            value: reading.value,
            read_at: reading.read_at.to_string(),
            run_id: reading.run.0,
        }
    }
}

/// The figures of a site.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = SiteFigures)]
pub(crate) struct SiteFiguresView {
    /// Referring domains from the newest backlinks run on the site.
    #[schema(required = true)]
    referring_domains: Option<SiteReadingView>,
    /// Estimated organic visits a month from the newest domain run on the site.
    #[schema(required = true)]
    monthly_visits: Option<SiteReadingView>,
}

impl SiteFiguresView {
    fn of(figures: Figures) -> Self {
        Self {
            referring_domains: figures.referring_domains.map(SiteReadingView::of),
            monthly_visits: figures.monthly_visits.map(SiteReadingView::of),
        }
    }
}

/// The product's site before the first entry went out and now.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = OwnSiteFigures)]
pub(crate) struct OwnSiteView {
    /// Host to measure, without www. Use it as the target of a backlinks or domain run.
    site: String,
    /// When the project's first entry went out. Null while nothing has been sent.
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    #[schema(required = true)]
    first_sent_at: Option<OffsetDateTime>,
    /// The newest readings taken at or before the first entry went out. Null while nothing has been sent.
    #[schema(required = true)]
    before: Option<SiteFiguresView>,
    latest: SiteFiguresView,
}

/// How many entries of a project are in each stage.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = SubmissionSummary)]
pub(crate) struct SubmissionSummaryView {
    prepared: u64,
    sending: u64,
    needs_you: u64,
    sent: u64,
    accepted: u64,
    listed: u64,
    closed: u64,
    open: u64,
    /// The product's site (its website address, else the project domain) before the first entry went out and now,
    /// from the project's completed backlinks and domain runs on that host. A run without a target counts for the
    /// project domain. Null when neither address has a host.
    #[schema(required = true)]
    own_site: Option<OwnSiteView>,
}

impl SubmissionSummaryView {
    fn of(counts: Counts, own_site: Option<OwnSiteView>) -> Self {
        Self {
            prepared: counts.prepared,
            sending: counts.sending,
            needs_you: counts.needs_you,
            sent: counts.sent,
            accepted: counts.accepted,
            listed: counts.listed,
            closed: counts.closed,
            open: counts.open,
            own_site,
        }
    }
}

/// Count submissions by stage
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/submissions/summary",
    operation_id = "getSubmissionSummary",
    tag = "Submissions",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "Successful response.", body = SubmissionSummaryView))
)]
pub(crate) async fn get_submission_summary(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<SubmissionSummaryView>> {
    let scope = TenantScope::of(&caller);
    let call = cx.call(&caller.workspace);
    let project = ProjectId::from(id);
    let projects = cx.service::<dyn Projects>(&scope).await?;
    let found = projects.find(&call, project).await??;
    let txn = cx.txn(&scope).await?;
    let website = profiles::find(&txn, project)
        .await?
        .and_then(|profile| profile.website_url);
    let totals = state_totals(&txn, project).await?;
    let first_sent_at = first_sent_at(&txn, project).await?;
    txn.rollback().await?;
    let website = website.as_deref();
    let own_site = own_site(
        &cx,
        &scope,
        &call,
        project,
        website,
        &found.domain,
        first_sent_at,
    )
    .await?;
    Ok(Json(SubmissionSummaryView::of(counts(&totals), own_site)))
}

/// The figures of the product site: the website of the profile, else the project domain. None when neither has a
/// host.
pub(super) async fn own_site(
    cx: &ModuleContext,
    scope: &TenantScope,
    call: &Call,
    project: ProjectId,
    website: Option<&str>,
    domain: &str,
    first_sent_at: Option<OffsetDateTime>,
) -> ApiResult<Option<OwnSiteView>> {
    let Some(sites) = Sites::of(website, domain) else {
        return Ok(None);
    };
    let figures = sites.figures(cx, scope, call, project, first_sent_at);
    Ok(Some(figures.await?))
}

/// The site of the product and its referring domains as they stood at each moment, `None` for now. None when the
/// project has no site to measure. Without the research of the installation the site counts as not measured.
pub(super) async fn referring_domains_at(
    cx: &ModuleContext,
    scope: &TenantScope,
    call: &Call,
    project: ProjectId,
    website: Option<&str>,
    domain: &str,
    moments: &[Option<OffsetDateTime>],
) -> ApiResult<Option<(String, Vec<Option<SiteReading>>)>> {
    let Some(sites) = Sites::of(website, domain) else {
        return Ok(None);
    };
    let Some(research) = cx.service::<dyn ResearchData>(scope).await.ok() else {
        return Ok(Some((sites.site, vec![None; moments.len()])));
    };
    let mut found = Vec::with_capacity(moments.len());
    for until in moments {
        let asked = SiteReadingsAsked {
            project,
            sites: vec![sites.site.clone()],
            until: *until,
            own_site: sites.project_site.clone(),
        };
        let readings = research.site_readings(call, asked).await??;
        found.push(Figures::of(readings, &sites.site).referring_domains);
    }
    Ok(Some((sites.site, found)))
}

/// The number of entries of the project in each state.
async fn state_totals(
    txn: &TenantTxn,
    project: ProjectId,
) -> Result<Vec<(EntryState, u64)>, DbErr> {
    let rows: Vec<(EntryState, i64)> = entry::Entity::find()
        .select_only()
        .column(entry::Column::State)
        .column_as(Expr::col(entry::Column::Id).count(), "total")
        .filter(entry::Column::ProjectId.eq(project.uuid()))
        .group_by(entry::Column::State)
        .into_tuple()
        .all(txn.conn())
        .await?;
    let totals = rows.into_iter().map(|(state, total)| {
        let total = u64::try_from(total).unwrap_or_default();
        (state, total)
    });
    Ok(totals.collect())
}

/// When the project's first entry went out.
pub(super) async fn first_sent_at(
    txn: &TenantTxn,
    project: ProjectId,
) -> Result<Option<OffsetDateTime>, DbErr> {
    let first: Option<Option<OffsetDateTime>> = event::Entity::find()
        .select_only()
        .column_as(Expr::col(event::Column::CreatedAt).min(), "first")
        .filter(event::Column::ProjectId.eq(project.uuid()))
        .filter(event::Column::Kind.eq("sent"))
        .into_tuple()
        .one(txn.conn())
        .await?;
    Ok(first.flatten())
}

/// The site to measure and the project's own site, for the runs typed without a target.
struct Sites {
    site: String,
    project_site: Option<String>,
}

impl Sites {
    /// The website of the profile, else the project domain. None when neither has a host.
    fn of(website: Option<&str>, domain: &str) -> Option<Self> {
        let project_site = target_site(domain);
        let site = website
            .and_then(target_site)
            .or_else(|| project_site.clone());
        let site = site.filter(|site| !site.is_empty())?;
        let project_site = project_site.filter(|site| !site.is_empty());
        Some(Self { site, project_site })
    }

    /// The readings of the site now and, once an entry went out, as they stood then. Without the research of the
    /// installation the site counts as not measured.
    async fn figures(
        self,
        cx: &ModuleContext,
        scope: &TenantScope,
        call: &Call,
        project: ProjectId,
        first_sent_at: Option<OffsetDateTime>,
    ) -> ApiResult<OwnSiteView> {
        let research = cx.service::<dyn ResearchData>(scope).await.ok();
        let asked = |until| SiteReadingsAsked {
            project,
            sites: vec![self.site.clone()],
            until,
            own_site: self.project_site.clone(),
        };
        let read = |asked: SiteReadingsAsked| {
            let research = research.clone();
            let site = self.site.clone();
            async move {
                let Some(research) = research else {
                    return ApiResult::Ok(Figures::default());
                };
                let readings = research.site_readings(call, asked).await??;
                Ok(Figures::of(readings, &site))
            }
        };
        let latest = SiteFiguresView::of(read(asked(None)).await?);
        let before = match first_sent_at {
            Some(first) => Some(SiteFiguresView::of(read(asked(Some(first))).await?)),
            None => None,
        };
        Ok(OwnSiteView {
            site: self.site,
            first_sent_at,
            before,
            latest,
        })
    }
}
