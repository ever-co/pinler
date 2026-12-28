// SPDX-License-Identifier: Apache-2.0
//! The operations of the module, by group: their addresses, who may call them, and the tools agents get of them.

mod answers;
mod asking;
mod brand;
mod breakdown;
mod changes;
mod channels;
mod comments;
mod communities;
mod cost;
mod deletion;
mod engines;
mod export;
mod extras;
mod feed;
mod found;
mod gaps;
mod imports;
mod judge;
mod markets;
mod overview;
mod pause;
mod personas;
mod prompts;
mod run;
mod searches;
mod settings;
mod setup;
mod shown;
mod sources;
mod spend;
mod stability;
mod statements;
mod status;
mod suggestions;
#[cfg(test)]
mod tests;
mod tone;
mod trend;
mod variants;
mod volume;
mod writing;

pub(crate) use found::found_companies;
pub(crate) use gaps::open_gaps;
pub(crate) use overview::{FigureOverTime, Week, before, week_of};

use ever_pinler_core::access::AccessRule;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_http::{ApiError, ApiResult, ModuleRouter, OperationPolicy, routes};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::ToolPolicy;
use ever_pinler_projects_api::{Project, ProjectId, Projects};
use ever_pinler_workspaces_api::KeyScope;
use uuid::Uuid;

use crate::domain::setup::domain;
use crate::store::companies::{Refused, Writer};

/// Where a person chooses the engines, with what they cost.
const ENGINES_AT: &str = "/projects/{id}/visibility/engines";
/// Where a person resumes a project, and an owner says how long answers stay and deletes them.
const SETTINGS_AT: &str = "/projects/{id}/visibility/settings";

pub(crate) fn router() -> ModuleRouter<ModuleContext> {
    let people = AccessRule::signed_in().browser_too();
    let readers = people.clone().integration(KeyScope::Read.name());
    let writers = people.integration(KeyScope::Research.name());
    let router = ModuleRouter::new()
        .route(
            routes!(brand::get_visibility_brand),
            OperationPolicy::new(readers.clone(), brand::get_brand_tool()),
        )
        .route(
            routes!(brand::save_visibility_brand),
            OperationPolicy::new(writers.clone(), brand::save_brand_tool()),
        )
        .route(
            routes!(brand::list_visibility_companies),
            OperationPolicy::new(readers.clone(), brand::list_companies_tool()),
        )
        .route(
            routes!(brand::save_visibility_company),
            OperationPolicy::new(writers.clone(), brand::save_company_tool()),
        )
        .route(
            routes!(brand::merge_visibility_companies),
            OperationPolicy::new(writers.clone(), brand::merge_companies_tool()),
        )
        .route(
            routes!(brand::remove_visibility_company),
            OperationPolicy::new(writers.clone(), brand::remove_company_tool()),
        )
        .route(
            routes!(setup::list_visibility_setup_models),
            OperationPolicy::new(readers.clone(), setup::setup_models_tool()),
        )
        .route(
            routes!(setup::start_visibility_setup),
            OperationPolicy::new(writers.clone(), setup::start_setup_tool()),
        )
        .route(
            routes!(setup::get_visibility_setup),
            OperationPolicy::new(readers.clone(), setup::get_setup_tool()),
        )
        .route(
            routes!(cost::get_visibility_cost),
            OperationPolicy::new(readers.clone(), cost::get_cost_tool()),
        )
        .route(
            routes!(markets::list_markets),
            OperationPolicy::new(readers.clone(), markets::list_markets_tool()),
        )
        .route(
            routes!(markets::save_markets),
            OperationPolicy::new(writers.clone(), markets::save_markets_tool()),
        )
        .route(
            routes!(personas::list_personas),
            OperationPolicy::new(readers.clone(), personas::list_personas_tool()),
        )
        .route(
            routes!(personas::save_persona),
            OperationPolicy::new(writers.clone(), personas::save_persona_tool()),
        )
        .route(
            routes!(prompts::list_visibility_prompts),
            OperationPolicy::new(readers.clone(), prompts::list_prompts_tool()),
        )
        .route(
            routes!(prompts::add_visibility_prompt),
            OperationPolicy::new(writers.clone(), prompts::add_prompt_tool()),
        )
        .route(
            routes!(prompts::paste_visibility_prompts),
            OperationPolicy::new(writers.clone(), prompts::paste_prompts_tool()),
        )
        .route(
            routes!(prompts::update_visibility_prompt),
            OperationPolicy::new(writers.clone(), prompts::change_prompt_tool()),
        )
        .route(
            routes!(variants::add_visibility_variant),
            OperationPolicy::new(writers.clone(), variants::add_variant_tool()),
        )
        .route(
            routes!(variants::translate_visibility_prompt),
            OperationPolicy::new(writers.clone(), variants::translate_tool()),
        )
        .route(
            routes!(suggestions::suggest_visibility_prompts),
            OperationPolicy::new(writers.clone(), suggestions::suggest_tool()),
        )
        .route(
            routes!(volume::get_prompt_volume),
            OperationPolicy::new(readers.clone(), volume::volume_tool()),
        );
    let router = engine_routes(router, &readers, &writers);
    let router = comment_routes(router, &readers, &writers);
    figure_routes(owner_routes(router, &readers), &readers, &writers)
}

