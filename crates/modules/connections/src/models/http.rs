// SPDX-License-Identifier: Apache-2.0
//! The operations on models: which one does what, the choice of an owner, and every model that is connected. Reading is
//! for every member and for a key that reads. Choosing is for an owner in person: the choice says who reads the texts of
//! the workspace, so no key and no agent makes it.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_connections_api::models::{
    Choices as Rules, ConnectedModel, ModelAnswer, ModelAsk, ModelName, Work,
};
use ever_pinler_core::access::AccessRule;
use ever_pinler_core::contract::{Call, Nothing};
use ever_pinler_core::name::{PartId, PermissionName, ToolName};
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_events::{AuditEntry, Door};
use ever_pinler_http::{ApiResult, Body, ModuleRouter, OperationPolicy, Query, routes};
use ever_pinler_model_api::{DataPolicy, ModelChat, ModelInfo};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{ToolHints, ToolNote, ToolPolicy};
use ever_pinler_projects_api::{ProjectId, Projects};
use futures_util::future::join_all;
use time::Duration;
use uuid::Uuid;

use super::choices::{checked, keep_the_rules};
use super::table::{self, Model, Prices};
use super::views::{
    Choices, ChoicesInput, ChosenBy, GoesTo, InUse, Line, ModelList, NotListed, Offered, Price,
    PriceLine, ProjectQuery,
};
use super::{Working, working};
use crate::MODELS_CHANGED;

/// Which model does what.
pub(crate) const PERMISSION: PermissionName = PermissionName::from_static("connections.models");
/// What a visitor without an account reads: "Sign up to choose a model."
const FOR_ACCOUNTS: &str = "choose a model";
const NOT_IN_DEMO: &str =
    "The demo keeps its models. Open your own workspace to choose which model does what.";
/// It stands word for word in contracts/tools/exemptions.json.
const IN_PERSON: &str = "An owner decides in person which model reads the texts of the workspace. An agent reads the choice with get_model_choices.";
/// How long the services have to list their models.
const LISTING: Duration = Duration::seconds(10);

/// The operations.
pub(crate) fn router(
    router: ModuleRouter<ModuleContext>,
    reads: &AccessRule,
) -> ModuleRouter<ModuleContext> {
    let chooses = AccessRule::owners()
        .needs(PERMISSION)
        .account_to(FOR_ACCOUNTS)
        .not_in_demo(NOT_IN_DEMO)
        .browser_too();
    router
        .route(
            routes!(read_model_choices),
            OperationPolicy::new(reads.clone(), choices_tool()),
        )
        .route(
            routes!(save_model_choices),
            OperationPolicy::new(chooses, ToolPolicy::exempt(IN_PERSON)),
        )
        .route(
            routes!(list_models),
            OperationPolicy::new(reads.clone(), models_tool()),
        )
}

fn choices_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_model_choices"))
        .description("Read which model does which kind of work in the workspace or in one project: Ever SI, assistants, writing, and sorting with short answers. Each line says what an owner chose, which model is asked now and what it costs, with the list of models that may be used.")
        .hints(ToolHints::reads())
}

fn models_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_models"))
        .description("List every model the workspace connected, with where its text goes, what it costs and whether the workspace may use it. A price nobody said is null.")
        .hints(ToolHints::reads().open_world(true))
}

/// What an operation about one choice needs.
struct Asked {
    scope: TenantScope,
    call: Call,
    project: Option<ProjectId>,
}

impl Asked {
    /// A project of another workspace is not found, as one that does not exist.
    async fn of(cx: &ModuleContext, caller: &Principal, project: Option<Uuid>) -> ApiResult<Self> {
        let (scope, call) = (TenantScope::of(caller), cx.call(&caller.workspace));
        let project = project.map(ProjectId);
        if let Some(project) = project {
            let projects = cx.service::<dyn Projects>(&scope).await?;
            projects.find(&call, project).await??;
        }
        Ok(Self {
            scope,
            call,
            project,
        })
    }
}

