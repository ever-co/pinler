// SPDX-License-Identifier: Apache-2.0
//! Set-up research: started with the model a person chose, read back as a draft.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::moment;
use ever_pinler_core::name::{PartId, ToolName};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_model_api::ModelChat;
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use super::pause::refuse_while_paused;
use super::{Opened, open};
use crate::domain::caps::one_more;
use crate::domain::draft::Draft;
use crate::research::for_run;
use crate::settings::Caps;
use crate::store::calls::{reserve, used_today};
use crate::store::companies::ChosenModel;
use crate::store::setups::{NewRun, latest, start, under_way};
use crate::tables::kinds::{CallKind, SetupState};
use crate::tables::work::setup_run;

/// The longest name of a model.
const LONGEST_MODEL: usize = 200;

/// What a person starts the research with.
#[derive(Debug, Clone, Deserialize, ToSchema, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct SetupInput {
    /// The plugin of the writing model, such as `ever.model.fake`. The person chooses it before anything runs.
    pub(crate) model: String,
    /// A model of that plugin; its own default when empty.
    #[serde(default)]
    pub(crate) model_name: Option<String>,
}

/// A writing model the research can run with.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SetupModelView {
    /// The plugin of the model.
    pub(crate) plugin: String,
    /// Its name for people, as the plugin gives it.
    pub(crate) title: String,
    /// It is on for the workspace and has the account it needs.
    pub(crate) ready: bool,
}

/// A run of set-up research.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SetupView {
    pub(crate) id: Uuid,
    /// `queued`, `running`, `done`, `refused` or `failed`.
    pub(crate) state: String,
    pub(crate) model: String,
    pub(crate) model_name: Option<String>,
    /// The model's own words when it refused, or why the run failed.
    pub(crate) message: Option<String>,
    /// What the research proposes, when it is done. Nothing of it is saved until a person saves it.
    pub(crate) draft: Option<Draft>,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    pub(crate) started_at: OffsetDateTime,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    pub(crate) updated_at: OffsetDateTime,
}

impl From<setup_run::Model> for SetupView {
    fn from(run: setup_run::Model) -> Self {
        let state = match run.state {
            SetupState::Queued => "queued",
            SetupState::Running => "running",
            SetupState::Done => "done",
            SetupState::Refused => "refused",
            SetupState::Failed => "failed",
        };
        Self {
            id: run.id,
            state: state.to_owned(),
            model: run.plugin_id,
            model_name: run.chosen_model,
            message: run.message,
            draft: run
                .draft
                .and_then(|draft| serde_json::from_value(draft).ok()),
            started_at: run.created_at,
            updated_at: run.updated_at,
        }
    }
}

/// Each run is a paid call, and the newer of two drafts would hide the other.
const UNDER_WAY: &str = "A draft of this project is being written already. Wait until it is there.";

