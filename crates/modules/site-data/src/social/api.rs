// SPDX-License-Identifier: Apache-2.0
//! Project operations shared by the Social tab and tools. Only a person may increase the workspace allowance.
use axum::{Json, extract::State};
use ever_pinler_auth::SignedIn;
use ever_pinler_core::{
    name::ToolName,
    principal::{CallerKind, Role, WorkspaceKind},
    problem::Problem,
};
use ever_pinler_db::TenantTxn;
use ever_pinler_http::{ApiResult, Body, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::{
    outbound::{CallOptions, HttpRequest, Redirects},
    tool::{ToolHints, ToolNote},
};
use ever_pinler_social_source_api::SocialSource;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::Duration;
use url::Url;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{
    SOURCE, handles, jobs, network,
    report::{Observations, SocialReport},
    store,
    tables::profile,
};
use crate::http::{Opened, open};

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in=Query,rename_all="camelCase")]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct SocialQuery {
    /// Days ending today in UTC, from 1 to 90. Defaults to 30.
    days: Option<u32>,
    /// One of x, instagram, tiktok, youtube, facebook, linkedin.
    network: Option<String>,
    /// Only this profile.
    profile_id: Option<Uuid>,
    /// Order posts by newest, views or engagement.
    sort: Option<String>,
    /// Restrict the post list to the first 1 to 500 results. Totals include all posts.
    limit: Option<u32>,
}

#[derive(Debug, Deserialize, ToSchema, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct SocialAccountInput {
    /// Network as listed in the social report.
    network: String,
    /// Public handle or profile URL.
    handle: String,
    /// Leave empty for your brand. Use the same name for all accounts of a competitor.
    competitor: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct SocialBudgetInput {
    daily_cents: u32,
}

