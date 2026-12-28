// SPDX-License-Identifier: Apache-2.0
//! The operations of the module: their addresses, who may call them, and the tools agents get of them.

mod article_tools;
mod articles;
mod headlines;
mod publishing;
mod queue;
mod settings;
mod site;
mod suggestions;
#[cfg(test)]
mod tests;
mod webhooks;
mod writing;

use ever_pinler_core::access::AccessRule;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_http::{ApiResult, ModuleRouter, OperationPolicy, RequestKey, routes};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::ToolPolicy;
use ever_pinler_projects_api::{Project, ProjectId, Projects};
use ever_pinler_workspaces_api::KeyScope;
use uuid::Uuid;

/// Why the schema of a tool states more than the record of the old one.
const REVISION: &str =
    "A revision is a 32-bit number, which the schema now states with its maximum.";
const PAGES: &str = "The defaults of the pages stand in the schema now; without them an agent gets the first page as before.";

const NO_PUBLISHING: &str =
    "The demo does not publish anywhere. Open your own workspace to connect your site.";
/// The page where a person decides what becomes public.
const DECIDED_AT: &str = "/projects/{id}/content";

pub(crate) fn router() -> ModuleRouter<ModuleContext> {
    // Every member reads, viewers and visitors too; a viewer changes nothing. No integration key, as before.
    let people = AccessRule::signed_in().browser_too();
    // The old server took the yes of any program with the access key. Here only a person says it, and no key gets the
    // right, because the public reads an article.
    let approval = people.clone().approves(DECIDED_AT);
    ModuleRouter::new()
        .merge(webhook_routes(&people))
        .merge(site_routes(&people))
        .merge(tool_routes(&people))
        .merge(writing_routes(&people))
        .route(
            routes!(settings::get_content_settings),
            OperationPolicy::new(people.clone(), settings::get_tool()),
        )
        .route(
            routes!(settings::save_content_settings),
            OperationPolicy::new(people.clone(), settings::save_tool()),
        )
        .route(
            routes!(headlines::add_content_headlines),
            OperationPolicy::new(people.clone(), headlines::add_tool()),
        )
        .route(
            routes!(headlines::list_content_headlines),
            OperationPolicy::new(people.clone(), headlines::list_tool()),
        )
        .route(
            routes!(headlines::get_content_headline),
            OperationPolicy::new(people.clone(), headlines::get_tool()),
        )
        .route(
            routes!(headlines::update_content_headline),
            OperationPolicy::new(people.clone(), headlines::update_tool()),
        )
        .route(
            routes!(headlines::schedule_content_headline),
            OperationPolicy::new(people.clone(), headlines::schedule_tool()),
        )
        .route(
            routes!(headlines::decline_content_headline),
            OperationPolicy::new(people.clone(), headlines::decline_tool()),
        )
        .route(
            routes!(queue::get_content_queue),
            OperationPolicy::new(people.clone(), queue::get_tool()),
        )
        .route(
            routes!(suggestions::suggest_content_headlines),
            OperationPolicy::new(people.clone(), suggestions::suggest_tool()),
        )
        .route(
            routes!(articles::get_article_brief),
            OperationPolicy::new(people.clone(), articles::brief_tool()),
        )
        .route(
            routes!(articles::submit_article_draft),
            OperationPolicy::new(people.clone(), articles::submit_tool()),
        )
        .route(
            routes!(articles::list_content_articles),
            OperationPolicy::new(people.clone(), articles::list_tool()),
        )
        .route(
            routes!(articles::get_content_article),
            OperationPolicy::new(people.clone(), articles::get_tool()),
        )
        .route(
            routes!(articles::update_content_article),
            OperationPolicy::new(people.clone(), articles::update_tool()),
        )
        .route(
            routes!(articles::list_content_article_versions),
            OperationPolicy::new(people.clone(), articles::versions_tool()),
        )
        .route(
            routes!(articles::get_content_article_version),
            OperationPolicy::new(people.clone(), articles::version_tool()),
        )
        .route(
            routes!(articles::restore_content_article_version),
            OperationPolicy::new(people, articles::restore_tool()),
        )
        .route(
            routes!(articles::approve_content_article),
            OperationPolicy::new(approval, articles::approve_tool()),
        )
}

/// Writing an article with a model. The demo asks none.
fn writing_routes(people: &AccessRule) -> ModuleRouter<ModuleContext> {
    let asking = people.clone().not_in_demo(writing::NOT_IN_DEMO);
    let once = RequestKey::RecordAnswers { required: false };
    ModuleRouter::new()
        .route(
            routes!(writing::list_content_writers),
            OperationPolicy::new(people.clone(), writing::writers_tool()),
        )
        .route(
            routes!(writing::price_content_article),
            OperationPolicy::new(people.clone(), writing::price_tool()),
        )
        .route(
            routes!(writing::write_content_article),
            OperationPolicy::new(asking, writing::write_tool()).request_key(once),
        )
        .route(
            routes!(writing::get_content_writing),
            OperationPolicy::new(people.clone(), writing::writing_tool()),
        )
}

