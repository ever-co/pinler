// SPDX-License-Identifier: Apache-2.0
//! The tables of this module, as its code asks for them. Only this module reads them.
//!
//! The key of each begins with the workspace, but for the three that say to which workspace a public id, a key or a link
//! belongs. No table refers to another one of them: a workspace that moves takes its rows along table by table, and a
//! reference between two keys would stand in the way in the middle of it.

pub(crate) mod audience;
pub(crate) mod audience_route;
pub(crate) mod confirm_route;
pub(crate) mod consent_approval;
pub(crate) mod consent_detail;
pub(crate) mod consent_event;
pub(crate) mod consent_text;
pub(crate) mod key_route;
pub(crate) mod kinds;
pub(crate) mod membership;
pub(crate) mod request;
pub(crate) mod signup_key;
pub(crate) mod signup_key_audience;

#[cfg(test)]
pub(crate) mod tests;

use ever_pinler_core::name::TableName;
use ever_pinler_db::{NoPolicy, TableDecl};

pub(crate) const AUDIENCES: TableName = TableName::from_static("subscribers_audiences");
pub(crate) const AUDIENCE_ROUTES: TableName = TableName::from_static("subscribers_audience_routes");
pub(crate) const CONSENT_TEXTS: TableName = TableName::from_static("subscribers_consent_texts");
pub(crate) const CONSENT_APPROVALS: TableName =
    TableName::from_static("subscribers_consent_approvals");
pub(crate) const MEMBERSHIPS: TableName = TableName::from_static("subscribers_memberships");
pub(crate) const CONSENT_EVENTS: TableName = TableName::from_static("subscribers_consent_events");
pub(crate) const CONSENT_DETAILS: TableName = TableName::from_static("subscribers_consent_details");
pub(crate) const CONFIRM_ROUTES: TableName = TableName::from_static("subscribers_confirm_routes");
pub(crate) const SIGNUP_KEYS: TableName = TableName::from_static("subscribers_signup_keys");
pub(crate) const KEY_AUDIENCES: TableName =
    TableName::from_static("subscribers_signup_key_audiences");
pub(crate) const KEY_ROUTES: TableName = TableName::from_static("subscribers_key_routes");
pub(crate) const REQUESTS: TableName = TableName::from_static("subscribers_requests");

/// The tables in the order they are made.
pub(crate) fn declared() -> Vec<TableDecl> {
    let asked_first = |name: TableName, reason: &str| {
        TableDecl::listed(name, NoPolicy::BeforeWorkspace, reason.to_owned())
    };
    let audiences = "A public address names an audience and not its workspace. It holds ids.";
    let links = "Whoever opens a link in a mail does not know its workspace. It holds ids, days and a digest.";
    let keys = "The server of a site sends a key and no workspace. It holds ids and a digest.";
    vec![
        TableDecl::workspace(AUDIENCES).entity(audience::Entity),
        asked_first(AUDIENCE_ROUTES, audiences).entity(audience_route::Entity),
        TableDecl::workspace(CONSENT_TEXTS)
            .entity(consent_text::Entity)
            .frozen(),
        TableDecl::workspace(CONSENT_APPROVALS)
            .entity(consent_approval::Entity)
            .frozen(),
        TableDecl::workspace(MEMBERSHIPS).entity(membership::Entity),
        TableDecl::workspace(CONSENT_EVENTS)
            .entity(consent_event::Entity)
            .frozen(),
        TableDecl::workspace(CONSENT_DETAILS).entity(consent_detail::Entity),
        asked_first(CONFIRM_ROUTES, links).entity(confirm_route::Entity),
        TableDecl::workspace(SIGNUP_KEYS).entity(signup_key::Entity),
        TableDecl::workspace(KEY_AUDIENCES).entity(signup_key_audience::Entity),
        asked_first(KEY_ROUTES, keys).entity(key_route::Entity),
        TableDecl::workspace(REQUESTS).entity(request::Entity),
    ]
}
