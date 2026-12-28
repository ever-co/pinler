// SPDX-License-Identifier: Apache-2.0
//! The rule finds on every page of the old tests what the old rule found there, field by field.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::sync::Arc;

use ever_pinler_page_rule_api::testing::conformance::{self, Case, found_by, sample_page};
use ever_pinler_page_rule_api::{PageMethod, PageRuleBook, PageRules, RulePage};
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::Plugin as _;
use ever_pinler_plugin_rule_structured_page::{RULE, StructuredPage};
use ever_pinler_research_provider_api::{Observed, RunResult};
use ever_pinler_test_utils::{call_in, two_workspaces};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct OldTests {
    tests: Vec<OldTest>,
}

#[derive(Deserialize)]
struct OldTest {
    name: Value,
    calls: Vec<OldCall>,
}

#[derive(Deserialize)]
struct OldCall {
    input: Value,
    exchanges: Vec<Value>,
    output: Option<RunResult>,
}

struct Bench;

impl conformance::Bench for Bench {
    fn rules(&self) -> Arc<dyn PageRules> {
        Arc::new(StructuredPage)
    }

    fn manifest(&self) -> Manifest {
        StructuredPage.manifest()
    }

    /// The audits of the old tests that ran the rule or left it out, each with the page they judged.
    fn cases(&self) -> Vec<Case> {
        let file = include_str!("../../../../tests/golden/extensions/old-structured-page.json");
        let old: OldTests = serde_json::from_str(file).expect("the old tests");
        let calls = old.tests.into_iter().flat_map(|test| {
            let name = test.name.to_string();
            test.calls.into_iter().map(move |call| (name.clone(), call))
        });
        let cases = calls.filter_map(|(name, call)| {
            let audit = call.output?;
            let input = &call.input[1];
            let pasted = input["html"].as_str();
            let fetched = call.exchanges.last();
            let fetched = fetched.and_then(|last| last["answer"]["text"].as_str());
            let method = pasted.map_or(PageMethod::Http, |_| PageMethod::Snapshot);
            let page = sample_page(pasted.or(fetched)?, method);
            let url = audit.observations[0].url.clone();
            Some(Case {
                name,
                page: RulePage {
                    url: url.expect("the address of the page"),
                    ..page
                },
                chosen: input["pageRule"].as_str().map(str::to_owned),
                finds: found_by(RULE, &audit),
            })
        });
        cases.collect()
    }
}

#[tokio::test]
async fn it_finds_on_every_page_of_the_old_tests_what_it_found_before() {
    let cases = conformance::Bench::cases(&Bench);
    let with_findings = cases
        .iter()
        .filter(|case| !case.finds.observations.is_empty());
    assert!(with_findings.count() >= 8, "the old tests judge more pages");
    conformance::rules(&Bench).await;
}

/// The old reader took both. A half character is one a text was cut in the middle of.
#[tokio::test]
async fn deep_data_and_half_characters_are_json() {
    let deep = format!("{}{}", "[".repeat(300), "]".repeat(300));
    let half = r#"{"@context":"https://schema.org","@type":"Article","headline":"Cut \ud83d"}"#;
    let html = [deep.as_str(), half]
        .map(|data| format!("<script type=\"application/ld+json\">{data}</script>"));
    let page = sample_page(&html.concat(), PageMethod::Http);
    let [workspace, _] = two_workspaces();
    let call = call_in(&workspace);
    let book = PageRuleBook::read(&call, vec![Arc::new(StructuredPage)]).await;
    let mut result = RunResult::default();
    let judged = book.inspect(&call, &page, Some(RULE), &mut result).await;
    judged.expect("the findings");
    let coverage = result.observations[0]
        .details
        .as_ref()
        .expect("its details");
    assert_eq!(coverage["parsed"], 2);
    let reasons: Vec<&Value> = coverage["limitations"]
        .as_array()
        .expect("the reasons")
        .iter()
        .map(|one| &one["reason"])
        .collect();
    assert_eq!(
        reasons,
        ["The node or depth limit left more markup uninspected."]
    );
    let headline = Observed::Text("Cut \u{fffd}".to_owned());
    assert_eq!(result.observations[1].value, Some(headline));
}
