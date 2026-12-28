// SPDX-License-Identifier: Apache-2.0
//! The rules of the site audit that every installation has.
//!
//! Each rule says what it finds, why it matters and how to fix it ([`book`]). Rules that look at one page run as soon
//! as the page is read ([`page`]); rules that compare pages run once after the crawl ([`site`]). None of them calls
//! out: they read only what the crawl found.

mod book;
mod page;
mod site;
mod words;

use std::sync::Arc;

use ever_pinler_audit_rule_api::{AuditRules, Found, PageCheck, RuleBook, SiteCheck};
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, Nothing};
use ever_pinler_core::name::PluginId;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct CoreRules;

#[async_trait]
impl Plugin for CoreRules {
    fn manifest(&self) -> Manifest {
        Manifest::plugin(
            PluginId::from_static("ever.audit-rules.core"),
            "Site audit rules",
            "Finds problems of pages and sites: answers, redirects, indexing, titles, headings, text, links, images, languages and sitemaps.",
            Version::new(0, 1, 0),
        )
        .provides::<dyn AuditRules>()
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn AuditRules>(|_| Ok(Arc::new(Rules)));
    }
}

/// The rules themselves, without the plugin around them.
#[derive(Debug, Clone, Copy, Default)]
pub struct Rules;

#[async_trait]
impl AuditRules for Rules {
    async fn describe(&self, _: &Call, _: Nothing) -> Answer<RuleBook> {
        Ok(book::book())
    }

    async fn check_page(&self, _: &Call, check: PageCheck) -> Answer<Found> {
        Ok(Found {
            issues: page::check(&check.page),
        })
    }

    async fn check_site(&self, _: &Call, check: SiteCheck) -> Answer<Found> {
        Ok(Found {
            issues: site::check(&check),
        })
    }
}
