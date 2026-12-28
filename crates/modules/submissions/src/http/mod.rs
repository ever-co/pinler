// SPDX-License-Identifier: Apache-2.0
//! The operations of the module, by group: their addresses, who may call them, and the tools agents get of them.

mod authority;
mod badge;
mod campaign;
mod campaign_copy;
mod check;
mod connection;
mod destinations;
mod distribution;
mod entries;
mod found;
mod journalists;
mod link_back;
mod listed;
mod local;
mod overview;
mod plan;
mod prepare;
mod press;
mod profile;
mod proposals;
mod ranking;
mod readiness;
mod report;
mod send;
mod share;
mod shown;
mod suggest;
mod summary;
#[cfg(test)]
mod tests;

use axum::http::header::{CACHE_CONTROL, CONTENT_SECURITY_POLICY};
use ever_pinler_core::access::{AccessRule, CredentialNeed};
use ever_pinler_core::principal::Principal;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_http::{
    ApiResult, ModuleRouter, OperationPolicy, RateClass, RequestKey, routes, with_headers,
};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::ToolPolicy;
use ever_pinler_projects_api::{ProjectId, Projects};
use uuid::Uuid;

pub(crate) use listed::pages;

/// Where a person decides about one entry: what stands in it, and what came of it. A program with a key reads this address
/// when it is refused, and no key gets the right: what they decide goes out in the name of the product.
const ENTRY_AT: &str = "/projects/{id}/submissions/entries/{submissionId}";
/// Where a person decides about the campaign, and hands out the report and the badge.
const SUBMISSIONS_AT: &str = "/projects/{id}/submissions";
/// Where a person approves a press release.
const PRESS_AT: &str = "/projects/{id}/press";

pub(crate) fn router() -> ModuleRouter<ModuleContext> {
    // Every member reads, viewers and visitors too; a viewer changes nothing. No integration key, as before.
    let people = AccessRule::signed_in().browser_too();
    // Preparing reads GitHub, which the demo does not use.
    let reading_github = people.clone().not_in_demo(prepare::NOT_IN_DEMO);
    // Asking a writing model spends the workspace's own account, which the demo does not have.
    let writing = people.clone().not_in_demo(suggest::NOT_IN_DEMO);
    let once = RequestKey::RecordAnswers { required: false };
    ModuleRouter::new()
        .route(
            routes!(destinations::search_destinations),
            OperationPolicy::new(people.clone(), destinations::search_tool()),
        )
        .route(
            routes!(destinations::get_destination),
            OperationPolicy::new(people.clone(), destinations::lookup_tool()),
        )
        .route(
            routes!(profile::get_product_profile),
            OperationPolicy::new(people.clone(), profile::get_tool()),
        )
        .route(
            routes!(profile::save_product_profile),
            OperationPolicy::new(people.clone(), profile::save_tool()),
        )
        .route(
            routes!(profile::refresh_repository_facts),
            OperationPolicy::new(reading_github.clone(), profile::facts_tool()),
        )
        .route(
            routes!(prepare::prepare_submission),
            OperationPolicy::new(reading_github.clone(), prepare::prepare_tool()).request_key(once),
        )
        .route(
            routes!(prepare::update_submission_draft),
            OperationPolicy::new(reading_github.clone(), prepare::update_tool()),
        )
        .route(
            routes!(prepare::refresh_submission),
            OperationPolicy::new(reading_github.clone(), prepare::refresh_tool()),
        )
        .route(
            routes!(suggest::suggest_submission_summary),
            OperationPolicy::new(writing, suggest::suggest_tool()),
        )
        .merge(checking_routes(&people, reading_github))
        .route(
            routes!(summary::get_submission_summary),
            OperationPolicy::new(people.clone(), summary::summary_tool()),
        )
        .route(
            routes!(authority::get_campaign_authority),
            OperationPolicy::new(people.clone(), authority::authority_tool()),
        )
        .route(
            routes!(readiness::get_submission_readiness),
            OperationPolicy::new(people.clone(), readiness::readiness_tool()),
        )
        .route(
            routes!(report::get_submission_report),
            OperationPolicy::new(people.clone(), report::report_tool()),
        )
        .route(
            routes!(overview::get_submissions_overview),
            OperationPolicy::new(people.clone(), overview::overview_tool()),
        )
        .merge(ranking_routes(&people))
        .merge(shared_routes(&people))
        .merge(press_routes(&people))
        .merge(distribution_routes(&people))
        .merge(journalist_routes(&people))
        .merge(local_routes(&people))
        .merge(connection_routes(&people))
        .merge(entry_routes(&people))
}