/// The mini-tool of an article. The demo asks no model for one.
fn tool_routes(people: &AccessRule) -> ModuleRouter<ModuleContext> {
    let asking = people.clone().not_in_demo(writing::NOT_IN_DEMO);
    let once = RequestKey::RecordAnswers { required: false };
    ModuleRouter::new()
        .route(
            routes!(article_tools::set_content_article_tool),
            OperationPolicy::new(people.clone(), article_tools::set_tool()),
        )
        .route(
            routes!(article_tools::remove_content_article_tool),
            OperationPolicy::new(people.clone(), article_tools::remove_tool()),
        )
        .route(
            routes!(article_tools::get_content_article_tool_page),
            OperationPolicy::new(
                people.clone(),
                ToolPolicy::exempt(article_tools::IN_A_FRAME),
            ),
        )
        .route(
            routes!(article_tools::price_content_article_tool),
            OperationPolicy::new(people.clone(), article_tools::price_tool()),
        )
        .route(
            routes!(article_tools::write_content_article_tool),
            OperationPolicy::new(asking, article_tools::write_tool()).request_key(once),
        )
}

/// The site of the project and what is published on it. The site reads that with a key of its own.
fn site_routes(people: &AccessRule) -> ModuleRouter<ModuleContext> {
    let sites = people.clone().integration(KeyScope::Read.name());
    let own_site = people.clone().not_in_demo(NO_PUBLISHING);
    // Only a person puts a text in front of the public, never a program with a key.
    let going_live = people.clone().approves(DECIDED_AT);
    let taking_down = people.clone().a_person_decides_at(DECIDED_AT);
    ModuleRouter::new()
        .route(
            routes!(site::get_content_site),
            OperationPolicy::new(people.clone(), site::get_tool()),
        )
        .route(
            routes!(site::update_content_site),
            OperationPolicy::new(own_site, site::save_tool()),
        )
        .route(
            routes!(publishing::publish_content_article),
            OperationPolicy::new(going_live, publishing::publish_tool()),
        )
        .route(
            routes!(publishing::unpublish_content_article),
            OperationPolicy::new(taking_down, publishing::unpublish_tool()),
        )
        .route(
            routes!(publishing::list_published_content),
            OperationPolicy::new(sites.clone(), publishing::list_tool()),
        )
        .route(
            routes!(publishing::get_published_content),
            OperationPolicy::new(sites, publishing::get_tool()),
        )
}

/// What the site hears of a change, and where.
fn webhook_routes(people: &AccessRule) -> ModuleRouter<ModuleContext> {
    let own_site = people.clone().not_in_demo(NO_PUBLISHING);
    let connecting = own_site.clone().account_to(webhooks::NEEDS_ACCOUNT);
    ModuleRouter::new()
        .route(
            routes!(webhooks::list_content_webhooks),
            OperationPolicy::new(people.clone(), webhooks::list_tool()),
        )
        .route(
            routes!(webhooks::create_content_webhook),
            OperationPolicy::new(connecting.clone(), webhooks::create_tool()),
        )
        .route(
            routes!(webhooks::update_content_webhook),
            OperationPolicy::new(connecting, webhooks::update_tool()),
        )
        .route(
            routes!(webhooks::remove_content_webhook),
            OperationPolicy::new(people.clone(), webhooks::remove_tool()),
        )
        .route(
            routes!(webhooks::list_content_deliveries),
            OperationPolicy::new(people.clone(), webhooks::deliveries_tool()),
        )
        .route(
            routes!(webhooks::retry_content_delivery),
            OperationPolicy::new(own_site, webhooks::retry_tool()),
        )
}

/// A project of the caller, with a transaction of its workspace.
struct Opened {
    txn: TenantTxn,
    project: Project,
}

/// Finds the project in the caller's workspace, or answers as the projects module does when it is not there.
async fn open(cx: &ModuleContext, caller: &Principal, id: Uuid) -> ApiResult<Opened> {
    let scope = TenantScope::of(caller);
    let projects = cx.service::<dyn Projects>(&scope).await?;
    let call = cx.call(&caller.workspace);
    let project = projects.find(&call, ProjectId::from(id)).await??;
    let txn = cx.txn(&scope).await?;
    Ok(Opened { txn, project })
}

/// The refusal of one member of the body, in the sentence the old server said.
fn refused(member: &str, sentence: &str) -> Problem {
    let field = FieldProblem {
        path: member.to_owned(),
        message: sentence.to_owned(),
    };
    Problem::invalid(sentence, vec![field])
}
