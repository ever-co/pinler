// SPDX-License-Identifier: Apache-2.0
//! The operations of the module, by group: their addresses, who may call them, and the tools agents get of them.
//!
//! Every operation works on one project, under `/v1/projects/{projectId}/site-data`. Reading is for every member and
//! for an integration key that reads; the list of everything an account can read is for people who edit; connecting, disconnecting and importing are for owners with an account, never in
//! the demo; saving brand terms is for owners with an account. A page of the web app calls each of them. No
//! transaction stays open while a source answers.

#[cfg(test)]
mod account_tests;
mod brand;
mod connections;
mod index;
#[cfg(test)]
mod index_tests;
mod movers;
mod opportunities;
#[cfg(test)]
mod opportunity_tests;
mod search;
#[cfg(test)]
mod search_tests;
mod send;
#[cfg(test)]
mod send_tests;
pub(crate) mod service;
#[cfg(test)]
mod service_tests;
#[cfg(test)]
mod social_collection;
#[cfg(test)]
mod social_tests;
mod sources;
mod status;
#[cfg(test)]
mod tests;
mod views;
#[cfg(test)]
mod visit_tests;
mod visits;

use ever_pinler_connections_api::{ConnectKind, ConnectLinkAsk, Connections};
use ever_pinler_core::access::{AccessRule, PermissionDecl};
use ever_pinler_core::contract::Call;
use ever_pinler_core::name::{PermissionName, PluginId};
use ever_pinler_core::principal::{Principal, Role};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::{ApiError, ApiResult, ModuleRouter, OperationPolicy, routes};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::ToolPolicy;
use ever_pinler_projects_api::{Project, ProjectId, Projects};
use ever_pinler_workspaces_api::KeyScope;
use uuid::Uuid;

use crate::reach::Unreachable;
use crate::social::api as social;
use views::ConnectLinkView;

/// What a visitor without an account reads: "Sign up to connect your own data."
const FOR_ACCOUNTS: &str = "connect your own data";
/// What a visitor without an account reads: "Sign up to save the brand terms of a project."
const FOR_TERMS: &str = "save the brand terms of a project";
/// What a visitor is asked to sign up for before rows go to research or the content plan.
const FOR_SENDING: &str = "send rows to research or the content plan";
/// What a visitor is asked to sign up for before pages are checked in the index.
const FOR_INSPECTIONS: &str = "check pages in the index";
/// The demo keeps no account, as in the old app.
const DEMO_NO_ACCOUNTS: &str = "The demo cannot store provider keys or connect accounts. Open your own workspace to connect a provider.";
/// Seeing every property an account can read. The list names all its sites, also those of other customers, so nobody
/// who only reads gets it.
const PROPERTIES: PermissionName = PermissionName::from_static("site-data.properties");
/// It stands word for word in contracts/tools/exemptions.json.
const PROPERTIES_IN_PERSON: &str = "The list names every site of the connected account, so a person chooses the property in the app. An agent reads the property in use with get_site_data_status.";
/// The page of the platform where a person enters the account of a plugin.
const ACCOUNT_FORM: &str = "/settings/modules#plugin-";

pub(crate) fn permissions() -> Vec<PermissionDecl> {
    vec![PermissionDecl {
        name: PROPERTIES,
        title: "See every property a connected account can read".to_owned(),
        roles: vec![Role::Editor, Role::Owner],
    }]
}