/// Read which model does what
///
/// One line for each kind of work: what an owner chose, and the model that is asked now.
#[utoipa::path(
    get,
    path = "/v1/models/choices",
    operation_id = "readModelChoices",
    params(ProjectQuery),
    responses((status = 200, description = "The choice.", body = Choices))
)]
pub(crate) async fn read_model_choices(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Query(query): Query<ProjectQuery>,
) -> ApiResult<Json<Choices>> {
    let asked = Asked::of(&cx, &caller, query.project).await?;
    let txn = cx.txn(&asked.scope).await?;
    let (workspace, project) = table::rows(&txn, asked.project).await?;
    txn.rollback().await?;
    let connected = connected(&cx, &asked).await?;
    Ok(Json(choices_view(&asked, workspace, project, &connected)))
}

/// Choose which model does what
///
/// Takes the place of the whole choice of the workspace, or of the lines of one project. A model that is not connected or
/// not on the list is refused, and with the switch on also one that costs something or whose price nobody knows.
#[utoipa::path(
    put,
    path = "/v1/models/choices",
    operation_id = "saveModelChoices",
    params(ProjectQuery),
    request_body = ChoicesInput,
    responses((status = 200, description = "The choice as it is now.", body = Choices))
)]
pub(crate) async fn save_model_choices(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Query(query): Query<ProjectQuery>,
    Body(input): Body<ChoicesInput>,
) -> ApiResult<Json<Choices>> {
    let asked = Asked::of(&cx, &caller, query.project).await?;
    let installed = cx.plugins::<dyn ModelChat>(&asked.scope).await;
    let installed = installed.unwrap_or_default();
    let known: Vec<PartId> = installed
        .iter()
        .map(|state| state.manifest.id.clone())
        .collect();
    let connected = connected(&cx, &asked).await?;
    let now = cx.now();
    let txn = cx.txn(&asked.scope).await?;
    let (mut workspace, mut project) = table::rows(&txn, asked.project).await?;
    let none = Prices::default();
    let before = workspace.as_ref().map_or(&none, |row| &row.prices);
    let checked = checked(input, asked.project.is_some(), &known, before, now.date())?;
    let row = Model {
        workspace_id: asked.scope.workspace().uuid(),
        id: match asked.project {
            Some(project) => project.0,
            None => asked.scope.workspace().uuid(),
        },
        lines: checked.lines,
        allowed: checked.allowed,
        only_free: checked.only_free,
        prices: checked.prices,
        changed_at: now,
        changed_by: caller.person().map(|person| person.id.0),
    };
    let saved = match asked.project {
        Some(_) => project.insert(row),
        None => workspace.insert(row),
    }
    .clone();
    let rules = table::together(workspace.as_ref(), project.as_ref());
    keep_the_rules(&saved.lines, &rules, &connected)?;
    cx.audit()
        .write(&txn, audit(&caller, &asked, &saved))
        .await?;
    table::save(&txn, saved).await?;
    txn.commit().await?;
    Ok(Json(choices_view(&asked, workspace, project, &connected)))
}

fn audit(caller: &Principal, asked: &Asked, saved: &Model) -> AuditEntry {
    let lines: Vec<String> = saved
        .lines
        .0
        .iter()
        .flat_map(|(work, line)| {
            let named = [("", &line.first), (", second", &line.second)];
            named.into_iter().filter_map(move |(which, model)| {
                let model = model.as_ref()?;
                let name = model.model.as_deref().unwrap_or("its own choice");
                Some(format!("{}{which}: {} {name}", work.title(), model.plugin))
            })
        })
        .collect();
    let allowed = saved.allowed.as_ref().map(|allowed| allowed.0.len());
    let entry = AuditEntry::by_caller(MODELS_CHANGED, caller, Door::Api)
        .detail("lines", lines)
        .detail("allowed", allowed)
        .detail("onlyFree", saved.only_free);
    match asked.project {
        Some(project) => entry.about(project.0),
        None => entry,
    }
}

async fn connected(cx: &ModuleContext, asked: &Asked) -> ApiResult<Vec<ConnectedModel>> {
    let working = working(cx, &asked.scope, &asked.call).await?;
    Ok(working.iter().map(Working::connected).collect())
}

