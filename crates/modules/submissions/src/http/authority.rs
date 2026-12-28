// SPDX-License-Identifier: Apache-2.0
//! How the referring domains of the product site moved since the campaign started: as they stood at its start, at the
//! end of each week since, and now.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::{ApiResult, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use ever_pinler_projects_api::{ProjectId, Projects};
use sea_orm::EntityTrait as _;
use serde::Serialize;
use time::{Duration, OffsetDateTime};
use utoipa::ToSchema;
use uuid::Uuid;

use super::summary::{SiteReadingView, referring_domains_at};
use crate::profiles;
use crate::tables::campaign;

/// The most weeks the answer goes back: the start of the campaign, then the newest weeks.
const MOST_WEEKS: usize = 12;

pub(crate) fn authority_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_campaign_authority"))
        .no_outside_text()
        .description("Show how the referring domains of the product's own site moved since the submission campaign started: the reading as it stood when the campaign started, at the end of each week since (the newest 12 weeks at most) and now. Readings come from the project's completed backlinks runs on the site; measure it with estimate_research and run_research (backlinks, target site) to add one.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

/// The referring domains as they stood at one moment.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = AuthorityPoint)]
pub(crate) struct PointView {
    /// The moment.
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    at: OffsetDateTime,
    /// The newest reading taken at or before it. Null while the site was not measured.
    #[schema(required = true)]
    referring_domains: Option<SiteReadingView>,
}

/// The product site since the campaign started.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = CampaignAuthority)]
pub(crate) struct AuthorityView {
    /// Host measured, without www. Null when neither the website of the profile nor the project domain has a host.
    #[schema(required = true)]
    site: Option<String>,
    /// When the campaign started. Null while the project has no campaign.
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    #[schema(required = true)]
    started_at: Option<OffsetDateTime>,
    /// The start of the campaign, the end of each week since and now, the oldest first. Empty without a campaign.
    points: Vec<PointView>,
}

/// The moments to read: the start, the end of each week since (the newest weeks only), and now.
pub(crate) fn moments(start: OffsetDateTime, now: OffsetDateTime) -> Vec<Option<OffsetDateTime>> {
    let mut weeks = Vec::new();
    let mut end = start + Duration::weeks(1);
    while end < now {
        weeks.push(end);
        end += Duration::weeks(1);
    }
    let kept = weeks.len().saturating_sub(MOST_WEEKS - 1);
    let newest = weeks.into_iter().skip(kept).map(Some);
    let mut moments = vec![Some(start)];
    moments.extend(newest);
    moments.push(None);
    moments
}

/// Follow the product site since the campaign started
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/submissions/campaign/authority",
    operation_id = "getCampaignAuthority",
    tag = "Submissions",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "Successful response.", body = AuthorityView))
)]
pub(crate) async fn get_campaign_authority(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<AuthorityView>> {
    let scope = TenantScope::of(&caller);
    let call = cx.call(&caller.workspace);
    let project = ProjectId::from(id);
    let projects = cx.service::<dyn Projects>(&scope).await?;
    let found = projects.find(&call, project).await??;
    let txn = cx.txn(&scope).await?;
    let website = profiles::find(&txn, project)
        .await?
        .and_then(|profile| profile.website_url);
    let started = campaign::Entity::find_by_id(project.uuid())
        .one(txn.conn())
        .await?
        .map(|campaign| campaign.created_at);
    txn.rollback().await?;
    let now = cx.now();
    let asked = started.map_or_else(Vec::new, |start| moments(start, now));
    let website = website.as_deref();
    let read = referring_domains_at(&cx, &scope, &call, project, website, &found.domain, &asked);
    let Some((site, readings)) = read.await? else {
        let empty = AuthorityView {
            site: None,
            started_at: started,
            points: Vec::new(),
        };
        return Ok(Json(empty));
    };
    let points = asked
        .iter()
        .zip(readings)
        .map(|(moment, reading)| PointView {
            at: moment.unwrap_or(now),
            referring_domains: reading.map(SiteReadingView::of),
        });
    Ok(Json(AuthorityView {
        site: Some(site),
        started_at: started,
        points: points.collect(),
    }))
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    #[test]
    fn the_moments_are_the_start_the_newest_week_ends_and_now() {
        let start = datetime!(2026-12-01 09:00 UTC);
        let soon = moments(start, datetime!(2026-12-05 09:00 UTC));
        assert_eq!(soon, [Some(start), None], "no week has ended yet");
        let three = moments(start, datetime!(2026-12-22 10:00 UTC));
        let ends = [8_i64, 15, 22]
            .map(|day| Some(datetime!(2026-12-01 09:00 UTC) + Duration::days(day - 1)));
        assert_eq!(three, [Some(start), ends[0], ends[1], ends[2], None]);
        let long = moments(start, start + Duration::weeks(40));
        assert_eq!(
            long.len(),
            MOST_WEEKS + 1,
            "the start, the newest weeks and now"
        );
        assert_eq!(long.first(), Some(&Some(start)));
        assert_eq!(long.get(1), Some(&Some(start + Duration::weeks(29))));
    }
}
