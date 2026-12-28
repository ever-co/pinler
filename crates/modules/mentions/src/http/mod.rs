// SPDX-License-Identifier: Apache-2.0
//! The operations of the module, by group: their addresses, who may call them, and the tools agents get of them.

mod approval;
mod cited_pages;
mod contacts;
mod follow_ups;
mod pitch_views;
mod pitches;
mod prospects;
mod questions;
mod replies;
mod sender;
mod shown;
mod targeting;
#[cfg(test)]
mod tests;
mod thread_views;
mod threads;
mod tracking;
mod views;
mod writing;

use ever_pinler_core::access::AccessRule;
use ever_pinler_core::contract::Call;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::{ApiResult, ModuleRouter, OperationPolicy, routes};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::{Project, ProjectId};
use uuid::Uuid;

use crate::neighbours::project;

/// What the demo says instead of reading a page of another site.
const NO_OUTSIDE_SITES: &str =
    "The demo does not read outside sites. Open your own workspace to read this page.";

/// Where a person approves a pitch and takes a site off the blocked list. A program with a key reads it when it is
/// refused, and no key gets the right: others read the text, and a block is the word of a person.
const APPROVED_AT: &str = "/projects/{id}/mentions";

pub(crate) fn router() -> ModuleRouter<ModuleContext> {
    // Every member reads, viewers and visitors too; a viewer changes nothing. No integration key, as before.
    let people = AccessRule::signed_in().browser_too();
    ModuleRouter::new()
        .merge(question_routes(&people))
        .merge(prospect_routes(&people))
        .merge(targeting_routes(&people))
        .merge(contact_routes(&people))
        .merge(pitch_routes(&people))
        .merge(thread_routes(&people))
}

/// The buyer questions, their tracking and the pages answers cite.
fn question_routes(people: &AccessRule) -> ModuleRouter<ModuleContext> {
    let reading_outside = people.clone().not_in_demo(NO_OUTSIDE_SITES);
    let scheduling = people.clone().account_to("schedule recurring research");
    ModuleRouter::new()
        .route(
            routes!(questions::get_buyer_questions),
            OperationPolicy::new(people.clone(), questions::get_tool()),
        )
        .route(
            routes!(questions::save_buyer_questions),
            OperationPolicy::new(people.clone(), questions::save_tool()),
        )
        .route(
            routes!(questions::suggest_buyer_questions),
            OperationPolicy::new(people.clone(), questions::suggest_tool()),
        )
        .route(
            routes!(tracking::track_buyer_questions),
            OperationPolicy::new(scheduling, tracking::track_tool()),
        )
        .route(
            routes!(cited_pages::list_cited_pages),
            OperationPolicy::new(people.clone(), cited_pages::list_tool()),
        )
        .route(
            routes!(cited_pages::check_cited_page),
            OperationPolicy::new(reading_outside, cited_pages::check_tool()),
        )
}

/// The pages worth asking.
fn prospect_routes(people: &AccessRule) -> ModuleRouter<ModuleContext> {
    let reading_outside = people.clone().not_in_demo(NO_OUTSIDE_SITES);
    ModuleRouter::new()
        .route(
            routes!(prospects::list_prospects),
            OperationPolicy::new(people.clone(), prospects::list_tool()),
        )
        .route(
            routes!(prospects::refresh_prospects),
            OperationPolicy::new(people.clone(), prospects::refresh_tool()),
        )
        .route(
            routes!(prospects::import_prospects),
            OperationPolicy::new(people.clone(), prospects::import_tool()),
        )
        .route(
            routes!(prospects::get_prospect),
            OperationPolicy::new(people.clone(), prospects::get_tool()),
        )
        .route(
            routes!(prospects::update_prospect),
            OperationPolicy::new(people.clone(), prospects::update_tool()),
        )
        .route(
            routes!(prospects::check_prospect),
            OperationPolicy::new(reading_outside, prospects::check_tool()),
        )
}

/// What to leave out, and the sites never to approach.
fn targeting_routes(people: &AccessRule) -> ModuleRouter<ModuleContext> {
    let by_a_person = people.clone().approves(APPROVED_AT);
    ModuleRouter::new()
        .route(
            routes!(targeting::get_outreach_targeting),
            OperationPolicy::new(people.clone(), targeting::get_tool()),
        )
        .route(
            routes!(targeting::save_outreach_targeting),
            OperationPolicy::new(people.clone(), targeting::save_tool()),
        )
        .route(
            routes!(targeting::list_blocked_domains),
            OperationPolicy::new(people.clone(), targeting::blocked_tool()),
        )
        .route(
            routes!(targeting::block_domains),
            OperationPolicy::new(people.clone(), targeting::block_tool()),
        )
        .route(
            routes!(targeting::unblock_domains),
            OperationPolicy::new(by_a_person, targeting::unblock_tool()),
        )
}

