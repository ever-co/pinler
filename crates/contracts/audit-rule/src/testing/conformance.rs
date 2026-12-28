// SPDX-License-Identifier: Apache-2.0
//! What every plugin of rules holds to.
//!
//! ```ignore
//! #[tokio::test]
//! async fn it_keeps_the_rules_of_a_rule_plugin() {
//!     conformance::plugin(&CoreBench).await;
//! }
//! ```

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ever_pinler_core::contract::{Call, Contract, Nothing};
use ever_pinler_test_utils::{call_in, two_workspaces};

use super::sample;
use crate::{AuditRules, Found, Issue, PageCheck, Reach, Rule, RuleBook};

/// What a suite needs of the plugin it tests.
pub trait Bench: Send + Sync {
    /// The plugin under test.
    fn rules(&self) -> Arc<dyn AuditRules>;
}

fn call() -> Call {
    let [acme, _] = two_workspaces();
    call_in(&acme)
}

/// Everything below, one after the other.
pub async fn plugin(bench: &impl Bench) {
    let book = the_book_reads_well(bench).await;
    pages_get_issues_of_the_book(bench, &book).await;
    the_site_gets_issues_of_the_book(bench, &book).await;
    the_same_input_gets_the_same_issues(bench).await;
    it_answers_the_same_through_json(bench).await;
}

/// Every rule has an id in lower case with dashes, each once, and a title, a reason and a fix written as sentences.
pub async fn the_book_reads_well(bench: &impl Bench) -> RuleBook {
    let book = bench
        .rules()
        .describe(&call(), Nothing {})
        .await
        .expect("a book of rules");
    assert!(!book.rules.is_empty(), "a plugin of rules has rules");
    let mut ids = HashSet::new();
    for rule in &book.rules {
        let id = &rule.id;
        assert!(ids.insert(id.clone()), "{id} is in the book twice");
        let is_named = id
            .chars()
            .all(|letter| letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == '-');
        assert!(
            is_named && !id.starts_with('-') && !id.ends_with('-'),
            "{id} is no id in lower case with dashes"
        );
        for (name, text) in [
            ("title", &rule.title),
            ("why", &rule.why),
            ("fix", &rule.fix),
        ] {
            assert!(
                text.ends_with('.'),
                "the {name} of {id} is no sentence: {text}"
            );
            assert!(
                !text.contains('\u{2014}'),
                "the {name} of {id} has an em dash"
            );
        }
    }
    book
}

fn rules_of(book: &RuleBook) -> HashMap<&str, &Rule> {
    book.rules
        .iter()
        .map(|rule| (rule.id.as_str(), rule))
        .collect()
}

fn keeps_the_book(found: &Found, book: &RuleBook, reach: Reach) {
    let rules = rules_of(book);
    let mut keys = HashSet::new();
    for issue in &found.issues {
        let rule = rules.get(issue.rule.as_str());
        let rule = rule.unwrap_or_else(|| panic!("{} is no rule of the book", issue.rule));
        assert_eq!(
            rule.reach, reach,
            "{} is found in the wrong check",
            issue.rule
        );
        assert_eq!(
            issue.severity, rule.severity,
            "{} changed its severity",
            issue.rule
        );
        assert!(
            !issue.evidence.trim().is_empty(),
            "{} says no evidence",
            issue.rule
        );
        assert!(
            keys.insert(issue.key()),
            "{} is found twice: {:?}",
            issue.rule,
            issue.key()
        );
    }
}

/// The issues of each page name rules of the book that look at one page, on that page, each once.
pub async fn pages_get_issues_of_the_book(bench: &impl Bench, book: &RuleBook) {
    let rules = bench.rules();
    for page in sample::pages() {
        let address = page.address.clone();
        let found = rules
            .check_page(&call(), PageCheck { page })
            .await
            .expect("issues");
        keeps_the_book(&found, book, Reach::Page);
        let elsewhere = found.issues.iter().find(|issue| issue.address != address);
        assert!(
            elsewhere.is_none(),
            "an issue of {address} names another page: {elsewhere:?}"
        );
    }
    let poor = sample::poor_page("/poor");
    let found = rules
        .check_page(&call(), PageCheck { page: poor })
        .await
        .expect("issues");
    assert!(
        found.issues.len() >= 3,
        "a page with many faults gets issues, here {}",
        found.issues.len()
    );
}

/// The issues of the site name rules of the book that compare pages, each once, on pages of the site.
pub async fn the_site_gets_issues_of_the_book(bench: &impl Bench, book: &RuleBook) {
    let site = sample::site();
    let addresses: HashSet<String> = site
        .pages
        .iter()
        .flat_map(|page| [page.address.to_string(), page.asked.to_string()])
        .chain(site.sitemaps.iter().map(|list| list.address.to_string()))
        .chain(site.robots.iter().map(|robots| robots.address.to_string()))
        .chain([sample::address("/").to_string()])
        .collect();
    let found = bench
        .rules()
        .check_site(&call(), site)
        .await
        .expect("issues");
    keeps_the_book(&found, book, Reach::Site);
    let strange = found
        .issues
        .iter()
        .find(|issue| !addresses.contains(issue.address.as_str()));
    assert!(
        strange.is_none(),
        "an issue names a page outside the site: {strange:?}"
    );
}

/// A rule calls nobody, so the same input gets the same issues in the same order.
pub async fn the_same_input_gets_the_same_issues(bench: &impl Bench) {
    let rules = bench.rules();
    let once = rules
        .check_site(&call(), sample::site())
        .await
        .expect("issues");
    let again = rules
        .check_site(&call(), sample::site())
        .await
        .expect("issues");
    assert_eq!(once, again);
}

/// The JSON form gives the same answers, so the plugin may run in another process.
pub async fn it_answers_the_same_through_json(bench: &impl Bench) {
    let endpoint = <dyn AuditRules as Contract>::endpoint(bench.rules());
    let remote = <dyn AuditRules as Contract>::remote(endpoint);
    let direct = bench.rules();
    let book = remote.describe(&call(), Nothing {}).await.expect("a book");
    assert_eq!(
        book,
        direct.describe(&call(), Nothing {}).await.expect("a book")
    );
    let page = || PageCheck {
        page: sample::poor_page("/poor"),
    };
    let through: Vec<Issue> = remote
        .check_page(&call(), page())
        .await
        .expect("issues")
        .issues;
    assert_eq!(
        through,
        direct
            .check_page(&call(), page())
            .await
            .expect("issues")
            .issues
    );
    let through = remote
        .check_site(&call(), sample::site())
        .await
        .expect("issues");
    assert_eq!(
        through,
        direct
            .check_site(&call(), sample::site())
            .await
            .expect("issues")
    );
}
