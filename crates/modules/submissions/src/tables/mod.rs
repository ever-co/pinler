// SPDX-License-Identifier: Apache-2.0
//! The tables of this module, as its code asks for them. Only this module reads them; references run only between them.

pub(crate) mod business;
pub(crate) mod campaign;
pub(crate) mod entry;
pub(crate) mod event;
pub(crate) mod found;
pub(crate) mod kinds;
pub(crate) mod link;
pub(crate) mod local_listing;
pub(crate) mod look;
pub(crate) mod pickup;
pub(crate) mod profile;
pub(crate) mod proposal;
pub(crate) mod release;
pub(crate) mod target;

use ever_pinler_core::name::TableName;
use ever_pinler_db::{NoPolicy, TableDecl};

/// The tables in the order they are made: a table comes after every table it refers to.
pub(crate) fn declared() -> Vec<TableDecl> {
    let table = |name: &'static str| TableDecl::workspace(TableName::from_static(name));
    vec![
        table("submissions_profiles").entity(profile::Entity),
        table("submissions_entries").entity(entry::Entity),
        table("submissions_events").entity(event::Entity),
        TableDecl::listed(
            TableName::from_static("submissions_links"),
            NoPolicy::BeforeWorkspace,
            "It names the project a shared report or a listing badge opens to whoever holds only the link.",
        )
        .entity(link::Entity),
        table("submissions_campaigns").entity(campaign::Entity),
        table("submissions_campaign_targets").entity(target::Entity),
        table("submissions_press_releases").entity(release::Entity),
        table("submissions_found").entity(found::Entity),
        table("submissions_looks").entity(look::Entity),
        table("submissions_businesses").entity(business::Entity),
        table("submissions_local_listings").entity(local_listing::Entity),
        table("submissions_press_pickups").entity(pickup::Entity),
        table("submissions_proposals").entity(proposal::Entity),
    ]
}
