// SPDX-License-Identifier: Apache-2.0
//! The operations on the people and the companies of a project: their addresses, who may call them, and the tools agents
//! get of them.
//!
//! A search is a question with a body. Its words are often a name or an address, and what stands in the address of a
//! request ends up in histories and logs.

mod career;
mod companies;
mod duplicates;
mod facts;
mod fields;
mod input;
mod merges;
mod named;
mod notes;
mod people;
mod sources;
mod tags;
#[cfg(test)]
mod tests;
mod views;
mod writers;

use ever_pinler_core::access::AccessRule;
use ever_pinler_core::actor::Actor;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_http::{ApiError, ApiResult, ModuleRouter, OperationPolicy, routes};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::{ProjectId, Projects};
use uuid::Uuid;

use crate::access;
use crate::people::{Halt, People};

const NOT_IN_DEMO: &str = "The demo keeps no people. Open your own workspace to add some.";

pub(crate) fn router() -> ModuleRouter<ModuleContext> {
    let sees = AccessRule::signed_in()
        .needs(access::SEE)
        .integration(access::READ_KEY)
        .not_in_demo(NOT_IN_DEMO)
        .browser_too();
    let changes = changing();
    ModuleRouter::new()
        .merge(people_routes(&sees, &changes))
        .merge(career_routes(&changes))
        .merge(duplicate_routes(&sees, &changes))
        .merge(merge_routes(&sees, &changes))
        .merge(source_and_tag_routes(&sees, &changes))
        .merge(note_routes(&sees, &changes))
        .merge(fact_routes(&sees, &changes))
        .merge(company_routes(&sees, &changes))
}

/// Who may change people.
fn changing() -> AccessRule {
    AccessRule::signed_in()
        .needs(access::CHANGE)
        .integration(access::WRITE_KEY)
        .account_to("add people")
        .not_in_demo(NOT_IN_DEMO)
        .browser_too()
}

fn people_routes(sees: &AccessRule, changes: &AccessRule) -> ModuleRouter<ModuleContext> {
    // It asks and changes nothing, so a viewer may.
    let asks = sees.clone().viewers_too();
    ModuleRouter::new()
        .route(
            routes!(people::find_people),
            OperationPolicy::new(asks, people::find_tool()),
        )
        .route(
            routes!(people::get_people_numbers),
            OperationPolicy::new(sees.clone(), people::numbers_tool()),
        )
        .route(
            routes!(people::add_person),
            OperationPolicy::new(changes.clone(), people::add_tool()),
        )
        .route(
            routes!(people::get_person),
            OperationPolicy::new(sees.clone(), people::get_tool()),
        )
        .route(
            routes!(people::update_person),
            OperationPolicy::new(changes.clone(), people::update_tool()),
        )
}

fn career_routes(changes: &AccessRule) -> ModuleRouter<ModuleContext> {
    ModuleRouter::new()
        .route(
            routes!(career::save_person_positions),
            OperationPolicy::new(changes.clone(), career::positions_tool()),
        )
        .route(
            routes!(career::save_person_relations),
            OperationPolicy::new(changes.clone(), career::relations_tool()),
        )
}

fn duplicate_routes(sees: &AccessRule, changes: &AccessRule) -> ModuleRouter<ModuleContext> {
    ModuleRouter::new()
        .route(
            routes!(duplicates::list_duplicates),
            OperationPolicy::new(sees.clone(), duplicates::list_tool()),
        )
        .route(
            routes!(duplicates::keep_apart),
            OperationPolicy::new(changes.clone(), duplicates::apart_tool()),
        )
}

fn merge_routes(sees: &AccessRule, changes: &AccessRule) -> ModuleRouter<ModuleContext> {
    let asks = sees.clone().viewers_too();
    ModuleRouter::new()
        .route(
            routes!(merges::preview_merge),
            OperationPolicy::new(asks, merges::preview_tool()),
        )
        .route(
            routes!(merges::merge_people),
            OperationPolicy::new(changes.clone(), merges::merge_tool()),
        )
        .route(
            routes!(merges::list_merges),
            OperationPolicy::new(sees.clone(), merges::list_tool()),
        )
        .route(
            routes!(merges::undo_merge),
            OperationPolicy::new(changes.clone(), merges::undo_tool()),
        )
}