/// Who to write to, and who writes.
fn contact_routes(people: &AccessRule) -> ModuleRouter<ModuleContext> {
    let reading_outside = people.clone().not_in_demo(NO_OUTSIDE_SITES);
    ModuleRouter::new()
        .route(
            routes!(contacts::list_prospect_contacts),
            OperationPolicy::new(people.clone(), contacts::list_tool()),
        )
        .route(
            routes!(contacts::refresh_prospect_contacts),
            OperationPolicy::new(reading_outside, contacts::refresh_tool()),
        )
        .route(
            routes!(sender::get_outreach_sender),
            OperationPolicy::new(people.clone(), sender::get_tool()),
        )
        .route(
            routes!(sender::save_outreach_sender),
            OperationPolicy::new(people.clone(), sender::save_tool()),
        )
}

/// A pitch from its draft to the record of its sending.
fn pitch_routes(people: &AccessRule) -> ModuleRouter<ModuleContext> {
    let by_a_person = people.clone().approves(APPROVED_AT);
    let told_by_a_person = people.clone().a_person_decides_at(APPROVED_AT);
    let reading_outside = people.clone().not_in_demo(NO_OUTSIDE_SITES);
    ModuleRouter::new()
        .route(
            routes!(pitches::list_pitches),
            OperationPolicy::new(people.clone(), pitches::list_tool()),
        )
        .route(
            routes!(pitches::prepare_pitch),
            OperationPolicy::new(reading_outside, pitches::prepare_tool()),
        )
        .route(
            routes!(pitches::get_pitch),
            OperationPolicy::new(people.clone(), pitches::get_tool()),
        )
        .route(
            routes!(pitches::update_pitch),
            OperationPolicy::new(people.clone(), pitches::update_tool()),
        )
        .route(
            routes!(pitches::submit_pitch_draft),
            OperationPolicy::new(people.clone(), pitches::draft_tool()),
        )
        .route(
            routes!(writing::write_pitch),
            OperationPolicy::new(
                people.clone().not_in_demo(writing::NOT_IN_DEMO),
                writing::write_tool(),
            ),
        )
        .route(
            routes!(approval::approve_pitches),
            OperationPolicy::new(by_a_person.clone(), approval::approve_several_tool()),
        )
        .route(
            routes!(approval::approve_pitch),
            OperationPolicy::new(by_a_person, approval::approve_tool()),
        )
        .route(
            routes!(approval::get_pitch_handoff),
            OperationPolicy::new(people.clone(), approval::handoff_tool()),
        )
        .route(
            routes!(approval::record_pitch_sent),
            OperationPolicy::new(told_by_a_person, approval::sent_tool()),
        )
        .route(
            routes!(pitches::skip_pitch),
            OperationPolicy::new(people.clone(), pitches::skip_tool()),
        )
}

/// What follows a sent pitch.
fn thread_routes(people: &AccessRule) -> ModuleRouter<ModuleContext> {
    let reading_outside = people.clone().not_in_demo(NO_OUTSIDE_SITES);
    ModuleRouter::new()
        .route(
            routes!(follow_ups::get_follow_up_settings),
            OperationPolicy::new(people.clone(), follow_ups::settings_tool()),
        )
        .route(
            routes!(follow_ups::save_follow_up_settings),
            OperationPolicy::new(people.clone(), follow_ups::save_settings_tool()),
        )
        .route(
            routes!(threads::get_outreach_report),
            OperationPolicy::new(people.clone(), threads::report_tool()),
        )
        .route(
            routes!(threads::list_outreach_threads),
            OperationPolicy::new(people.clone(), threads::list_tool()),
        )
        .route(
            routes!(threads::get_outreach_thread),
            OperationPolicy::new(people.clone(), threads::get_tool()),
        )
        .route(
            routes!(threads::update_outreach_thread),
            OperationPolicy::new(people.clone(), threads::update_tool()),
        )
        .route(
            routes!(replies::record_outreach_reply),
            OperationPolicy::new(people.clone(), replies::record_tool()),
        )
        .route(
            routes!(replies::delete_outreach_reply),
            OperationPolicy::new(people.clone(), replies::delete_tool()),
        )
        .route(
            routes!(follow_ups::prepare_follow_up),
            OperationPolicy::new(people.clone(), follow_ups::follow_up_tool()),
        )
        .route(
            routes!(follow_ups::draft_outreach_reply),
            OperationPolicy::new(people.clone(), follow_ups::answer_tool()),
        )
        .route(
            routes!(threads::check_outreach_placement),
            OperationPolicy::new(reading_outside, threads::check_tool()),
        )
        .route(
            routes!(follow_ups::redirect_outreach_thread),
            OperationPolicy::new(people.clone(), follow_ups::redirect_tool()),
        )
}

/// A project of the caller's workspace, with what a question to another module needs.
pub(crate) struct Opened {
    pub(crate) scope: TenantScope,
    pub(crate) call: Call,
    pub(crate) id: ProjectId,
    pub(crate) project: Project,
}

/// Finds the project in the caller's workspace, or answers as the projects module does when it is not there.
pub(crate) async fn open(cx: &ModuleContext, caller: &Principal, id: Uuid) -> ApiResult<Opened> {
    let scope = TenantScope::of(caller);
    let call = cx.call(&caller.workspace);
    let id = ProjectId::from(id);
    let project = project(cx, &scope, &call, id).await?;
    Ok(Opened {
        scope,
        call,
        id,
        project,
    })
}
