// SPDX-License-Identifier: Apache-2.0
//! The operations on the mail of a project: their addresses, who may call them, and the tools agents get of them.
//!
//! An address of a person is always in the body of a request, because what stands in the address of one ends up in
//! histories and logs. So a search of the list is a question with a body.

mod changes;
mod entries;
mod names;
mod settings;
#[cfg(test)]
mod tests;
mod views;
mod writers;

use ever_pinler_core::access::AccessRule;
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_http::{ApiError, ApiResult, ModuleRouter, OperationPolicy, routes};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::ToolPolicy;
use ever_pinler_projects_api::{ProjectId, Projects};
use uuid::Uuid;

use crate::access;
use crate::blocks::{DoNotWrite, Halt};
use crate::service::SuppressionService;

const NOT_IN_DEMO: &str = "The demo writes to nobody. Open your own workspace to keep this list.";
/// Where an owner takes somebody off the list and says whether projects are separate clients.
const LIFTED_AT: &str = "/projects/{id}/delivery/blocked";
const IN_PERSON: &str = "Only an owner lifts this, in person.";
const CLIENTS_IN_PERSON: &str =
    "Only an owner says whether projects are separate clients, in person.";
const OWNERS_ONLY: &str =
    "It changes who gets the mail of a project, so an owner does it on the page.";

pub(crate) fn router() -> ModuleRouter<ModuleContext> {
    ModuleRouter::new()
        .merge(entry_routes())
        .merge(setting_routes())
}

fn sees() -> AccessRule {
    AccessRule::signed_in()
        .integration(access::READ_KEY)
        .not_in_demo(NOT_IN_DEMO)
        .browser_too()
}

fn entry_routes() -> ModuleRouter<ModuleContext> {
    // They ask and change nothing, so a viewer may.
    let asks = sees().viewers_too();
    let changes = AccessRule::signed_in()
        .integration(access::WRITE_KEY)
        .account_to("put people on the list")
        .not_in_demo(NOT_IN_DEMO)
        .browser_too();
    // A program that tries it reads where an owner does it.
    let lifts = changes.clone().approves(LIFTED_AT);
    ModuleRouter::new()
        .route(
            routes!(entries::list_do_not_write),
            OperationPolicy::new(asks.clone(), entries::list_tool()),
        )
        .route(
            routes!(entries::check_do_not_write),
            OperationPolicy::new(asks, entries::check_tool()),
        )
        .route(
            routes!(changes::add_do_not_write),
            OperationPolicy::new(changes, changes::add_tool()),
        )
        .route(
            routes!(changes::lift_do_not_write),
            OperationPolicy::new(lifts, ToolPolicy::exempt(IN_PERSON)),
        )
}

fn setting_routes() -> ModuleRouter<ModuleContext> {
    let owners = AccessRule::owners()
        .account_to("change how mail goes out")
        .not_in_demo(NOT_IN_DEMO)
        .browser_too();
    let separates = owners
        .clone()
        .integration(access::WRITE_KEY)
        .approves(LIFTED_AT);
    ModuleRouter::new()
        .route(
            routes!(settings::get_delivery_settings),
            OperationPolicy::new(sees(), settings::get_tool()),
        )
        .route(
            routes!(settings::save_delivery_settings),
            OperationPolicy::new(owners, ToolPolicy::exempt(OWNERS_ONLY)),
        )
        .route(
            routes!(settings::set_separate_clients),
            OperationPolicy::new(separates, ToolPolicy::exempt(CLIENTS_IN_PERSON)),
        )
}

/// A project of the caller's workspace, with a transaction in that workspace.
struct Opened {
    service: SuppressionService,
    call: Call,
    txn: TenantTxn,
    project: ProjectId,
}

/// Finds the project in the caller's workspace, or answers as the projects module does when it is not there.
async fn open(cx: &ModuleContext, caller: &Principal, id: Uuid) -> ApiResult<Opened> {
    let scope = TenantScope::of(caller);
    let projects = cx.service::<dyn Projects>(&scope).await?;
    let call = cx.call(&caller.workspace);
    let project = ProjectId::from(id);
    projects.find(&call, project).await??;
    let txn = cx.txn(&scope).await?;
    Ok(Opened {
        service: SuppressionService(cx.clone()),
        call,
        txn,
        project,
    })
}

impl Opened {
    fn list(&self) -> DoNotWrite<'_> {
        self.service.list(&self.txn)
    }
}

/// Who changes something. The rules of the operations let nobody through who is none.
fn who(caller: &Principal) -> ApiResult<Actor> {
    let refused = || Problem::forbidden("forbidden", "Sign in to change the list.");
    Ok(Actor::of(caller).ok_or_else(refused)?)
}

/// What a service of this module answered, as the answer of an operation.
fn answered<T>(answer: Answer<Result<T, Problem>>) -> ApiResult<T> {
    Ok(answer??)
}

impl From<Halt> for ApiError {
    fn from(halt: Halt) -> Self {
        match Halt::answer::<()>(Err(halt)) {
            Ok(Err(refused)) => refused.into(),
            Err(error) => error.into(),
            Ok(Ok(())) => Problem::internal().into(),
        }
    }
}