pub(crate) fn start_setup_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(false);
    ToolNote::new(ToolName::from_static("start_visibility_setup"))
        .description("Start set-up research with a writing model chosen first. It drafts names, domains, up to 10 competitors, 5 personas and 30 prompts; nothing is saved until a person saves the draft. Counts against a daily cap.")
        .hints(hints.open_world(true))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn get_setup_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_visibility_setup"))
        .description("Read the newest set-up research of a project: where it stands, its draft, or the model's words when it refused.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn setup_models_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_visibility_setup_models"))
        .description("List the writing models set-up research can run with, and which of them are ready: switched on, with the account they need.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

/// List the writing models for set-up research
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/visibility/setup/models",
    operation_id = "listVisibilitySetupModels",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "The models, those that are ready first.", body = Vec<SetupModelView>))
)]
pub(crate) async fn list_visibility_setup_models(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<SetupModelView>>> {
    open(&cx, &caller, id).await?;
    let states = cx
        .plugins::<dyn ModelChat>(&TenantScope::of(&caller))
        .await?;
    let mut models: Vec<SetupModelView> = states
        .into_iter()
        .map(|state| SetupModelView {
            plugin: state.manifest.id.to_string(),
            title: state.manifest.title.clone(),
            ready: state.on && state.configured,
        })
        .collect();
    models.sort_by(|one, other| {
        let ready_first = other.ready.cmp(&one.ready);
        ready_first.then_with(|| one.title.cmp(&other.title))
    });
    Ok(Json(models))
}

/// Start set-up research
///
/// The research runs as a job. Each run is one call to the chosen model and counts against the workspace's daily cap of
/// set-up research; the call over the cap is refused with the time the cap opens again.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/visibility/setup",
    operation_id = "startVisibilitySetup",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = SetupInput,
    responses(
        (status = 202, description = "The research is queued.", body = SetupView),
        (status = 409, description = "The project is paused, or research of it is under way."),
        (status = 429, description = "The daily cap is reached; `opensAt` says when it opens again.")
    )
)]
pub(crate) async fn start_visibility_setup(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<SetupInput>,
) -> ApiResult<(StatusCode, Json<SetupView>)> {
    let (plugin, model_name) = chosen_model(&input.model, input.model_name.as_deref())?;
    let scope = TenantScope::of(&caller);
    let caps: Caps = cx.settings(&scope).await?;
    let opened = open(&cx, &caller, id).await?;
    refuse_while_paused(&opened).await?;
    let Opened { txn, project, .. } = opened;
    let now = cx.now();
    if under_way(&txn, project).await? {
        return Err(Problem::conflict("setup_running", UNDER_WAY).into());
    }
    let used = used_today(&txn, CallKind::Setup, now).await?;
    if let Err(opens) = one_more(used, caps.daily_cap(CallKind::Setup), now) {
        return Err(cap_reached("set-up research", opens).into());
    }
    let call = reserve(
        &txn,
        cx.ids(),
        now,
        project,
        CallKind::Setup,
        plugin.as_str(),
    )
    .await?;
    let run = NewRun {
        project,
        plugin: plugin.as_str().to_owned(),
        model: model_name,
        call,
    };
    let run = start(&txn, cx.ids(), now, run).await?;
    cx.jobs().add(&txn, for_run(run.id)).await?;
    txn.commit().await?;
    Ok((StatusCode::ACCEPTED, Json(run.into())))
}

/// The model a person chose, by its plugin and, when one was written, the exact model.
pub(crate) fn chosen_model(plugin: &str, name: Option<&str>) -> Result<ChosenModel, Problem> {
    let name = name.map(str::trim).filter(|name| !name.is_empty());
    let too_long = name.is_some_and(|name| name.chars().count() > LONGEST_MODEL);
    match PartId::parse(plugin.trim()) {
        Ok(plugin) if !too_long => Ok((plugin, name.map(str::to_owned))),
        _ => Err(Problem::new(
            422,
            "invalid_model",
            "Choose a writing model first.",
        )),
    }
}

/// The refusal of a call over the daily cap of `what`, with the time it opens again.
pub(crate) fn cap_reached(what: &str, opens: OffsetDateTime) -> Problem {
    let at = moment::text(opens).unwrap_or_default();
    let sentence = format!("The daily limit of {what} is reached. It opens again at {at}.");
    Problem::new(429, "daily_cap_reached", sentence).with("opensAt", at)
}

/// Read the newest set-up research
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/visibility/setup",
    operation_id = "getVisibilitySetup",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "The newest run with its draft.", body = SetupView))
)]
pub(crate) async fn get_visibility_setup(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<SetupView>> {
    let Opened { txn, project, .. } = open(&cx, &caller, id).await?;
    let found = latest(&txn, project).await?;
    let run = found
        .ok_or_else(|| Problem::new(404, "setup_not_started", "No set-up research has run yet."))?;
    Ok(Json(run.into()))
}
