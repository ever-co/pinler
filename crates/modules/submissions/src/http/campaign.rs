// SPDX-License-Identifier: Apache-2.0
//! The campaign of a product: the person picks a goal, a size and a pace, Pinler proposes targets from the ranking,
//! the person approves or drops them, and the approved ones come due as the pace allows. Nothing is prepared or sent
//! here.

use std::collections::HashMap;

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_db::TenantTxn;
use ever_pinler_http::{ApiError, ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::decision::Decision;
use ever_pinler_plugin_api::tool::{Member, ToolBody, ToolHints, ToolNote};
use ever_pinler_projects_api::ProjectId;
use sea_orm::ActiveValue::Set;
use sea_orm::sea_query::{Expr, ExprTrait as _, OnConflict};
use sea_orm::{
    ActiveEnum as _, ColumnTrait as _, DbErr, EntityTrait as _, QueryFilter as _, QueryOrder as _,
    QuerySelect as _,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use time::{Duration, OffsetDateTime};
use utoipa::ToSchema;
use utoipa::openapi::schema::SchemaType;
use utoipa::openapi::{Object, ObjectBuilder, Type};
use uuid::Uuid;

use super::entries::conflict;
use super::ranking::{OpenEntryView, Reading, entries_of, open_entries, reading};
use super::{Opened, open};
use crate::campaigns::{DEFAULT_SIZE, NO_CAMPAIGN, Next, due_step, pace_days, plan, remaining};
use crate::catalogue::{destinations, playbook};
use crate::operators::Operators;
use crate::ranking::rank;
use crate::tables::kinds::{Goal, Pace, State as EntryState, TargetState};
use crate::tables::{campaign, entry, event, target};
use crate::views::{DestinationSummaryView, words};

/// The ways a campaign changes, all of them only on the person's word.
fn changes() -> ToolHints {
    ToolHints::writes()
        .destructive(false)
        .idempotent(true)
        .open_world(false)
}

pub(crate) fn get_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_submission_campaign"))
        .description("Read the product's campaign: its goal, size and pace, every target with its state, and the entries due now. A due target says what it needs next: prepare (prepare_submission), approve (show the entry, then approve_submission) or send. The campaign is null until save_submission_campaign creates it.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn save_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("save_submission_campaign"))
        .description("Create or replace the campaign. Saving proposes destinations from the top of the goal ranking until the list reaches its size; approved and dropped targets keep their state. The pace caps how many entries come due in each window. Nothing is prepared or sent.")
        .hints(changes())
        .rename(Member::path("id"), "projectId")
        .differs("goal", "The default of fit stands in the schema now; without goal the campaign ranks by fit as before.")
        .differs("size", "The default of 25 stands in the schema now; without size the campaign aims at 25 targets as before.")
        .differs("paused", "The default of false stands in the schema now; without paused the campaign runs as before.")
}

pub(crate) fn decide_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("decide_campaign_target"))
        .description("Approve or drop one campaign target, as the person decided. A destination outside the list joins it at the end. Approving a target makes it due under the pace; its entry still needs its own approval before anything is sent. A program with a key is always refused: the person then decides in Pinler.")
        .hints(changes())
        .rename(Member::path("id"), "projectId")
        .a_person_decides(
            Decision::new("Records your decision on this destination of the submission plan. An entry still needs its own approval before it is sent.")
                .read_by(ToolName::from_static("get_destination"))
                .shows("Destination", "name")
                .shows("Decision", "input.decision"),
        )
}

pub(crate) fn approve_all_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("approve_campaign_targets"))
        .description("Approve every proposed target of the campaign at once, after the person agreed to the whole list. A program with a key is always refused: the person then approves them in Pinler.")
        .hints(changes())
        .rename(Member::path("id"), "projectId")
        .body(ToolBody::EmptyObject)
        .a_person_decides(
            Decision::new("Approves every proposed destination of the submission plan. Each entry still needs its own approval before it is sent.")
                .read_by(ToolName::from_static("get_submission_campaign"))
                .shows("Destinations", "targets[state=proposed].destination.name"),
        )
}

fn goal_asked() -> Object {
    let word = ObjectBuilder::new().schema_type(Type::String);
    let word = word
        .enum_values(Some(Goal::WORDS))
        .default(Some(json!("fit")));
    let description = "Ranking that orders the targets, as in recommendDestinations.";
    word.description(Some(description)).build()
}

fn goals() -> Object {
    words(&Goal::WORDS)
}