/// What the people of a workspace write about a prompt or an answer.
fn comment_routes(
    router: ModuleRouter<ModuleContext>,
    readers: &AccessRule,
    writers: &AccessRule,
) -> ModuleRouter<ModuleContext> {
    router
        .route(
            routes!(comments::list_visibility_comments),
            OperationPolicy::new(readers.clone(), comments::list_tool()),
        )
        .route(
            routes!(comments::add_visibility_comment),
            OperationPolicy::new(writers.clone(), comments::add_tool()),
        )
        .route(
            routes!(comments::change_visibility_comment),
            OperationPolicy::new(writers.clone(), comments::change_tool()),
        )
        .route(
            routes!(comments::remove_visibility_comment),
            OperationPolicy::new(writers.clone(), comments::remove_tool()),
        )
}

/// The settings, and what only an owner does, in the app and never with a key: nothing brings the answers back. No agent
/// has a tool for it.
fn owner_routes(
    router: ModuleRouter<ModuleContext>,
    readers: &AccessRule,
) -> ModuleRouter<ModuleContext> {
    let owners = |to, in_the_demo| {
        let rule = AccessRule::owners().account_to(to);
        rule.not_in_demo(in_the_demo).browser_too()
    };
    let deletes = owners(deletion::FOR_DELETION, deletion::NOT_IN_DEMO);
    let chooses = owners(settings::FOR_RETENTION, settings::NOT_IN_DEMO);
    let [deletes, chooses] = [deletes, chooses].map(|rule| rule.a_person_decides_at(SETTINGS_AT));
    router
        .route(
            routes!(settings::get_visibility_settings),
            OperationPolicy::new(readers.clone(), settings::get_settings_tool()),
        )
        .route(
            routes!(settings::preview_visibility_leaving),
            OperationPolicy::new(readers.clone(), ToolPolicy::exempt(settings::NO_TOOL)),
        )
        .route(
            routes!(deletion::delete_visibility),
            OperationPolicy::new(deletes, ToolPolicy::exempt(deletion::NO_TOOL)),
        )
        .route(
            routes!(settings::save_visibility_settings),
            OperationPolicy::new(chooses, ToolPolicy::exempt(settings::NO_TOOL)),
        )
}

/// The engines of a project and the asking of its prompts: what they cost, a run now and the slots of a prompt.
///
/// What starts or raises the spending of every month is a person's: no assistant chooses engines or resumes a project.
fn engine_routes(
    router: ModuleRouter<ModuleContext>,
    readers: &AccessRule,
    writers: &AccessRule,
) -> ModuleRouter<ModuleContext> {
    router
        .route(
            routes!(engines::list_visibility_engines),
            OperationPolicy::new(readers.clone(), engines::list_engines_tool()),
        )
        .route(
            routes!(engines::save_visibility_engines),
            OperationPolicy::new(
                writers.clone().a_person_decides_at(ENGINES_AT),
                engines::save_engines_tool(),
            ),
        )
        .route(
            routes!(engines::project_visibility_cost),
            OperationPolicy::new(readers.clone(), engines::project_cost_tool()),
        )
        .route(
            routes!(run::price_visibility_run),
            OperationPolicy::new(readers.clone(), run::price_run_tool()),
        )
        .route(
            routes!(run::run_visibility_now),
            OperationPolicy::new(writers.clone(), run::run_now_tool()),
        )
        .route(
            routes!(run::list_visibility_slots),
            OperationPolicy::new(readers.clone(), run::list_slots_tool()),
        )
        .route(
            routes!(spend::get_visibility_spend),
            OperationPolicy::new(readers.clone(), spend::get_spend_tool()),
        )
        .route(
            routes!(status::get_visibility_status),
            OperationPolicy::new(readers.clone(), status::get_status_tool()),
        )
        .route(
            routes!(export::export_visibility_answers),
            OperationPolicy::new(readers.clone(), export::export_tool()),
        )
        .route(
            routes!(pause::pause_visibility),
            OperationPolicy::new(writers.clone(), pause::pause_tool()),
        )
        .route(
            routes!(pause::resume_visibility),
            OperationPolicy::new(
                writers.clone().a_person_decides_at(SETTINGS_AT),
                pause::resume_tool(),
            ),
        )
        .route(
            routes!(judge::get_judge_report),
            OperationPolicy::new(readers.clone(), judge::get_judge_report_tool()),
        )
        .route(
            routes!(imports::list_visibility_imports),
            OperationPolicy::new(readers.clone(), imports::list_imports_tool()),
        )
        .route(
            routes!(imports::add_visibility_import),
            OperationPolicy::new(writers.clone(), imports::add_import_tool()),
        )
        .route(
            routes!(imports::remove_visibility_import),
            OperationPolicy::new(writers.clone(), imports::remove_import_tool()),
        )
}

