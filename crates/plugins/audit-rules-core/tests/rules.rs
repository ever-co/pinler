// SPDX-License-Identifier: Apache-2.0
//! The rules against made-up pages: the suite of the contract, and what each rule finds.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first answer that is not as it set it up"
)]

use std::collections::BTreeSet;
use std::sync::Arc;

use ever_pinler_audit_rule_api::testing::{conformance, sample};
use ever_pinler_audit_rule_api::{AuditRules, Issue, PageCheck, Reach};
use ever_pinler_core::contract::Nothing;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::plugin::{Plugin, registration_problems};
use ever_pinler_plugin_audit_rules_core::{CoreRules, Rules};
use ever_pinler_test_utils::{call_in, two_workspaces};

struct Bench;

impl conformance::Bench for Bench {
    fn rules(&self) -> Arc<dyn AuditRules> {
        Arc::new(Rules)
    }
}

fn call() -> ever_pinler_core::contract::Call {
    let [acme, _] = two_workspaces();
    call_in(&acme)
}

#[tokio::test]
async fn it_keeps_the_rules_of_a_rule_plugin() {
    conformance::plugin(&Bench).await;
}

#[test]
fn the_manifest_is_sound_and_matches_what_is_registered() {
    let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
    assert_eq!(
        CoreRules.manifest().problems(&platform),
        Vec::<String>::new()
    );
    assert_eq!(registration_problems(&CoreRules), Vec::<String>::new());
}

#[tokio::test]
async fn the_book_holds_forty_rules_and_more() {
    let book = Rules.describe(&call(), Nothing {}).await.expect("a book");
    let pages = book
        .rules
        .iter()
        .filter(|rule| rule.reach == Reach::Page)
        .count();
    let site = book
        .rules
        .iter()
        .filter(|rule| rule.reach == Reach::Site)
        .count();
    assert!(book.rules.len() >= 40, "{} rules", book.rules.len());
    assert!(
        pages >= 30 && site >= 15,
        "{pages} page rules, {site} site rules"
    );
}

async fn page_rules(page: ever_pinler_audit_rule_api::Page) -> BTreeSet<String> {
    let found = Rules
        .check_page(&call(), PageCheck { page })
        .await
        .expect("issues");
    found.issues.into_iter().map(|issue| issue.rule).collect()
}

fn named(rules: &[&str]) -> BTreeSet<String> {
    rules.iter().map(|rule| (*rule).to_owned()).collect()
}

#[tokio::test]
async fn a_good_page_has_no_issue() {
    assert_eq!(
        page_rules(sample::good_page("/boots", "Boots", &["/"])).await,
        BTreeSet::new()
    );
}

#[tokio::test]
async fn a_poor_page_gets_every_fault_named() {
    let found = page_rules(sample::poor_page("/poor")).await;
    let expected = named(&[
        "redirect-chain",
        "redirect-temporary",
        "noindex",
        "title-missing",
        "description-several",
        "description-too-short",
        "h1-missing",
        "heading-empty",
        "language-missing",
        "link-without-text",
        "links-nofollow-inside",
        "image-without-description",
        "image-without-size",
        "structured-data-broken",
        "hreflang-invalid",
        "hreflang-no-self",
        "viewport-missing",
    ]);
    assert_eq!(found, expected);
}

#[tokio::test]
async fn pages_that_do_not_work_say_why() {
    let missing = page_rules(sample::missing_page("/gone")).await;
    assert_eq!(missing, named(&["page-client-error"]));
    let silent = Rules
        .check_page(
            &call(),
            PageCheck {
                page: sample::silent_page("/silent"),
            },
        )
        .await
        .expect("issues");
    let issue: &Issue = silent.issues.first().expect("an issue");
    assert_eq!(
        (issue.rule.as_str(), issue.evidence.as_str()),
        ("page-no-answer", "The server did not answer in time.")
    );
}

#[tokio::test]
async fn the_site_rules_compare_pages() {
    let found = Rules
        .check_site(&call(), sample::site())
        .await
        .expect("issues");
    let said: BTreeSet<(String, String)> = found
        .issues
        .iter()
        .map(|issue| (issue.rule.clone(), issue.address.path().to_owned()))
        .collect();
    let expected: BTreeSet<(String, String)> = [
        ("title-duplicate", "/boots"),
        ("title-duplicate", "/copy"),
        ("description-duplicate", "/boots"),
        ("description-duplicate", "/copy"),
        ("content-duplicate", "/boots"),
        ("content-duplicate", "/copy"),
        ("page-orphan", "/orphan"),
        ("link-broken", "/"),
        ("link-broken", "/boots"),
        ("link-broken", "/poor"),
        ("link-to-redirect", "/"),
        ("page-one-link", "/boots"),
        ("page-one-link", "/copy"),
        ("sitemap-redirect", "/poor"),
        ("sitemap-missing-page", "/copy"),
        ("robots-no-sitemap", "/robots.txt"),
    ]
    .into_iter()
    .map(|(rule, path)| (rule.to_owned(), path.to_owned()))
    .collect();
    assert_eq!(said, expected);
    let broken = found
        .issues
        .iter()
        .find(|issue| issue.rule == "link-broken" && issue.address.path() == "/");
    let broken = broken.expect("a broken link");
    assert_eq!(
        broken.evidence,
        "It links to https://shop.example.com/gone, and it answers HTTP 404."
    );
}