fn choices_view(
    asked: &Asked,
    workspace: Option<Model>,
    project: Option<Model>,
    connected: &[ConnectedModel],
) -> Choices {
    let rules = table::together(workspace.as_ref(), project.as_ref());
    let here = match asked.project {
        Some(_) => &rules.project,
        None => &rules.workspace,
    };
    let lines = Work::ALL.map(|work| {
        let chosen = here.get(&work).cloned().unwrap_or_default();
        let ask = ModelAsk {
            project: asked.project,
            ..ModelAsk::new(work)
        };
        let line = Line {
            work: work.into(),
            first: chosen.first.map(Into::into),
            second: chosen.second.map(Into::into),
            uses: None,
            then_uses: None,
            chosen_by: None,
            refused: None,
        };
        match rules.choose(&ask, connected) {
            Ok(ModelAnswer {
                first,
                second,
                chosen_by,
            }) => Line {
                uses: Some(InUse::from(first)),
                then_uses: second.map(InUse::from),
                chosen_by: Some(ChosenBy::from(chosen_by)),
                ..line
            },
            Err(why) => Line {
                refused: Some(why.message),
                ..line
            },
        }
    });
    let prices = workspace.as_ref().map(|row| row.prices.0.clone());
    let row = match asked.project {
        Some(_) => project,
        None => workspace,
    };
    Choices {
        project: asked.project.map(|project| project.0),
        lines: lines.into(),
        allowed: rules
            .allowed
            .map(|list| list.into_iter().map(Into::into).collect()),
        only_free: rules.only_free,
        prices: prices
            .unwrap_or_default()
            .into_iter()
            .map(|line| PriceLine {
                model: line.name.into(),
                price: line.price.into(),
            })
            .collect(),
        changed_at: row.map(|row| row.changed_at),
    }
}

/// List the connected models
///
/// The services are asked now, each for at most ten seconds. No text is sent to one.
#[utoipa::path(
    get,
    path = "/v1/models",
    operation_id = "listModels",
    responses((status = 200, description = "Every model that is connected.", body = ModelList))
)]
pub(crate) async fn list_models(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
) -> ApiResult<Json<ModelList>> {
    let asked = Asked::of(&cx, &caller, None).await?;
    let txn = cx.txn(&asked.scope).await?;
    let rules = table::choices(&txn, None).await?;
    // The services may take their time, so no connection waits with us.
    txn.rollback().await?;
    let working = working(&cx, &asked.scope, &asked.call).await?;
    let mut call = asked.call.clone();
    call.deadline = cx.now() + LISTING;
    let listed = working
        .iter()
        .map(|one| one.found.contract.models(&call, Nothing {}));
    let listed = join_all(listed).await;
    let connected: Vec<ConnectedModel> = working.iter().map(Working::connected).collect();
    let mut list = ModelList {
        models: Vec::new(),
        not_listed: Vec::new(),
    };
    for (one, listed) in working.iter().zip(listed) {
        let own = one
            .says
            .as_ref()
            .and_then(|says| says.default_model.clone());
        list.models
            .push(offered(one, None, own, None, &rules, &connected));
        let Ok(listed) = listed else {
            list.not_listed.push(NotListed {
                plugin: one.found.part.to_string(),
                title: one.title.clone(),
            });
            continue;
        };
        for ModelInfo {
            id,
            name,
            context_tokens,
        } in listed
        {
            let row = offered(one, Some(id), name, context_tokens, &rules, &connected);
            list.models.push(row);
        }
    }
    Ok(Json(list))
}

fn offered(
    one: &Working,
    model: Option<String>,
    name: Option<String>,
    context_tokens: Option<u64>,
    rules: &Rules,
    connected: &[ConnectedModel],
) -> Offered {
    let model = ModelName {
        plugin: one.found.part.clone(),
        model,
    };
    let data = one.says.as_ref().map(|says| &says.data);
    let service = match data {
        Some(DataPolicy::Outside { provider }) => Some(provider.clone()),
        _ => None,
    };
    let refused = rules.may_be_used(&model, connected).err();
    Offered {
        title: one.title.clone(),
        name,
        context_tokens,
        goes_to: data.map(GoesTo::from),
        service,
        price: rules.price(&model, connected).map(Price::from),
        refused: refused.map(|why: Problem| why.message),
        model: model.into(),
    }
}
