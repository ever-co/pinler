// SPDX-License-Identifier: Apache-2.0
//! The tables of this module, as its code asks for them. Only this module reads them; references run only between them.

pub(crate) mod days;
pub(crate) mod kinds;
pub(crate) mod setup;
pub(crate) mod work;

use ever_pinler_core::name::TableName;
use ever_pinler_db::TableDecl;

use self::days::{day_state, search_day, search_total, visit_day};
use self::setup::{brand_term, connection};
use self::work::{import, index_state, quota_day};
use crate::social::tables::{budget, post, profile, reading};

/// The tables in the order they are made: a table comes after every table it refers to.
pub(crate) fn declared() -> Vec<TableDecl> {
    let table = |name: &'static str| TableDecl::workspace(TableName::from_static(name));
    vec![
        table("site_data_connections").entity(connection::Entity),
        table("site_data_day_states").entity(day_state::Entity),
        table("site_data_search_days").entity(search_day::Entity),
        table("site_data_search_totals").entity(search_total::Entity),
        table("site_data_visit_days").entity(visit_day::Entity),
        table("site_data_index_states").entity(index_state::Entity),
        table("site_data_quota_days").entity(quota_day::Entity),
        table("site_data_imports").entity(import::Entity),
        table("site_data_brand_terms").entity(brand_term::Entity),
        table("site_data_social_profiles").entity(profile::Entity),
        table("site_data_social_readings").entity(reading::Entity),
        table("site_data_social_posts").entity(post::Entity),
        table("site_data_social_budgets").entity(budget::Entity),
    ]
}

#[cfg(test)]
pub(crate) mod tests;
