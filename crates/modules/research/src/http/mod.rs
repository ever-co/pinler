// SPDX-License-Identifier: Apache-2.0
//! The operations of runs, comparisons, briefs, estimates, schedules, the watchlist and the figures, with the paths,
//! answers and sentences of the old API, and the price of a run that an agent reads before it asks a person to agree.

mod actions;
mod briefs;
mod cohorts;
mod compare;
mod dashboard;
mod estimates;
mod packs;
mod rank_watch;
mod runs;
mod schedules;
mod tools;
mod watches;

use ever_pinler_core::access::AccessRule;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_http::{ApiResult, ModuleRouter, OperationPolicy, RequestKey, routes};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::{Project, ProjectId, Projects};
use ever_pinler_workspaces_api::KeyScope;

/// What a visitor without an account reads: "Sign up to schedule recurring research."
const SCHEDULING: &str = "schedule recurring research";

pub(crate) fn router() -> ModuleRouter<ModuleContext> {
    ModuleRouter::new()
        .merge(runs_and_briefs())
        .merge(research_packs())
        .merge(schedules_and_watches())
        .merge(plans_and_figures())
}

fn runs_and_briefs() -> ModuleRouter<ModuleContext> {
    let reads = AccessRule::signed_in()
        .integration(KeyScope::Read.name())
        .browser_too();
    let writes = AccessRule::signed_in()
        .integration(KeyScope::Research.name())
        .browser_too();
    let once = RequestKey::RecordAnswers { required: false };
    ModuleRouter::new()
        .route(
            routes!(runs::start_run),
            OperationPolicy::new(writes.clone(), tools::run_research()).request_key(once),
        )
        .route(
            routes!(runs::list_runs),
            OperationPolicy::new(reads.clone(), tools::list_runs()),
        )
        .route(
            routes!(runs::get_run),
            OperationPolicy::new(reads.clone(), tools::get_run()),
        )
        .route(
            routes!(compare::compare_runs),
            OperationPolicy::new(reads.clone(), tools::compare_runs()),
        )
        .route(
            routes!(runs::price_research),
            OperationPolicy::new(reads.clone(), tools::price_research()),
        )
        .route(
            routes!(briefs::create_brief),
            OperationPolicy::new(writes.clone(), tools::create_brief()),
        )
        .route(
            routes!(briefs::list_briefs),
            OperationPolicy::new(reads.clone(), tools::list_briefs()),
        )
        .route(
            routes!(estimates::estimate_cost),
            OperationPolicy::new(writes, tools::estimate_research()),
        )
        .route(
            routes!(estimates::list_estimates),
            OperationPolicy::new(reads, tools::list_estimates()),
        )
}

fn research_packs() -> ModuleRouter<ModuleContext> {
    let reads = AccessRule::signed_in()
        .integration(KeyScope::Read.name())
        .browser_too();
    let saves = AccessRule::signed_in().browser_too();
    ModuleRouter::new()
        .route(
            routes!(packs::list_packs),
            OperationPolicy::new(reads.clone(), tools::list_research_packs()),
        )
        .route(
            routes!(packs::preview_pack),
            OperationPolicy::new(reads, tools::preview_research_pack()),
        )
        .route(
            routes!(packs::apply_pack),
            OperationPolicy::new(saves, tools::apply_research_pack()),
        )
}

fn schedules_and_watches() -> ModuleRouter<ModuleContext> {
    let reads = AccessRule::signed_in()
        .integration(KeyScope::Read.name())
        .browser_too();
    let researches = AccessRule::signed_in()
        .integration(KeyScope::Research.name())
        .browser_too();
    let signed_in = AccessRule::signed_in().browser_too();
    let schedules = signed_in.clone().account_to(SCHEDULING);
    let once = RequestKey::RecordAnswers { required: false };
    ModuleRouter::new()
        .route(
            routes!(schedules::create_schedule),
            OperationPolicy::new(schedules.clone(), tools::create_schedule()).request_key(once),
        )
        .route(
            routes!(schedules::list_schedules),
            OperationPolicy::new(signed_in.clone(), tools::list_schedules()),
        )
        .route(
            routes!(schedules::update_schedule),
            OperationPolicy::new(schedules.clone(), tools::update_schedule()),
        )
        .route(
            routes!(rank_watch::prepare_rank_watch),
            OperationPolicy::new(reads.clone(), tools::prepare_keyword_rank_watch()),
        )
        .route(
            routes!(rank_watch::save_rank_watch),
            OperationPolicy::new(signed_in.clone(), tools::save_keyword_rank_watch()),
        )
        .route(
            routes!(watches::save_watch),
            OperationPolicy::new(signed_in, tools::save_watch()),
        )
        .route(
            routes!(watches::list_watch),
            OperationPolicy::new(reads, tools::list_watchlist()),
        )
        .route(
            routes!(watches::run_watch),
            OperationPolicy::new(researches, tools::run_watch()).request_key(once),
        )
        .route(
            routes!(schedules::schedule_watch),
            OperationPolicy::new(schedules, tools::schedule_watch()).request_key(once),
        )
}

fn plans_and_figures() -> ModuleRouter<ModuleContext> {
    let reads = AccessRule::signed_in()
        .integration(KeyScope::Read.name())
        .browser_too();
    let decides = AccessRule::signed_in().browser_too();
    ModuleRouter::new()
        .route(
            routes!(actions::list_actions),
            OperationPolicy::new(reads.clone(), tools::list_actions()),
        )
        .route(
            routes!(dashboard::get_dashboard),
            OperationPolicy::new(reads.clone(), tools::get_dashboard()),
        )
        .route(
            routes!(cohorts::compare_answer_cohorts),
            OperationPolicy::new(reads, tools::compare_answer_cohorts()),
        )
        .route(
            routes!(actions::update_action),
            OperationPolicy::new(decides, tools::update_action()),
        )
}

/// A project of the caller's workspace, with a transaction in that workspace.
pub(crate) struct Opened {
    pub(crate) txn: TenantTxn,
    pub(crate) project: Project,
}

/// Finds the project in the caller's workspace, or answers as the projects module does when it is not there.
pub(crate) async fn open(
    cx: &ModuleContext,
    caller: &Principal,
    id: uuid::Uuid,
) -> ApiResult<Opened> {
    let scope = TenantScope::of(caller);
    let projects = cx.service::<dyn Projects>(&scope).await?;
    let call = cx.call(&caller.workspace);
    let project = projects.find(&call, ProjectId(id)).await??;
    let txn = cx.txn(&scope).await?;
    Ok(Opened { txn, project })
}

#[cfg(test)]
pub(crate) mod tests;