/// What a project prepares, decides and sends, one destination each.
fn entry_routes(people: &AccessRule) -> ModuleRouter<ModuleContext> {
    let by_a_person = people.clone().approves(ENTRY_AT);
    ModuleRouter::new()
        .route(
            routes!(entries::list_submissions),
            OperationPolicy::new(people.clone(), entries::list_tool()),
        )
        .route(
            routes!(entries::get_submission),
            OperationPolicy::new(people.clone(), entries::get_tool()),
        )
        .route(
            routes!(entries::approve_submission),
            OperationPolicy::new(by_a_person.clone(), entries::approve_tool()),
        )
        .route(
            routes!(entries::get_submission_handoff),
            OperationPolicy::new(people.clone(), entries::handoff_tool()),
        )
        .route(
            routes!(entries::record_submission_result),
            OperationPolicy::new(by_a_person, entries::result_tool()),
        )
        .route(
            routes!(entries::withdraw_submission),
            OperationPolicy::new(people.clone(), entries::withdraw_tool()),
        )
        .route(
            routes!(plan::choose_submission_plan),
            OperationPolicy::new(people.clone(), plan::plan_tool()),
        )
        .route(
            routes!(entries::skip_submission),
            OperationPolicy::new(people.clone(), entries::skip_tool()),
        )
}

/// What Pinler reads elsewhere about an entry: where it stands on the destination, and the badge or link back on the
/// product's own page.
fn checking_routes(people: &AccessRule, reading_github: AccessRule) -> ModuleRouter<ModuleContext> {
    ModuleRouter::new()
        .route(
            routes!(check::check_submission),
            OperationPolicy::new(reading_github, check::check_tool()),
        )
        .route(
            routes!(link_back::check_submission_link_back),
            OperationPolicy::new(people.clone(), link_back::link_back_tool()),
        )
}

/// The ranking of destinations, the lists it gives, what people propose to add to it and the campaign that aims at its
/// top.
fn ranking_routes(people: &AccessRule) -> ModuleRouter<ModuleContext> {
    let by_a_person = people.clone().approves(SUBMISSIONS_AT);
    proposal_routes(people)
        .route(
            routes!(ranking::recommend_destinations),
            OperationPolicy::new(people.clone(), ranking::recommend_tool()),
        )
        .route(
            routes!(ranking::list_destination_candidates),
            OperationPolicy::new(people.clone(), ranking::candidates_tool()),
        )
        .route(
            routes!(ranking::list_linked_lists),
            OperationPolicy::new(people.clone(), ranking::lists_tool()),
        )
        .route(
            routes!(found::list_found_destinations),
            OperationPolicy::new(people.clone(), found::found_tool()),
        )
        .route(
            routes!(ranking::list_submission_replacements),
            OperationPolicy::new(people.clone(), ranking::replacements_tool()),
        )
        .route(
            routes!(campaign::get_submission_campaign),
            OperationPolicy::new(people.clone(), campaign::get_tool()),
        )
        .route(
            routes!(campaign::save_submission_campaign),
            OperationPolicy::new(people.clone(), campaign::save_tool()),
        )
        .route(
            routes!(campaign::decide_campaign_target),
            OperationPolicy::new(by_a_person.clone(), campaign::decide_tool()),
        )
        .route(
            routes!(campaign::approve_campaign_targets),
            OperationPolicy::new(by_a_person, campaign::approve_all_tool()),
        )
        .route(
            routes!(campaign_copy::copy_submission_campaign),
            OperationPolicy::new(people.clone(), campaign_copy::copy_tool()),
        )
}