fn paces() -> Object {
    words(&["day", "week"])
}

fn pace_asked() -> Object {
    let word = ObjectBuilder::new().schema_type(Type::String);
    let word = word.enum_values(Some(["day", "week"]));
    let description = "The window, the last 24 hours or the last 7 days.";
    word.description(Some(description)).build()
}

fn decisions() -> Object {
    words(&["approve", "drop"])
}

fn target_states() -> Object {
    words(&["proposed", "approved", "dropped"])
}

/// What an approved target needs next, or null once its entry is on its way or closed.
fn next_steps() -> Object {
    let word = ObjectBuilder::new().schema_type(SchemaType::from_iter([Type::String, Type::Null]));
    let all = Next::WORDS.map(|word| json!(word));
    let all = all.into_iter().chain([serde_json::Value::Null]);
    let description =
        "What the approved target needs next, null once its entry is on its way or closed.";
    word.enum_values(Some(all))
        .description(Some(description))
        .build()
}

/// The campaign to save.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = SubmissionCampaignInput)]
pub(crate) struct CampaignInput {
    #[schema(schema_with = goal_asked)]
    goal: Option<String>,
    /// Targets the campaign aims at, approved ones included. Saving proposes destinations until the list reaches it.
    #[schema(nullable = false, minimum = 1, maximum = 200, default = 25)]
    size: Option<i32>,
    /// Entries that may go out in each window.
    #[schema(minimum = 1, maximum = 100)]
    pace_count: i32,
    #[schema(schema_with = pace_asked)]
    pace_per: String,
    /// A paused campaign keeps its targets and has nothing due.
    #[schema(nullable = false, default = false)]
    paused: Option<bool>,
}

/// The person's decision on one destination.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = CampaignTargetInput)]
pub(crate) struct DecisionInput {
    /// Destination id from search_destinations or recommend_destinations, such as github:owner/repo.
    #[schema(pattern = "^(github|registry|directory|platform):[a-z0-9][a-z0-9._/-]{0,158}$")]
    destination_id: String,
    #[schema(schema_with = decisions)]
    decision: String,
}

/// The settings of a campaign.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = SubmissionCampaignSettings)]
pub(crate) struct SettingsView {
    #[schema(schema_with = goals)]
    goal: String,
    size: i32,
    pace_count: i32,
    #[schema(schema_with = paces)]
    pace_per: String,
    paused: bool,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    created_at: OffsetDateTime,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    updated_at: OffsetDateTime,
}

/// How many entries the pace lets go out in its window.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = CampaignPace)]
pub(crate) struct PaceView {
    count: i32,
    #[schema(schema_with = paces)]
    per: String,
    /// Entries sent for the product in the window.
    sent: u64,
    remaining: u64,
}

/// One destination the campaign aims at.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = CampaignTarget)]
pub(crate) struct TargetView {
    destination_id: String,
    /// Null when the catalog no longer has the destination.
    #[schema(required = true)]
    destination: Option<DestinationSummaryView>,
    #[schema(schema_with = target_states)]
    state: String,
    /// Place in the goal's ranking when the campaign was last saved.
    position: i32,
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime, required = true)]
    decided_at: Option<OffsetDateTime>,
    /// The destination's newest entry for the product.
    #[schema(required = true)]
    submission: Option<OpenEntryView>,
    #[schema(schema_with = next_steps, required = true)]
    next: Option<String>,
}

/// The campaign, its targets in ranking order, the pace and the targets due now.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = SubmissionCampaign)]
pub(crate) struct CampaignView {
    #[schema(required = true)]
    campaign: Option<SettingsView>,
    targets: Vec<TargetView>,
    #[schema(required = true)]
    pace: Option<PaceView>,
    due: Vec<TargetView>,
}

impl CampaignView {
    const NONE: Self = Self {
        campaign: None,
        targets: Vec::new(),
        pace: None,
        due: Vec::new(),
    };
}

/// The old refusals of a word outside its list.
const GOALS: &str = "goal must be one of the following values: fit, authority, reach";
const PACES: &str = "pacePer must be one of the following values: day, week";
const DECISIONS: &str = "decision must be one of the following values: approve, drop";

fn no_campaign() -> Problem {
    Problem::not_found(NO_CAMPAIGN)
}

async fn campaign_of(
    txn: &TenantTxn,
    project: ProjectId,
) -> Result<Option<campaign::Model>, DbErr> {
    campaign::Entity::find_by_id(project.uuid())
        .one(txn.conn())
        .await
}