fn source_and_tag_routes(sees: &AccessRule, changes: &AccessRule) -> ModuleRouter<ModuleContext> {
    ModuleRouter::new()
        .route(
            routes!(sources::add_person_source),
            OperationPolicy::new(changes.clone(), sources::add_tool()),
        )
        .route(
            routes!(sources::strike_person_source),
            OperationPolicy::new(changes.clone(), sources::strike_tool()),
        )
        .route(
            routes!(tags::set_person_tags),
            OperationPolicy::new(changes.clone(), tags::set_tool()),
        )
        .route(
            routes!(tags::list_people_tags),
            OperationPolicy::new(sees.clone(), tags::list_tool()),
        )
        .route(
            routes!(tags::update_people_tag),
            OperationPolicy::new(changes.clone(), tags::update_tool()),
        )
        .route(
            routes!(tags::remove_people_tag),
            OperationPolicy::new(changes.clone(), tags::remove_tool()),
        )
}

fn note_routes(sees: &AccessRule, changes: &AccessRule) -> ModuleRouter<ModuleContext> {
    ModuleRouter::new()
        .route(
            routes!(notes::list_person_notes),
            OperationPolicy::new(sees.clone(), notes::list_tool()),
        )
        .route(
            routes!(notes::add_person_note),
            OperationPolicy::new(changes.clone(), notes::add_tool()),
        )
        .route(
            routes!(notes::update_note),
            OperationPolicy::new(changes.clone(), notes::update_tool()),
        )
        .route(
            routes!(notes::remove_note),
            OperationPolicy::new(changes.clone(), notes::remove_tool()),
        )
}

fn fact_routes(sees: &AccessRule, changes: &AccessRule) -> ModuleRouter<ModuleContext> {
    ModuleRouter::new()
        .route(
            routes!(facts::list_person_facts),
            OperationPolicy::new(sees.clone(), facts::list_tool()),
        )
        .route(
            routes!(facts::save_person_facts),
            OperationPolicy::new(changes.clone(), facts::save_tool()),
        )
        .route(
            routes!(fields::list_people_fields),
            OperationPolicy::new(sees.clone(), fields::list_tool()),
        )
        .route(
            routes!(fields::add_people_field),
            OperationPolicy::new(changes.clone(), fields::add_tool()),
        )
        .route(
            routes!(fields::update_people_field),
            OperationPolicy::new(changes.clone(), fields::update_tool()),
        )
        .route(
            routes!(fields::remove_people_field),
            OperationPolicy::new(changes.clone(), fields::remove_tool()),
        )
}

fn company_routes(sees: &AccessRule, changes: &AccessRule) -> ModuleRouter<ModuleContext> {
    let asks = sees.clone().viewers_too();
    ModuleRouter::new()
        .route(
            routes!(companies::find_companies),
            OperationPolicy::new(asks, companies::find_tool()),
        )
        .route(
            routes!(companies::add_company),
            OperationPolicy::new(changes.clone(), companies::add_tool()),
        )
        .route(
            routes!(companies::get_company),
            OperationPolicy::new(sees.clone(), companies::get_tool()),
        )
        .route(
            routes!(companies::update_company),
            OperationPolicy::new(changes.clone(), companies::update_tool()),
        )
        .route(
            routes!(companies::save_company_facts),
            OperationPolicy::new(changes.clone(), companies::save_tool()),
        )
        .route(
            routes!(companies::set_company_tags),
            OperationPolicy::new(changes.clone(), companies::set_tags_tool()),
        )
        .route(
            routes!(notes::list_company_notes),
            OperationPolicy::new(sees.clone(), notes::list_of_company_tool()),
        )
        .route(
            routes!(notes::add_company_note),
            OperationPolicy::new(changes.clone(), notes::add_to_company_tool()),
        )
}

/// A project of the caller's workspace, with a transaction in that workspace.
struct Opened {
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
    Ok(Opened { txn, project })
}

impl Opened {
    fn people<'a>(&'a self, cx: &'a ModuleContext) -> People<'a> {
        People {
            cx,
            txn: &self.txn,
            project: self.project,
        }
    }
}

/// Who changes something. The rules of the operations let nobody through who is none.
fn who(caller: &Principal) -> ApiResult<Actor> {
    let refused = || Problem::forbidden("forbidden", "Sign in to change people.");
    Ok(Actor::of(caller).ok_or_else(refused)?)
}

fn changed_meanwhile() -> Problem {
    let sentence = "Somebody else changed this at the same moment. Try again.";
    Problem::conflict("changed_meanwhile", sentence)
}

impl From<Halt> for ApiError {
    fn from(halt: Halt) -> Self {
        match halt {
            Halt::Refused(problem) => input::in_words_of_the_request(problem).into(),
            Halt::Database(error) => error.into(),
            Halt::Overtaken => changed_meanwhile().into(),
            Halt::NoKey(error) => Self::internal(error),
        }
    }
}