/// The GitHub account that sends the approved entries, and the send. Every member reads the account and sends with it;
/// only an owner connects or forgets it.
fn connection_routes(people: &AccessRule) -> ModuleRouter<ModuleContext> {
    // Sending writes on GitHub, which the demo does not use: a pull request or an issue that everybody can read, in the
    // name of the workspace.
    let sending = people.clone().not_in_demo(prepare::NOT_IN_DEMO);
    let sending = sending.a_person_decides_at(ENTRY_AT);
    let owners = AccessRule::owners()
        .account_to(connection::FOR_ACCOUNTS)
        .not_in_demo(connection::NOT_IN_DEMO)
        .browser_too();
    ModuleRouter::new()
        .route(
            routes!(connection::get_github_connection),
            OperationPolicy::new(people.clone(), connection::get_tool()),
        )
        .route(
            routes!(connection::connect_github),
            OperationPolicy::new(owners.clone(), connection::connect_tool()),
        )
        .route(
            routes!(connection::disconnect_github),
            OperationPolicy::new(owners, connection::disconnect_tool()),
        )
        .route(
            routes!(send::send_submission),
            OperationPolicy::new(sending, send::send_tool()),
        )
}

/// The destinations the people of a workspace propose for the catalog.
fn proposal_routes(people: &AccessRule) -> ModuleRouter<ModuleContext> {
    ModuleRouter::new()
        .route(
            routes!(proposals::list_destination_proposals),
            OperationPolicy::new(people.clone(), proposals::list_tool()),
        )
        .route(
            routes!(proposals::propose_destination),
            OperationPolicy::new(people.clone(), proposals::propose_tool()),
        )
        .route(
            routes!(proposals::remove_destination_proposal),
            OperationPolicy::new(people.clone(), proposals::remove_tool()),
        )
}

/// The business on local directories: its details, the listings the person added and their reads.
fn local_routes(people: &AccessRule) -> ModuleRouter<ModuleContext> {
    ModuleRouter::new()
        .route(
            routes!(local::get_local_listings),
            OperationPolicy::new(people.clone(), local::get_tool()),
        )
        .route(
            routes!(local::save_business_details),
            OperationPolicy::new(people.clone(), local::save_business_tool()),
        )
        .route(
            routes!(local::add_local_listing),
            OperationPolicy::new(people.clone(), local::add_tool()),
        )
        .route(
            routes!(local::check_local_listings),
            OperationPolicy::new(people.clone(), local::check_tool()),
        )
        .route(
            routes!(local::remove_local_listing),
            OperationPolicy::new(people.clone(), local::remove_tool()),
        )
}

/// Where a press release goes and the pages where it went live.
fn distribution_routes(people: &AccessRule) -> ModuleRouter<ModuleContext> {
    ModuleRouter::new()
        .route(
            routes!(distribution::get_press_distribution),
            OperationPolicy::new(people.clone(), distribution::get_tool()),
        )
        .route(
            routes!(distribution::add_press_pickup),
            OperationPolicy::new(people.clone(), distribution::add_tool()),
        )
        .route(
            routes!(distribution::check_press_pickups),
            OperationPolicy::new(people.clone(), distribution::check_tool()),
        )
        .route(
            routes!(distribution::remove_press_pickup),
            OperationPolicy::new(people.clone(), distribution::remove_tool()),
        )
}

/// The journalists who wrote news articles, read from the articles' own pages.
fn journalist_routes(people: &AccessRule) -> ModuleRouter<ModuleContext> {
    ModuleRouter::new().route(
        routes!(journalists::find_journalists),
        OperationPolicy::new(people.clone(), journalists::find_tool()),
    )
}