/// The newest entry of each destination, which tells where its target stands.
async fn progress_of(
    txn: &TenantTxn,
    project: ProjectId,
) -> Result<HashMap<String, (Uuid, EntryState)>, DbErr> {
    let rows: Vec<(String, Uuid, EntryState)> = entry::Entity::find()
        .select_only()
        .column(entry::Column::DestinationId)
        .column(entry::Column::Id)
        .column(entry::Column::State)
        .filter(entry::Column::ProjectId.eq(project.uuid()))
        .order_by_asc(entry::Column::CreatedAt)
        .order_by_asc(entry::Column::Id)
        .into_tuple()
        .all(txn.conn())
        .await?;
    let newest = rows
        .into_iter()
        .map(|(destination, id, state)| (destination, (id, state)));
    Ok(newest.collect())
}

/// How many entries of the product went out since a moment, through the campaign or not.
async fn sent_since(
    txn: &TenantTxn,
    project: ProjectId,
    since: OffsetDateTime,
) -> Result<u64, DbErr> {
    let sent: Vec<Uuid> = event::Entity::find()
        .select_only()
        .column(event::Column::SubmissionId)
        .distinct()
        .filter(event::Column::ProjectId.eq(project.uuid()))
        .filter(event::Column::Kind.eq("sent"))
        .filter(event::Column::CreatedAt.gte(since))
        .into_tuple()
        .all(txn.conn())
        .await?;
    Ok(u64::try_from(sent.len()).unwrap_or(u64::MAX))
}

/// The campaign as the person reads it: its targets in ranking order, what each approved one needs next, and as many
/// due targets as the pace leaves for its window.
async fn view(
    cx: &ModuleContext,
    txn: &TenantTxn,
    project: ProjectId,
    row: campaign::Model,
) -> ApiResult<CampaignView> {
    let catalogue = destinations(cx)?;
    let now = cx.now();
    let rows = target::Entity::find()
        .filter(target::Column::ProjectId.eq(project.uuid()))
        .order_by_asc(target::Column::Position)
        .order_by_asc(target::Column::DestinationId)
        .all(txn.conn())
        .await?;
    let progress = progress_of(txn, project).await?;
    let targets: Vec<TargetView> = rows
        .into_iter()
        .map(|target| {
            let destination = catalogue.get(&target.destination_id);
            let newest = progress.get(&target.destination_id).copied();
            let approved = target.state == TargetState::Approved;
            let next = if approved && destination.is_some() {
                due_step(newest.map(|(_, state)| state))
            } else {
                None
            };
            TargetView {
                destination: destination.map(|found| DestinationSummaryView::of(found, now)),
                state: target.state.to_value(),
                position: target.position,
                decided_at: target.decided_at,
                submission: newest.map(|(id, state)| OpenEntryView::new(id, state)),
                next: next.map(|step| step.word().to_owned()),
                destination_id: target.destination_id,
            }
        })
        .collect();
    let since = now - Duration::days(pace_days(row.pace_per));
    let sent = sent_since(txn, project, since).await?;
    let left = remaining(row.pace_count, sent);
    let due = targets.iter().filter(|target| target.next.is_some());
    let due: Vec<TargetView> = if row.paused {
        Vec::new()
    } else {
        due.take(usize::try_from(left).unwrap_or(usize::MAX))
            .cloned()
            .collect()
    };
    let pace = PaceView {
        count: row.pace_count,
        per: row.pace_per.to_value(),
        sent,
        remaining: left,
    };
    let settings = SettingsView {
        goal: row.goal.to_value(),
        size: row.size,
        pace_count: row.pace_count,
        pace_per: row.pace_per.to_value(),
        paused: row.paused,
        created_at: row.created_at,
        updated_at: row.updated_at,
    };
    Ok(CampaignView {
        campaign: Some(settings),
        targets,
        pace: Some(pace),
        due,
    })
}

/// The project's campaign, or the old refusal when it has none.
pub(crate) async fn existing(txn: &TenantTxn, project: ProjectId) -> ApiResult<campaign::Model> {
    let found = campaign_of(txn, project).await?;
    found.ok_or_else(no_campaign).map_err(ApiError::from)
}

