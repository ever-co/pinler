// SPDX-License-Identifier: Apache-2.0
//! Agency reports: how the answers of several clients cite sources, in one report.
//!
//! An agency makes a report in a project of its own and hands its clients an invitation code. A client approves in its
//! own project, under a label it chooses, and can withdraw that at any time. The report then counts the client's
//! answers in the eight buckets and shows nothing else of it. A link opens chosen sources of the report to a reader
//! without an account.
//!
//! An approval counts while it is not withdrawn and its project still belongs to the workspace that gave it, and a
//! report opens while its project still belongs to the agency. Both are asked at every read.

mod clients;
mod coverage;
mod links;
mod owners;
mod shared;
mod store;
pub(crate) mod tables;
mod tools;

use axum::http::header::CACHE_CONTROL;
use ever_pinler_core::access::AccessRule;
use ever_pinler_http::{ModuleRouter, OperationPolicy, RateClass, routes, with_headers};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{ToolNote, ToolPolicy};

pub(crate) use links::AgencyLinks;

/// What every summary that opens nothing reads, whether the report is missing, somebody else's, or its link is wrong,
/// ended or replaced.
const UNAVAILABLE: &str = "Agency report is unavailable.";
/// The most sources of a report.
const MOST_SOURCES: usize = 20;
/// No answer about an agency report is kept anywhere on the way.
const NEVER_KEPT: [(axum::http::HeaderName, &str); 1] = [(CACHE_CONTROL, "private, no-store")];

/// Where a person says what a client may read, and who may read a report. A program with a key reads this address when it is
/// refused, and no key gets the right: others read what they share.
const AGENCY_AT: &str = "/projects/{id}/agency-reports";

/// Whoever is signed in reads. Making a report, inviting, approving and sharing take an account. No integration key
/// reaches these routes.
pub(crate) fn router() -> ModuleRouter<ModuleContext> {
    let people = AccessRule::signed_in().browser_too();
    let sharing = people.clone().account_to("share agency reports");
    let read = |tool: ToolNote| OperationPolicy::new(people.clone(), tool);
    let share = |tool: ToolNote| OperationPolicy::new(sharing.clone(), tool);
    let by_a_person = sharing.clone().approves(AGENCY_AT);
    let agency = ModuleRouter::new()
        .route(
            with_headers(routes!(owners::list_agency_reports), NEVER_KEPT),
            read(tools::list_reports()),
        )
        .route(
            with_headers(routes!(owners::create_agency_report), NEVER_KEPT),
            share(tools::create_report()),
        )
        .route(
            with_headers(routes!(owners::issue_agency_invitation), NEVER_KEPT),
            share(tools::issue_invitation()),
        )
        .route(
            with_headers(routes!(owners::revoke_agency_invitation), NEVER_KEPT),
            share(tools::revoke_invitation()),
        )
        .route(
            with_headers(routes!(owners::list_agency_sources), NEVER_KEPT),
            read(tools::list_sources()),
        )
        .route(
            with_headers(routes!(owners::issue_agency_share), NEVER_KEPT),
            OperationPolicy::new(by_a_person.clone(), tools::issue_share()),
        )
        .route(
            with_headers(routes!(owners::revoke_agency_share), NEVER_KEPT),
            share(tools::revoke_share()),
        )
        .route(
            with_headers(routes!(owners::get_agency_coverage), NEVER_KEPT),
            read(tools::get_coverage()),
        );
    let clients = ModuleRouter::new()
        .route(
            with_headers(routes!(clients::preview_agency_invitation), NEVER_KEPT),
            share(tools::preview_invitation()),
        )
        .route(
            with_headers(routes!(clients::approve_agency_source), NEVER_KEPT),
            OperationPolicy::new(by_a_person, tools::approve_source()),
        )
        .route(
            with_headers(routes!(clients::list_project_agency_approvals), NEVER_KEPT),
            read(tools::list_approvals()),
        )
        .route(
            with_headers(routes!(clients::withdraw_agency_approval), NEVER_KEPT),
            share(tools::withdraw_approval()),
        );
    // The reason stands in contracts/tools/exemptions.json, word for word.
    let reader =
        ToolPolicy::exempt("Read with a share token by a client outside the owner workspace.");
    let by_link = AccessRule::link(links::SHARED);
    agency.merge(clients).route(
        with_headers(routes!(shared::get_shared_agency_coverage), NEVER_KEPT),
        OperationPolicy::new(by_link, reader).rate(RateClass::Attempt),
    )
}