#[derive(Debug, Deserialize, ToSchema, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct SocialDiscoveryInput {
    website: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SocialBudget {
    pub(super) daily_limit_micros: u32,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SocialChange {
    pub(super) id: Uuid,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SocialLink {
    pub(super) network: String,
    pub(super) handle: String,
    pub(super) url: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SocialDiscovery {
    pub(super) links: Vec<SocialLink>,
}

fn invalid(message: &'static str) -> Problem {
    Problem::new(422, "invalid_social_input", message)
}

/// Read the social accounts, daily followers, post activity, latest post metrics and brand comparisons for a project. Filter by network or account and rank posts by engagement or views.
#[utoipa::path(
    get,
    path = "/v1/projects/{projectId}/site-data/social",
    operation_id = "getSocialReport",
    params(("projectId" = Uuid, Path, description = "The project."), SocialQuery),
    responses((status = 200, description = "Read the social accounts, daily followers, post activity, latest post metrics and brand comparisons for a project. Filter by network or account and rank posts by engagement or views.", body = SocialReport))
)]
pub(crate) async fn get_social_report(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(project): Path<Uuid>,
    Query(query): Query<SocialQuery>,
) -> ApiResult<Json<SocialReport>> {
    let opened = open(&cx, &caller, project).await?;

    let days = query.days.unwrap_or(30);
    if !(1..=90).contains(&days)
        || query
            .network
            .as_deref()
            .is_some_and(|n| network(n).is_none())
        || query.limit.is_some_and(|n| !(1..=500).contains(&n))
    {
        return Err(invalid(
            "Choose a listed network, 1 to 90 days and a limit of 1 to 500 posts.",
        )
        .into());
    }
    let can_manage = caller.role() == Some(Role::Owner)
        && caller.workspace.kind != WorkspaceKind::Demo
        && matches!(caller.kind(), CallerKind::Account | CallerKind::LocalOwner);
    let connected = cx
        .connected_as::<dyn SocialSource>(&opened.scope, &SOURCE, None)
        .await
        .is_ok();
    let today = cx.now().date();
    let length = Duration::days(i64::from(days));
    let since = today - length - length;
    let txn = cx.txn(&opened.scope).await?;
    let budget = store::allowance(&txn, today).await?;
    let mut accounts = store::profiles(&txn, project).await?;
    accounts.retain(|a| {
        query.network.as_ref().is_none_or(|n| *n == a.network)
            && query.profile_id.is_none_or(|id| a.id == id)
    });
    let observations = Observations {
        accounts,
        today,
        length,
        readings: store::readings(&txn, project, since).await?,
        posts: store::posts(&txn, project, since.midnight().assume_utc()).await?,
    };
    txn.rollback().await?;
    let mut result = observations.report(&opened.project.name, connected, can_manage, &budget);
    match query.sort.as_deref() {
        Some("views") => result.posts.sort_by_key(|p| std::cmp::Reverse(p.views)),
        Some("engagement") => result.posts.sort_by(|a, b| {
            b.engagement
                .partial_cmp(&a.engagement)
                .unwrap_or(std::cmp::Ordering::Equal)
        }),
        None | Some("newest") => {}
        _ => return Err(invalid("Order posts by newest, views or engagement.").into()),
    }
    if let Some(max) = query.limit {
        result.posts.truncate(max as usize);
    }
    Ok(Json(result))
}

async fn held(txn: &TenantTxn, project: Uuid, id: Uuid) -> ApiResult<profile::Model> {
    Ok(store::lock(txn, id)
        .await?
        .filter(|a| a.project_id == project)
        .ok_or_else(|| Problem::not_found("Social account was not found."))?)
}

async fn save(
    cx: &ModuleContext,
    opened: &Opened,
    id: Option<Uuid>,
    input: SocialAccountInput,
) -> ApiResult<Json<SocialChange>> {
    let handle = network(&input.network)
        .and_then(|n| handles::parse(n, &input.handle))
        .ok_or_else(|| invalid("Enter a public handle or profile URL for the selected network."))?;
    let competitor = input
        .competitor
        .map(|c| c.trim().to_owned())
        .filter(|c| !c.is_empty());
    if competitor
        .as_deref()
        .is_some_and(|c| c.chars().count() > 100 || c.contains(char::is_control))
    {
        return Err(invalid("Use up to 100 characters for the competitor name.").into());
    }
    let now = cx.now();
    let txn = cx.txn(&opened.scope).await?;
    if let Some(id) = id {
        let mut old = held(&txn, opened.id(), id).await?;
        old.updated_at = now;
        if old.network == input.network && old.handle == handle {
            old.competitor = competitor;
            if old.paused {
                old.paused = false;
                old.error = None;
                jobs::start(cx, &txn, &old).await?;
            }
            store::save(&txn, old).await?;
            txn.commit().await?;
            return Ok(Json(SocialChange { id }));
        }
        old.active = false;
        jobs::stop(cx, &txn, id).await?;
        store::save(&txn, old).await?;
    }
    let account = store::add(
        &txn,
        cx.ids(),
        opened.id(),
        &input.network,
        &handle,
        competitor,
        now,
    )
    .await?
    .ok_or_else(|| {
        Problem::conflict(
            "social_account_limit",
            "This project already tracks the account or the workspace has reached 100 accounts.",
        )
    })?;
    jobs::start(cx, &txn, &account).await?;
    txn.commit().await?;
    Ok(Json(SocialChange { id: account.id }))
}

/// Track a public profile for the project or a named competitor. Starts paid daily reads within the workspace limit.
#[utoipa::path(
    post,
    path = "/v1/projects/{projectId}/site-data/social",
    operation_id = "addSocialAccount",
    params(("projectId" = Uuid, Path, description = "The project.")),
    request_body = SocialAccountInput,
    responses((status = 200, description = "Track a public profile for the project or a named competitor. Starts paid daily reads within the workspace limit.", body = SocialChange))
)]
pub(crate) async fn add_social_account(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(project): Path<Uuid>,
    Body(input): Body<SocialAccountInput>,
) -> ApiResult<Json<SocialChange>> {
    let opened = open(&cx, &caller, project).await?;

    save(&cx, &opened, None, input).await
}