/// Read the product's campaign, its targets and the entries due now
///
/// Returns a null campaign when the product has none. Due entries are approved targets whose entry has not gone out,
/// in ranking order, as many as the pace leaves for its window. Every entry sent for the product in the window counts
/// toward the pace.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/submission-campaign",
    operation_id = "getSubmissionCampaign",
    tag = "Submissions",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "Successful response.", body = CampaignView))
)]
pub(crate) async fn get_submission_campaign(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<CampaignView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let Some(row) = campaign_of(&txn, project).await? else {
        txn.rollback().await?;
        return Ok(Json(CampaignView::NONE));
    };
    let shown = view(&cx, &txn, project, row).await?;
    txn.rollback().await?;
    Ok(Json(shown))
}

/// Writes the campaign's settings, keeping when it was made.
async fn upsert(txn: &TenantTxn, row: campaign::ActiveModel) -> Result<campaign::Model, DbErr> {
    let kept = [
        campaign::Column::Goal,
        campaign::Column::Size,
        campaign::Column::PaceCount,
        campaign::Column::PacePer,
        campaign::Column::Paused,
        campaign::Column::UpdatedAt,
    ];
    let conflict = OnConflict::column(campaign::Column::ProjectId)
        .update_columns(kept)
        .to_owned();
    campaign::Entity::insert(row)
        .on_conflict(conflict)
        .exec_with_returning(txn.conn())
        .await
}

/// Create or replace the product's campaign
///
/// Saving refreshes the proposed targets from the top of the goal's ranking, leaving out destinations with an open
/// entry, ineligible ones and those that take no entries. Approved and dropped targets keep their state and follow the
/// new ranking's order. Nothing is prepared or sent.
#[utoipa::path(
    put,
    path = "/v1/projects/{id}/submission-campaign",
    operation_id = "saveSubmissionCampaign",
    tag = "Submissions",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = CampaignInput,
    responses((status = 200, description = "Successful response.", body = CampaignView))
)]
pub(crate) async fn save_submission_campaign(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<CampaignInput>,
) -> ApiResult<Json<CampaignView>> {
    let goal = Goal::from_word(input.goal.as_deref()).ok_or_else(|| Problem::bad_request(GOALS))?;
    let pace_per = Pace::parse(&input.pace_per).ok_or_else(|| Problem::bad_request(PACES))?;
    let settings = Settings {
        goal,
        size: input.size.unwrap_or(DEFAULT_SIZE),
        pace_count: input.pace_count,
        pace_per,
        paused: input.paused.unwrap_or(false),
    };
    let saved = save(&cx, &caller, id, settings, &[]).await?;
    Ok(Json(saved.shown))
}

/// What a campaign is saved with.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Settings {
    goal: Goal,
    size: i32,
    pace_count: i32,
    pace_per: Pace,
    paused: bool,
}

impl Settings {
    /// The settings of a saved campaign, to save another one like it.
    pub(crate) fn of(row: &campaign::Model) -> Self {
        Self {
            goal: row.goal,
            size: row.size,
            pace_count: row.pace_count,
            pace_per: row.pace_per,
            paused: row.paused,
        }
    }
}

/// What one save left: the campaign as the person reads it, the new proposals and the dropped destinations it took
/// over.
pub(crate) struct Saved {
    pub(crate) shown: CampaignView,
    pub(crate) proposed: usize,
    pub(crate) carried: usize,
}

