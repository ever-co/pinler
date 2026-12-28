// SPDX-License-Identifier: Apache-2.0
//! What every rule of a site audit looks at: one [`Page`] as the crawl read it.
//!
//! The crawler writes these facts and the rules read them, so both meet in this crate. A fact is what the site said or
//! what was measured, never a judgement: whether a title is too long is the business of a rule.

#[cfg(feature = "testing")]
pub mod testing;

mod document;
mod page;
mod rule;
mod site;

pub use document::{
    Alternate, Canonical, Document, Heading, Image, Link, Named, Part, PartKind, Place, RobotsMark,
    StructuredData, Text, WrittenIn,
};
pub use page::{Answer, FoundBy, Hop, Outcome, Page, Trouble};
pub use rule::{Found, Group, Issue, Reach, Rule, RuleBook, Severity};
pub use site::{
    Language, ListKind, PageCheck, RobotsFile, SiteBuilder, SiteCheck, SitePage, SitemapList,
    same_page,
};

use ever_pinler_core::contract;
use ever_pinler_core::contract::Nothing;

contract! {
    /// The rules of a site audit. Every plugin that fills it adds rules of its own, and an audit asks all of them.
    ///
    /// A rule looks only at what the crawl found: it calls nobody and reads no secret, so the same input always gets
    /// the same issues. An issue names a rule of the plugin's own book with the severity it has there, the page it was
    /// found on and, where one rule finds several things on one page, the part that tells them apart.
    pub trait AuditRules = "audit.rule" @ 1, Contribution {
        /// The rules, with what each finds, why it matters and how to fix it.
        fn describe(Nothing) -> RuleBook as "describe", resend Safe;
        /// Checks one page, as soon as it is read.
        fn check_page(PageCheck) -> Found as "check-page", resend Safe;
        /// Checks the whole site, after its crawl.
        fn check_site(SiteCheck) -> Found as "check-site", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn address(text: &str) -> url::Url {
        url::Url::parse(text).expect("an address")
    }

    #[test]
    fn a_page_is_written_in_plain_words_and_read_back() {
        let mut page = Page::unanswered(address("https://example.com/a"), FoundBy::Link, Some(2));
        page.outcome = Outcome::Redirected;
        page.redirects.push(Hop {
            address: address("https://example.com/a"),
            status: 301,
        });
        let written = serde_json::to_value(&page).expect("written");
        assert_eq!(written["found_by"], "link");
        assert_eq!(written["outcome"], "redirected");
        assert_eq!(written["redirects"][0]["status"], 301);
        let read: Page = serde_json::from_value(written).expect("read");
        assert_eq!(read, page);
    }

    #[test]
    fn marks_say_what_a_page_asks_of_crawlers() {
        let mark = |words: &[&str]| RobotsMark {
            crawler: "robots".to_owned(),
            words: words.iter().map(|word| (*word).to_owned()).collect(),
            written_in: WrittenIn::Page,
        };
        assert!(mark(&["noindex", "follow"]).keeps_out());
        assert!(!mark(&["noindex", "follow"]).follows_none());
        assert!(mark(&["none"]).keeps_out() && mark(&["none"]).follows_none());
        assert!(!mark(&["nosnippet"]).keeps_out());
    }
}