/// What the answers add up to, and the answers themselves.
fn figure_routes(
    router: ModuleRouter<ModuleContext>,
    readers: &AccessRule,
    writers: &AccessRule,
) -> ModuleRouter<ModuleContext> {
    router
        .route(
            routes!(answers::list_visibility_answers),
            OperationPolicy::new(readers.clone(), answers::answers_tool()),
        )
        .route(
            routes!(answers::get_visibility_answer),
            OperationPolicy::new(readers.clone(), answers::answer_tool()),
        )
        .route(
            routes!(breakdown::get_visibility_breakdown),
            OperationPolicy::new(readers.clone(), breakdown::breakdown_tool()),
        )
        .route(
            routes!(overview::get_visibility_overview),
            OperationPolicy::new(readers.clone(), overview::overview_tool()),
        )
        .route(
            routes!(trend::get_visibility_trend),
            OperationPolicy::new(readers.clone(), trend::trend_tool()),
        )
        .route(
            routes!(sources::get_visibility_sources),
            OperationPolicy::new(readers.clone(), sources::sources_tool()),
        )
        .route(
            routes!(sources::list_visibility_cited_pages),
            OperationPolicy::new(readers.clone(), sources::pages_tool()),
        )
        .route(
            routes!(sources::mark_visibility_domain),
            OperationPolicy::new(writers.clone(), sources::mark_tool()),
        )
        .route(
            routes!(asking::list_visibility_pages_to_ask),
            OperationPolicy::new(readers.clone(), asking::asking_tool()),
        )
        .route(
            routes!(gaps::list_visibility_gaps),
            OperationPolicy::new(readers.clone(), gaps::gaps_tool()),
        )
        .route(
            routes!(searches::get_visibility_searches),
            OperationPolicy::new(readers.clone(), searches::searches_tool()),
        )
        .route(
            routes!(feed::read_visibility_feed),
            OperationPolicy::new(readers.clone(), feed::feed_tool()),
        )
        .route(
            routes!(feed::read_visibility_day_feed),
            OperationPolicy::new(readers.clone(), feed::day_feed_tool()),
        )
        .route(
            routes!(stability::get_visibility_source_stability),
            OperationPolicy::new(readers.clone(), stability::stability_tool()),
        )
        .route(
            routes!(channels::get_visibility_channels),
            OperationPolicy::new(readers.clone(), channels::channels_tool()),
        )
        .route(
            routes!(channels::get_visibility_source_flow),
            OperationPolicy::new(readers.clone(), channels::flow_tool()),
        )
        .route(
            routes!(communities::list_visibility_communities),
            OperationPolicy::new(readers.clone(), communities::communities_tool()),
        )
        .route(
            routes!(sources::set_visibility_source_kind),
            OperationPolicy::new(writers.clone(), sources::kind_tool()),
        )
        .route(
            routes!(changes::list_visibility_source_changes),
            OperationPolicy::new(readers.clone(), changes::changes_tool()),
        )
        .route(
            routes!(extras::get_visibility_extras),
            OperationPolicy::new(readers.clone(), extras::extras_tool()),
        )
        .route(
            routes!(found::list_visibility_found_companies),
            OperationPolicy::new(readers.clone(), found::found_tool()),
        )
        .route(
            routes!(statements::list_visibility_statements),
            OperationPolicy::new(readers.clone(), statements::statements_tool()),
        )
        .route(
            routes!(tone::get_visibility_tone),
            OperationPolicy::new(readers.clone(), tone::tone_tool()),
        )
}

/// A project of the caller's workspace, with a transaction in that workspace.
pub(crate) struct Opened {
    pub(crate) txn: TenantTxn,
    pub(crate) project: Uuid,
    /// The project as its module keeps it: its domain, market and language.
    pub(crate) site: Project,
}

impl Opened {
    pub(crate) fn writer<'a>(&'a self, cx: &'a ModuleContext) -> Writer<'a> {
        Writer {
            txn: &self.txn,
            ids: cx.ids(),
            now: cx.now(),
            project: self.project,
        }
    }
}

/// Finds the project in the caller's workspace, or answers as the projects module does when it is not there.
pub(crate) async fn open(cx: &ModuleContext, caller: &Principal, id: Uuid) -> ApiResult<Opened> {
    let scope = TenantScope::of(caller);
    let projects = cx.service::<dyn Projects>(&scope).await?;
    let call = cx.call(&caller.workspace);
    let site = projects.find(&call, ProjectId::from(id)).await??;
    let txn = cx.txn(&scope).await?;
    Ok(Opened {
        txn,
        project: id,
        site,
    })
}

pub(crate) fn refusal(refused: Refused) -> ApiError {
    match refused {
        Refused::Problem(problem) => problem.into(),
        Refused::Database(error) => error.into(),
    }
}

/// Whether a person wrote this domain, in any of its forms.
pub(crate) fn same_domain(written: &str, kept: &str) -> bool {
    domain(written).is_ok_and(|one| one == kept)
}