/// Saves a project's campaign and refreshes its proposed targets from the top of the goal's ranking. A destination of
/// `drops` the project has not decided on joins its targets as dropped, so it is not proposed.
pub(crate) async fn save(
    cx: &ModuleContext,
    caller: &Principal,
    id: Uuid,
    settings: Settings,
    drops: &[String],
) -> ApiResult<Saved> {
    let catalogue = destinations(cx)?;
    let Reading {
        product, standing, ..
    } = reading(cx, caller, id, catalogue.all()).await?;
    let now = cx.now();
    let ranked = rank(catalogue.all(), &product, &standing, settings.goal, now);
    let Opened { txn, project } = open(cx, caller, id).await?;
    let row = campaign::ActiveModel {
        project_id: Set(project.uuid()),
        workspace_id: Set(caller.workspace.id.uuid()),
        goal: Set(settings.goal),
        size: Set(settings.size),
        pace_count: Set(settings.pace_count),
        pace_per: Set(settings.pace_per),
        paused: Set(settings.paused),
        created_at: Set(now),
        updated_at: Set(now),
    };
    let saved = upsert(&txn, row).await?;
    target::Entity::delete_many()
        .filter(target::Column::ProjectId.eq(project.uuid()))
        .filter(target::Column::State.eq(TargetState::Proposed))
        .exec(txn.conn())
        .await?;
    let carried = carry_drops(cx, &txn, caller, project, drops, now).await?;
    let decided: Vec<(String, TargetState)> = target::Entity::find()
        .select_only()
        .column(target::Column::DestinationId)
        .column(target::Column::State)
        .filter(target::Column::ProjectId.eq(project.uuid()))
        .into_tuple()
        .all(txn.conn())
        .await?;
    let room = usize::try_from(settings.size).unwrap_or_default();
    let approved = decided
        .iter()
        .filter(|(_, state)| *state == TargetState::Approved)
        .map(|(destination, _)| destination);
    let used = standing.open.keys().chain(approved).map(String::as_str);
    let operators = Operators::of(catalogue.all(), used);
    let planned = plan(&ranked, &decided, room, operators);
    for (destination, position) in planned.moved {
        target::Entity::update_many()
            .col_expr(target::Column::Position, Expr::value(position))
            .filter(target::Column::ProjectId.eq(project.uuid()))
            .filter(target::Column::DestinationId.eq(destination))
            .exec(txn.conn())
            .await?;
    }
    let proposals =
        planned
            .proposed
            .into_iter()
            .map(|(destination, position)| target::ActiveModel {
                id: Set(cx.ids().next()),
                workspace_id: Set(caller.workspace.id.uuid()),
                project_id: Set(project.uuid()),
                destination_id: Set(destination),
                state: Set(TargetState::Proposed),
                position: Set(position),
                decided_at: Set(None),
                created_at: Set(now),
            });
    let proposals: Vec<target::ActiveModel> = proposals.collect();
    let proposed = proposals.len();
    if !proposals.is_empty() {
        target::Entity::insert_many(proposals)
            .exec_without_returning(txn.conn())
            .await?;
    }
    let shown = view(cx, &txn, project, saved).await?;
    txn.commit().await?;
    Ok(Saved {
        shown,
        proposed,
        carried,
    })
}

/// Adds the dropped destinations of another campaign that the project has not decided on, after its other targets.
/// Returns how many it added.
async fn carry_drops(
    cx: &ModuleContext,
    txn: &TenantTxn,
    caller: &Principal,
    project: ProjectId,
    drops: &[String],
    now: OffsetDateTime,
) -> Result<usize, DbErr> {
    if drops.is_empty() {
        return Ok(0);
    }
    let known: Vec<String> = target::Entity::find()
        .select_only()
        .column(target::Column::DestinationId)
        .filter(target::Column::ProjectId.eq(project.uuid()))
        .into_tuple()
        .all(txn.conn())
        .await?;
    let last: Option<Option<i32>> = target::Entity::find()
        .select_only()
        .column_as(Expr::col(target::Column::Position).max(), "last")
        .filter(target::Column::ProjectId.eq(project.uuid()))
        .into_tuple()
        .one(txn.conn())
        .await?;
    let after = last.flatten().unwrap_or_default();
    let new = drops
        .iter()
        .filter(|destination| !known.contains(destination));
    let rows: Vec<target::ActiveModel> = new
        .zip(after.saturating_add(1)..)
        .map(|(destination, position)| target::ActiveModel {
            id: Set(cx.ids().next()),
            workspace_id: Set(caller.workspace.id.uuid()),
            project_id: Set(project.uuid()),
            destination_id: Set(destination.clone()),
            state: Set(TargetState::Dropped),
            position: Set(position),
            decided_at: Set(Some(now)),
            created_at: Set(now),
        })
        .collect();
    let carried = rows.len();
    if !rows.is_empty() {
        target::Entity::insert_many(rows)
            .exec_without_returning(txn.conn())
            .await?;
    }
    Ok(carried)
}

/// The destinations the person dropped from a project's campaign.
pub(crate) async fn dropped_of(txn: &TenantTxn, project: ProjectId) -> Result<Vec<String>, DbErr> {
    target::Entity::find()
        .select_only()
        .column(target::Column::DestinationId)
        .filter(target::Column::ProjectId.eq(project.uuid()))
        .filter(target::Column::State.eq(TargetState::Dropped))
        .order_by_asc(target::Column::Position)
        .order_by_asc(target::Column::DestinationId)
        .into_tuple()
        .all(txn.conn())
        .await
}

