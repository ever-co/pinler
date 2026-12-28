// SPDX-License-Identifier: Apache-2.0
//! The research a person without any account can do: it reads a page somebody pasted, or up to 50 pages of the project's
//! own site, and says what is wrong with them, why, and what to do.
//!
//! A live audit begins at the start page, goes on with the pages the sitemaps list when a person asked for them, and
//! then with the links it found. It stops at [`AuditLimits`], keeps every whole page it has by then, and says in the
//! row of its pages how far it came and why it went no further. When page rules could not run, one more row names
//! their plugins. Pages are read through `ever_pinler_page_reader`: only on the
//! project's own site, only where its robots file allows it, and never at a private address.
//!
//! What it finds is what the audit of the old app found, row by row, so saved audits, reports and comparisons go on.

mod coverage;
mod evidence;
mod input;
mod live;
mod page;
mod provider;
mod served;

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::name::PluginId;
use ever_pinler_page_rule_api::{OPT_IN_LIST, PageRules};
use ever_pinler_plugin_api::manifest::{Manifest, Offer};
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use ever_pinler_plugin_api::settings::{Choices, Field};
use ever_pinler_plugin_api::{Capability, HostRule, Version};
use ever_pinler_research_provider_api::ResearchProvider;

pub use evidence::AuditLimits;
pub use provider::SiteAudit;

/// The name saved runs, schedules and reports know it by.
pub const STORED_AS: &str = "page-audit";
/// Its one kind of research.
pub const AUDIT: &str = "audit";
/// The most pages one audit reads.
pub const MOST_PAGES: u8 = 50;

/// The plugin around [`SiteAudit`].
#[derive(Debug, Clone, Copy, Default)]
pub struct ResearchPageAudit;

fn fields() -> Vec<Field> {
    let discovery = Choices::plain(&[input::LINKS, input::SITEMAPS]);
    let rules = Choices::FromHost(OPT_IN_LIST.to_owned());
    vec![
        Field::text("url", "Starting URL").says_optional(),
        Field::textarea("html", "HTML snapshot (optional)"),
        Field::whole_number("maxPages", "Maximum pages (1–50)", 1, i32::from(MOST_PAGES)),
        Field::select("discovery", "Page discovery", discovery),
        Field::text("sitemapUrl", "Sitemap URL (optional)").says_optional(),
        Field::select("pageRule", "Optional page rule", rules),
    ]
}

#[async_trait]
impl Plugin for ResearchPageAudit {
    fn manifest(&self) -> Manifest {
        let description = "Inspect public pages, optionally using XML sitemaps for discovery, or analyze a saved HTML \
                           snapshot.";
        let audit = Offer::new(AUDIT, description)
            .fields(fields())
            .sample_fields(&["html"]);
        Manifest::plugin(
            PluginId::from_static("ever.research.page-audit"),
            "Site audit",
            "Reads the pages of a site, or one pasted page, and says what is wrong with them. It needs no account.",
            Version::new(0, 1, 0),
        )
        .stored_as(STORED_AS)
        .offers::<dyn ResearchProvider>(vec![audit])
        .uses::<dyn PageRules>()
        .capability(Capability::Http(vec![HostRule::ProjectSite]))
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn ResearchProvider>(|host| Ok(Arc::new(SiteAudit::new(host))));
    }
}
