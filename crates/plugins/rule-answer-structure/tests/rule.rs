// SPDX-License-Identifier: Apache-2.0
//! The rule finds on every recorded page what the old rule found there, field by field.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::sync::Arc;

use ever_pinler_page_rule_api::testing::conformance::{self, Case, found_by, sample_page};
use ever_pinler_page_rule_api::{PageMethod, PageRuleBook, PageRules, RulePage, TooManyFindings};
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::Plugin as _;
use ever_pinler_plugin_rule_answer_structure::{AnswerStructure, RULE};
use ever_pinler_research_provider_api::{Observed, RunResult};
use ever_pinler_test_utils::{call_in, two_workspaces};
use serde::Deserialize;

#[derive(Deserialize)]
struct Corpus {
    cases: Vec<Recorded>,
}

#[derive(Deserialize)]
struct Recorded {
    what: String,
    html: String,
    output: RunResult,
}

struct Bench;

impl conformance::Bench for Bench {
    fn rules(&self) -> Arc<dyn PageRules> {
        Arc::new(AnswerStructure)
    }

    fn manifest(&self) -> Manifest {
        AnswerStructure.manifest()
    }

    fn cases(&self) -> Vec<Case> {
        let file = include_str!("../../../../tests/golden/extensions/corpus-pages.json");
        let corpus: Corpus = serde_json::from_str(file).expect("the page corpus");
        let cases = corpus.cases.into_iter().map(|recorded| Case {
            name: recorded.what,
            page: RulePage {
                url: "https://shop.example.test/page".to_owned(),
                ..sample_page(&recorded.html, PageMethod::Snapshot)
            },
            chosen: None,
            finds: found_by(RULE, &recorded.output),
        });
        cases.collect()
    }
}

#[tokio::test]
async fn it_finds_on_every_recorded_page_what_it_found_before() {
    conformance::rules(&Bench).await;
}

async fn judged(html: &str, method: PageMethod) -> Result<RunResult, TooManyFindings> {
    let [workspace, _] = two_workspaces();
    let call = call_in(&workspace);
    let book = PageRuleBook::read(&call, vec![Arc::new(AnswerStructure)]).await;
    assert_eq!(book.left_out(), []);
    let mut result = RunResult::default();
    let page = sample_page(html, method);
    let left_out = book.inspect(&call, &page, None, &mut result).await?;
    assert_eq!(left_out, []);
    Ok(result)
}

/// The count of the questions is a finding too.
#[tokio::test]
async fn a_fetched_page_has_a_limit_of_findings() {
    for (questions, method, is_kept) in [
        (511, PageMethod::Http, true),
        (512, PageMethod::Http, false),
        (600, PageMethod::Snapshot, true),
        (2_000, PageMethod::Snapshot, true),
    ] {
        let judged = judged(&"<h2>Why?</h2>".repeat(questions), method).await;
        if is_kept {
            let result = judged.expect("a page within the limit");
            assert_eq!(result.observations.len(), questions + 1);
            assert_eq!(result.recommendations.len(), questions);
        } else {
            assert_eq!(judged, Err(TooManyFindings));
        }
    }
}

/// A pasted page is judged however many questions it has, and says what it does not list.
#[tokio::test]
async fn a_pasted_page_with_too_many_questions_says_that_some_are_not_listed() {
    let page = "<h2>Why?</h2>".repeat(2_500);
    let result = judged(&page, PageMethod::Snapshot).await.expect("judged");
    assert_eq!(result.recommendations.len(), 2_000);
    let [count, limit, first, ..] = result.observations.as_slice() else {
        panic!("the count, the limit and the questions");
    };
    assert_eq!(count.value, Some(Observed::Number(2_500.into())));
    let expected = "Only the first 2000 questions without an answer are listed.";
    assert_eq!(limit.value, Some(Observed::Text(expected.to_owned())));
    assert_eq!(first.value, Some(Observed::Text("Why?".to_owned())));
}

#[tokio::test]
async fn a_long_question_is_cut_and_a_long_heading_that_asks_nothing_is_none() {
    let long = "word ".repeat(100);
    let page = format!("<h2> {long}?\n</h2><h2>{long}</h2><p>Text</p>");
    let result = judged(&page, PageMethod::Http).await.expect("judged");
    let Some(Observed::Text(title)) = &result.observations[1].value else {
        panic!("the question");
    };
    assert_eq!(title.chars().count(), 300);
    assert!(title.ends_with("word…"), "{title}");
    assert_eq!(result.observations.len(), 2);
}
