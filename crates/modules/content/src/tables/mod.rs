// SPDX-License-Identifier: Apache-2.0
//! The tables of this module, as its code asks for them. Only this module reads them; references run only between them.

pub(crate) mod article;
pub(crate) mod delivery;
pub(crate) mod headline;
pub(crate) mod kinds;
pub(crate) mod settings;
pub(crate) mod site;
pub(crate) mod tool_job;
pub(crate) mod version;
pub(crate) mod webhook;
pub(crate) mod writing_job;

use ever_pinler_core::name::TableName;
use ever_pinler_db::TableDecl;

/// The tables in the order they are made: a table comes after every table it refers to.
pub(crate) fn declared() -> Vec<TableDecl> {
    let table = |name: &'static str| TableDecl::workspace(TableName::from_static(name));
    vec![
        table("content_settings").entity(settings::Entity),
        table("content_headlines").entity(headline::Entity),
        table("content_articles").entity(article::Entity),
        table("content_article_versions").entity(version::Entity),
        table("content_writing_jobs").entity(writing_job::Entity),
        table("content_tool_jobs").entity(tool_job::Entity),
        table("content_sites").entity(site::Entity),
        table("content_webhooks").entity(webhook::Entity),
        table("content_deliveries").entity(delivery::Entity),
    ]
}