/// The destinations the product is on or goes to: those with an open entry and the approved targets.
async fn used_by(txn: &TenantTxn, project: ProjectId) -> Result<Vec<String>, DbErr> {
    let entries = open_entries(&entries_of(txn, project).await?);
    let approved: Vec<String> = target::Entity::find()
        .select_only()
        .column(target::Column::DestinationId)
        .filter(target::Column::ProjectId.eq(project.uuid()))
        .filter(target::Column::State.eq(TargetState::Approved))
        .into_tuple()
        .all(txn.conn())
        .await?;
    Ok(entries.into_keys().chain(approved).collect())
}

/// Approve or drop one campaign target
///
/// A destination outside the list can be approved or dropped too; it joins the list after the others. Approving a
/// target makes it due under the pace; its entry is still prepared and approved on its own. A third site of one
/// operator is refused.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/submission-campaign/targets",
    operation_id = "decideCampaignTarget",
    tag = "Submissions",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = DecisionInput,
    responses((status = 200, description = "Successful response.", body = CampaignView))
)]
pub(crate) async fn decide_campaign_target(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<DecisionInput>,
) -> ApiResult<Json<CampaignView>> {
    let state = match input.decision.as_str() {
        "approve" => TargetState::Approved,
        "drop" => TargetState::Dropped,
        _ => return Err(Problem::bad_request(DECISIONS).into()),
    };
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let row = existing(&txn, project).await?;
    let catalogue = destinations(&cx)?;
    let chosen = playbook(&catalogue, &input.destination_id)?;
    if state == TargetState::Approved {
        let used = used_by(&txn, project).await?;
        let others = used.iter().filter(|used| **used != chosen.id);
        Operators::of(catalogue.all(), others.map(String::as_str))
            .admit(&chosen)
            .map_err(|taken| conflict(taken.refusal()))?;
    }
    let last = target::Entity::find()
        .filter(target::Column::ProjectId.eq(project.uuid()))
        .order_by_desc(target::Column::Position)
        .one(txn.conn())
        .await?;
    let position = last.map_or(0, |found| found.position).saturating_add(1);
    let now = cx.now();
    let decided = target::ActiveModel {
        id: Set(cx.ids().next()),
        workspace_id: Set(caller.workspace.id.uuid()),
        project_id: Set(project.uuid()),
        destination_id: Set(chosen.id),
        state: Set(state),
        position: Set(position),
        decided_at: Set(Some(now)),
        created_at: Set(now),
    };
    let conflict = OnConflict::columns([target::Column::ProjectId, target::Column::DestinationId])
        .update_columns([target::Column::State, target::Column::DecidedAt])
        .to_owned();
    target::Entity::insert(decided)
        .on_conflict(conflict)
        .exec_without_returning(txn.conn())
        .await?;
    let shown = view(&cx, &txn, project, row).await?;
    txn.commit().await?;
    Ok(Json(shown))
}

/// Approve every proposed target of the campaign
///
/// A proposal that would be the third site of one operator stays proposed.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/submission-campaign/approve-all",
    operation_id = "approveCampaignTargets",
    tag = "Submissions",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "Successful response.", body = CampaignView))
)]
pub(crate) async fn approve_campaign_targets(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<CampaignView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let row = existing(&txn, project).await?;
    let used = used_by(&txn, project).await?;
    let proposed: Vec<String> = target::Entity::find()
        .select_only()
        .column(target::Column::DestinationId)
        .filter(target::Column::ProjectId.eq(project.uuid()))
        .filter(target::Column::State.eq(TargetState::Proposed))
        .order_by_asc(target::Column::Position)
        .into_tuple()
        .all(txn.conn())
        .await?;
    let catalogue = destinations(&cx)?;
    let mut operators = Operators::of(catalogue.all(), used.iter().map(String::as_str));
    // A destination that left the catalog names no operator any more.
    let admitted = proposed.into_iter().filter(|destination| {
        catalogue
            .get(destination)
            .is_none_or(|playbook| operators.admit(playbook).is_ok())
    });
    let admitted: Vec<String> = admitted.collect();
    target::Entity::update_many()
        .col_expr(
            target::Column::State,
            Expr::value(TargetState::Approved.to_value()),
        )
        .col_expr(target::Column::DecidedAt, Expr::value(cx.now()))
        .filter(target::Column::ProjectId.eq(project.uuid()))
        .filter(target::Column::State.eq(TargetState::Proposed))
        .filter(target::Column::DestinationId.is_in(admitted))
        .exec(txn.conn())
        .await?;
    let shown = view(&cx, &txn, project, row).await?;
    txn.commit().await?;
    Ok(Json(shown))
}