/// The press releases of a product, from the draft to the text to paste elsewhere.
fn press_routes(people: &AccessRule) -> ModuleRouter<ModuleContext> {
    let by_a_person = people.clone().approves(PRESS_AT);
    ModuleRouter::new()
        .route(
            routes!(press::list_press_releases),
            OperationPolicy::new(people.clone(), press::list_tool()),
        )
        .route(
            routes!(press::create_press_release),
            OperationPolicy::new(people.clone(), press::create_tool()),
        )
        .route(
            routes!(press::get_press_release),
            OperationPolicy::new(people.clone(), press::get_tool()),
        )
        .route(
            routes!(press::update_press_release),
            OperationPolicy::new(people.clone(), press::update_tool()),
        )
        .route(
            routes!(press::approve_press_release),
            OperationPolicy::new(by_a_person, press::approve_tool()),
        )
        .route(
            routes!(press::archive_press_release),
            OperationPolicy::new(people.clone(), press::archive_tool()),
        )
        .route(
            routes!(press::restore_press_release),
            OperationPolicy::new(people.clone(), press::restore_tool()),
        )
        .route(
            routes!(press::export_press_release),
            OperationPolicy::new(people.clone(), press::export_tool()),
        )
}

/// The links a project hands out, the read-only report and the listing badge, with the public reads they open.
fn shared_routes(people: &AccessRule) -> ModuleRouter<ModuleContext> {
    let unstored = [(CACHE_CONTROL, "private, no-store")];
    let by_a_person = people.clone().approves(SUBMISSIONS_AT);
    let sharing = by_a_person.clone().account_to("share the results report");
    let publishing = by_a_person.account_to("publish a listing badge");
    let by_link = AccessRule::link(crate::links::REPORT);
    let nobody = AccessRule::anyone().credential(CredentialNeed::None);
    // The reasons stand in contracts/tools/exemptions.json, word for word.
    let reader =
        ToolPolicy::exempt("Read with a share token by a client outside the owner workspace.");
    let evidence = ToolPolicy::exempt("Read by anyone who follows a badge, without a workspace.");
    let image = ToolPolicy::exempt("Loaded as an image by a README or a website.");
    let image_headers = [
        (CACHE_CONTROL, badge::IMAGE_KEPT),
        (CONTENT_SECURITY_POLICY, badge::IMAGE_POLICY),
    ];
    ModuleRouter::new()
        .route(
            routes!(share::get_submission_report_share),
            OperationPolicy::new(people.clone(), share::status_tool()),
        )
        .route(
            with_headers(routes!(share::share_submission_report), unstored.clone()),
            OperationPolicy::new(sharing, share::share_tool()),
        )
        .route(
            routes!(share::revoke_submission_report_share),
            OperationPolicy::new(people.clone(), share::revoke_tool()),
        )
        .route(
            with_headers(routes!(share::get_shared_submission_report), unstored),
            OperationPolicy::new(by_link, reader).rate(RateClass::Attempt),
        )
        .route(
            routes!(badge::get_listing_badge),
            OperationPolicy::new(people.clone(), badge::status_tool()),
        )
        .route(
            routes!(badge::enable_listing_badge),
            OperationPolicy::new(publishing, badge::enable_tool()),
        )
        .route(
            routes!(badge::disable_listing_badge),
            OperationPolicy::new(people.clone(), badge::disable_tool()),
        )
        .route(
            with_headers(
                routes!(badge::get_listing_badge_evidence),
                [(CACHE_CONTROL, "no-store")],
            ),
            OperationPolicy::new(nobody.clone(), evidence),
        )
        .route(
            with_headers(routes!(badge::get_listing_badge_image), image_headers),
            // Its address has 22 random characters, which nobody guesses. An image stands on the pages of others, and
            // the visitors of one office who see it have not tried to sign in.
            OperationPolicy::new(nobody, image),
        )
}

/// A project of the caller's workspace, with a transaction in that workspace.
pub(crate) struct Opened {
    pub(crate) txn: TenantTxn,
    pub(crate) project: ProjectId,
}

/// Finds the project in the caller's workspace, or answers as the projects module does when it is not there.
pub(crate) async fn open(cx: &ModuleContext, caller: &Principal, id: Uuid) -> ApiResult<Opened> {
    let scope = TenantScope::of(caller);
    let projects = cx.service::<dyn Projects>(&scope).await?;
    let call = cx.call(&caller.workspace);
    let project = ProjectId::from(id);
    projects.find(&call, project).await??;
    let txn = cx.txn(&scope).await?;
    Ok(Opened { txn, project })
}