/// Edit a social profile or its competitor. Saving reactivates a paused account. A different handle has its own history.
#[utoipa::path(
    post,
    path = "/v1/projects/{projectId}/site-data/social/{profileId}",
    operation_id = "updateSocialAccount",
    params(("projectId" = Uuid, Path, description = "The project."), ("profileId" = Uuid, Path, description = "The account.")),
    request_body = SocialAccountInput,
    responses((status = 200, description = "Edit a social profile or its competitor. Saving reactivates a paused account. A different handle has its own history.", body = SocialChange))
)]
pub(crate) async fn update_social_account(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((project, id)): Path<(Uuid, Uuid)>,
    Body(input): Body<SocialAccountInput>,
) -> ApiResult<Json<SocialChange>> {
    let opened = open(&cx, &caller, project).await?;

    save(&cx, &opened, Some(id), input).await
}

/// Stop reading a social account and hide it in reports. Adding it again restores its history.
#[utoipa::path(
    post,
    path = "/v1/projects/{projectId}/site-data/social/{profileId}/remove",
    operation_id = "removeSocialAccount",
    params(("projectId" = Uuid, Path, description = "The project."), ("profileId" = Uuid, Path, description = "The account.")),
    responses((status = 200, description = "Stop reading a social account and hide it in reports. Adding it again restores its history.", body = SocialChange))
)]
pub(crate) async fn remove_social_account(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((project, id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<SocialChange>> {
    let opened = open(&cx, &caller, project).await?;

    let txn = cx.txn(&opened.scope).await?;
    let mut account = held(&txn, project, id).await?;
    account.active = false;
    account.updated_at = cx.now();
    store::save(&txn, account).await?;
    jobs::stop(&cx, &txn, id).await?;
    txn.commit().await?;
    Ok(Json(SocialChange { id }))
}

/// Request new public figures for this account, at most once an hour and within the daily spending limit.
#[utoipa::path(
    post,
    path = "/v1/projects/{projectId}/site-data/social/{profileId}/refresh",
    operation_id = "refreshSocialAccount",
    params(("projectId" = Uuid, Path, description = "The project."), ("profileId" = Uuid, Path, description = "The account.")),
    responses((status = 200, description = "Request new public figures for this account, at most once an hour and within the daily spending limit.", body = SocialChange))
)]
pub(crate) async fn refresh_social_account(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((project, id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<SocialChange>> {
    let opened = open(&cx, &caller, project).await?;

    if cx
        .connected_as::<dyn SocialSource>(&opened.scope, &SOURCE, None)
        .await
        .is_err()
    {
        return Err(
            Problem::conflict("no_account", "Connect a social data provider first.").into(),
        );
    }
    let txn = cx.txn(&opened.scope).await?;
    let account = held(&txn, project, id).await?;
    if account.paused || store::daily_cents(&txn).await? == 0 {
        return Err(Problem::conflict(
            "social_paused",
            "Check the handle and daily limit before refreshing.",
        )
        .into());
    }
    if account
        .last_attempt
        .is_some_and(|at| cx.now() - at < Duration::HOUR)
    {
        return Err(Problem::conflict(
            "social_cooldown",
            "Wait one hour after the last read before refreshing.",
        )
        .into());
    }
    jobs::refresh(&cx, &txn, id).await?;
    txn.commit().await?;
    Ok(Json(SocialChange { id }))
}

/// Find candidate social profiles on a public website without starting tracking.
#[utoipa::path(
    post,
    path = "/v1/projects/{projectId}/site-data/social/discover",
    operation_id = "discoverSocialAccounts",
    params(("projectId" = Uuid, Path, description = "The project.")),
    request_body = SocialDiscoveryInput,
    responses((status = 200, description = "Find candidate social profiles on a public website without starting tracking.", body = SocialDiscovery))
)]
pub(crate) async fn discover_social_accounts(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(project): Path<Uuid>,
    Body(input): Body<SocialDiscoveryInput>,
) -> ApiResult<Json<SocialDiscovery>> {
    let opened = open(&cx, &caller, project).await?;

    let raw = input.website.trim();
    let bad = || invalid("Enter the address of a public website.");
    if raw.is_empty() || raw.len() > 2048 || raw.contains(char::is_whitespace) {
        return Err(bad().into());
    }
    let url = if raw.contains("://") {
        Url::parse(raw)
    } else {
        Url::parse(&format!("https://{raw}"))
    }
    .map_err(|_| bad())?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
        || !url.has_host()
    {
        return Err(bad().into());
    }
    let request = HttpRequest::get(url).options(CallOptions {
        web_ports_only: true,
        redirects: Redirects::Follow(4),
        timeout_ms: 10_000,
        max_bytes: 2_000_000,
        workspace: Some(opened.scope.workspace()),
        ..CallOptions::default()
    });
    let answer = cx.outbound().send(request).await.map_err(|_| bad())?;
    if !(200..300).contains(&answer.status) {
        return Err(bad().into());
    }
    let links = handles::discover(&String::from_utf8_lossy(&answer.body.0))
        .into_iter()
        .map(|(n, handle)| SocialLink {
            url: n.url(&handle),
            network: n.as_str().to_owned(),
            handle,
        })
        .collect();
    Ok(Json(SocialDiscovery { links }))
}

/// Set the workspace daily spending limit for public profile reads in US cents. Zero pauses collection.
#[utoipa::path(
    post,
    path = "/v1/projects/{projectId}/site-data/social/budget",
    operation_id = "setSocialBudget",
    params(("projectId" = Uuid, Path, description = "The project.")),
    request_body = SocialBudgetInput,
    responses((status = 200, description = "Set the workspace daily spending limit for public profile reads in US cents. Zero pauses collection.", body = SocialBudget))
)]
pub(crate) async fn set_social_budget(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(project): Path<Uuid>,
    Body(input): Body<SocialBudgetInput>,
) -> ApiResult<Json<SocialBudget>> {
    let opened = open(&cx, &caller, project).await?;

    if !matches!(caller.kind(), CallerKind::Account | CallerKind::LocalOwner) {
        return Err(Problem::new(
            403,
            "owner_required",
            "An owner must set the daily limit in person.",
        )
        .into());
    }
    if input.daily_cents > 10_000 {
        return Err(invalid("Choose a daily limit from 0 to 10000 cents.").into());
    }
    let txn = cx.txn(&opened.scope).await?;
    let previous = store::daily_cents(&txn).await?;
    store::set_daily_cents(&txn, cx.ids(), cx.now(), input.daily_cents).await?;
    if previous == 0 && input.daily_cents > 0 {
        jobs::resume(&cx, &txn).await?;
    }
    txn.commit().await?;
    Ok(Json(SocialBudget {
        daily_limit_micros: input.daily_cents * 10_000,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct SocialQueue {
    queued: u32,
}

/// Read project accounts that have not had an attempt today
#[utoipa::path(
    post,
    path = "/v1/projects/{projectId}/site-data/social/refresh-due",
    operation_id = "refreshDueSocialAccounts",
    params(("projectId" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "The number queued within the daily schedule.", body = SocialQueue))
)]
pub(crate) async fn refresh_due_social_accounts(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(project): Path<Uuid>,
) -> ApiResult<Json<SocialQueue>> {
    let opened = open(&cx, &caller, project).await?;
    if cx
        .connected_as::<dyn SocialSource>(&opened.scope, &SOURCE, None)
        .await
        .is_err()
    {
        return Err(
            Problem::conflict("no_account", "Connect a social data provider first.").into(),
        );
    }
    let txn = cx.txn(&opened.scope).await?;
    let budget = store::allowance(&txn, cx.now().date()).await?;
    if budget.halted || budget.reserved >= i64::from(budget.cents) * 10_000 {
        return Err(Problem::conflict(
            "social_paused",
            "Check the provider and daily limit before refreshing.",
        )
        .into());
    }
    let queued = jobs::due(&cx, &txn, project).await?;
    txn.commit().await?;
    Ok(Json(SocialQueue { queued }))
}

pub(crate) fn tool(
    name: &'static str,
    description: &'static str,
    read: bool,
    removal: bool,
) -> ToolNote {
    let hints = if read {
        ToolHints::reads()
    } else {
        ToolHints::writes().destructive(removal).idempotent(false)
    };
    ToolNote::new(ToolName::from_static(name))
        .description(description)
        .hints(hints)
}