fn social_routes(reads: &AccessRule, changes: &AccessRule) -> ModuleRouter<ModuleContext> {
    let manage = changes.clone().integration(KeyScope::Research.name());
    ModuleRouter::new()
        .route(
            routes!(social::get_social_report),
            OperationPolicy::new(
                reads.clone(),
                social::tool(
                    "get_social_report",
                    "Read the social accounts, daily followers, post activity, latest post metrics and brand comparisons for a project. Filter by network or account and rank posts by engagement or views.",
                    true,
                    false,
                ),
            ),
        )
        .route(
            routes!(social::add_social_account),
            OperationPolicy::new(
                manage.clone(),
                social::tool(
                    "add_social_account",
                    "Track a public profile for the project or a named competitor. Starts paid daily reads within the workspace limit.",
                    false,
                    false,
                ),
            ),
        )
        .route(
            routes!(social::update_social_account),
            OperationPolicy::new(
                manage.clone(),
                social::tool(
                    "update_social_account",
                    "Edit a social profile or its competitor. Saving reactivates a paused account. A different handle has its own history.",
                    false,
                    false,
                ),
            ),
        )
        .route(
            routes!(social::remove_social_account),
            OperationPolicy::new(
                manage.clone(),
                social::tool(
                    "remove_social_account",
                    "Stop reading a social account and hide it in reports. Adding it again restores its history.",
                    false,
                    true,
                ),
            ),
        )
        .route(
            routes!(social::refresh_social_account),
            OperationPolicy::new(
                manage.clone(),
                social::tool(
                    "refresh_social_account",
                    "Request new public figures for this account, at most once an hour and within the daily spending limit.",
                    false,
                    false,
                ),
            ),
        )
        .route(
            routes!(social::discover_social_accounts),
            OperationPolicy::new(
                manage,
                social::tool(
                    "discover_social_accounts",
                    "Find candidate social profiles on a public website without starting tracking.",
                    true,
                    false,
                ),
            ),
        )
        .route(
            routes!(social::refresh_due_social_accounts),
            OperationPolicy::new(
                changes.clone(),
                social::tool(
                    "refresh_due_social_accounts",
                    "Queue a paid read for each active account in this project with no attempt today, within the daily limit.",
                    false,
                    false,
                ),
            ),
        )
        .route(
            routes!(social::set_social_budget),
            OperationPolicy::new(
                changes.clone(),
                ToolPolicy::exempt(
                    "Only a workspace owner in the app can set the daily spending limit for social accounts. Agents can read it with get_social_report.",
                ),
            ),
        )
}

pub(crate) fn router() -> ModuleRouter<ModuleContext> {
    let reads = AccessRule::signed_in()
        .integration(KeyScope::Read.name())
        .browser_too();
    let lists = AccessRule::signed_in().needs(PROPERTIES).browser_too();
    let changes = AccessRule::owners()
        .account_to(FOR_ACCOUNTS)
        .not_in_demo(DEMO_NO_ACCOUNTS)
        .browser_too();
    let terms = AccessRule::owners().account_to(FOR_TERMS).browser_too();
    let inspects = AccessRule::signed_in()
        .integration(KeyScope::Research.name())
        .account_to(FOR_INSPECTIONS)
        .browser_too();
    let sends = AccessRule::signed_in()
        .integration(KeyScope::Research.name())
        .account_to(FOR_SENDING)
        .browser_too();
    social_routes(&reads, &changes)
        .route(
            routes!(sources::list_site_data_sources),
            OperationPolicy::new(reads.clone(), sources::list_sources_tool()),
        )
        .route(
            routes!(sources::list_site_data_properties),
            OperationPolicy::new(lists, ToolPolicy::exempt(PROPERTIES_IN_PERSON)),
        )
        .route(
            routes!(connections::connect_site_data),
            OperationPolicy::new(changes.clone(), connections::connect_tool()),
        )
        .route(
            routes!(connections::disconnect_site_data),
            OperationPolicy::new(changes.clone(), connections::disconnect_tool()),
        )
        .route(
            routes!(status::get_site_data_status),
            OperationPolicy::new(reads.clone(), status::get_status_tool()),
        )
        .route(
            routes!(status::start_site_data_import),
            OperationPolicy::new(changes, status::start_import_tool()),
        )
        .route(
            routes!(search::list_search_performance),
            OperationPolicy::new(reads.clone(), search::list_performance_tool()),
        )
        .route(
            routes!(movers::list_search_movers),
            OperationPolicy::new(reads.clone(), movers::list_movers_tool()),
        )
        .route(
            routes!(opportunities::list_search_opportunities),
            OperationPolicy::new(reads.clone(), opportunities::list_opportunities_tool()),
        )
        .route(
            routes!(visits::list_visits),
            OperationPolicy::new(reads.clone(), visits::list_visits_tool()),
        )
        .route(
            routes!(visits::list_answer_engine_visits),
            OperationPolicy::new(reads.clone(), visits::list_answer_engine_visits_tool()),
        )
        .route(
            routes!(index::inspect_pages),
            OperationPolicy::new(inspects, index::inspect_pages_tool()),
        )
        .route(
            routes!(index::list_index_states),
            OperationPolicy::new(reads.clone(), index::list_index_states_tool()),
        )
        .route(
            routes!(send::send_search_opportunities),
            OperationPolicy::new(sends, send::send_opportunities_tool()),
        )
        .route(
            routes!(brand::get_site_data_brand_terms),
            OperationPolicy::new(reads, brand::get_terms_tool()),
        )
        .route(
            routes!(brand::save_site_data_brand_terms),
            OperationPolicy::new(terms, brand::save_terms_tool()),
        )
}

/// A project of the caller's workspace, with what a call needs. It holds no transaction.
pub(crate) struct Opened {
    pub(crate) scope: TenantScope,
    pub(crate) call: Call,
    pub(crate) project: Project,
}

impl Opened {
    /// The id of the project.
    pub(crate) fn id(&self) -> Uuid {
        self.project.id.0
    }
}

/// Finds the project in the caller's workspace, or answers as the projects module does when it is not there.
pub(crate) async fn open(cx: &ModuleContext, caller: &Principal, id: Uuid) -> ApiResult<Opened> {
    let scope = TenantScope::of(caller);
    let projects = cx.service::<dyn Projects>(&scope).await?;
    let call = cx.call(&caller.workspace);
    let project = projects.find(&call, ProjectId::from(id)).await??;
    Ok(Opened {
        scope,
        call,
        project,
    })
}

/// Finds the project in the workspace of a call of another module, or answers as the projects module does when it is
/// not there.
pub(crate) async fn open_for(cx: &ModuleContext, call: &Call, id: ProjectId) -> ApiResult<Opened> {
    let scope = call.scope()?;
    let projects = cx.service::<dyn Projects>(&scope).await?;
    let project = projects.find(call, id).await??;
    Ok(Opened {
        scope,
        call: call.clone(),
        project,
    })
}

/// The page of the module for a project, where a person comes back to after connecting an account.
fn page_of(project: Uuid) -> String {
    format!("/projects/{project}/site-data")
}

/// Where a person connects an account for a source: the way the module `connections` gives, or the account form of
/// the platform while that module is not there.
pub(crate) async fn connect_link(
    cx: &ModuleContext,
    opened: &Opened,
    plugin: &str,
) -> ApiResult<ConnectLinkView> {
    let form = ConnectLinkView {
        address: format!("{ACCOUNT_FORM}{plugin}"),
        kind: "account_form".to_owned(),
    };
    let (Ok(connections), Ok(id)) = (
        cx.service::<dyn Connections>(&opened.scope).await,
        PluginId::parse(plugin.to_owned()),
    ) else {
        return Ok(form);
    };
    let ask = ConnectLinkAsk {
        plugin: id,
        back_to: page_of(opened.id()),
    };
    let link = connections.connect_link(&opened.call, ask).await??;
    let kind = match link.kind {
        ConnectKind::SignIn => "sign_in",
        ConnectKind::AccountForm => "account_form",
    };
    Ok(ConnectLinkView {
        address: link.address,
        kind: kind.to_owned(),
    })
}

/// The refusal for a source that cannot be called now. A source without an account says where to connect one.
pub(crate) async fn unreachable(
    cx: &ModuleContext,
    opened: &Opened,
    plugin: &str,
    why: Unreachable,
) -> ApiError {
    let problem = match why {
        Unreachable::NotInstalled => Problem::not_found("Source was not found."),
        Unreachable::SwitchedOff => Problem::conflict("source_off", why.sentence()),
        Unreachable::NotConnected => {
            let sentence = "Connect an account for this source first.";
            let problem = Problem::conflict("no_account", sentence);
            match connect_link(cx, opened, plugin).await {
                Ok(link) => problem.with("connectLink", link.json()),
                Err(failed) => return failed,
            }
        }
        Unreachable::Failed(ref log) => {
            let problem = Problem::unavailable("source_unavailable", why.sentence());
            return ApiError::from(problem).log(log);
        }
    };
    problem.into()
}

/// The refusal for a call to a source that failed: the sentence of a refused account, or a later try.
pub(crate) fn source_failed(failed: &ever_pinler_core::contract::CallError) -> ApiError {
    use ever_pinler_core::contract::Failure;
    if failed.kind == Failure::Halt {
        let sentence = failed.person.clone();
        let sentence =
            sentence.unwrap_or_else(|| "The source refused the connected account.".to_owned());
        return Problem::conflict("account_refused", sentence).into();
    }
    let sentence = "The source could not answer now. Try again later.";
    let problem = Problem::unavailable("source_unavailable", sentence);
    ApiError::from(problem).log(&failed.log)
}
