// SPDX-License-Identifier: Apache-2.0
//! What the audit asks page rules through: who runs, what stands in a finding, how many fit, and what no rule sees.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_page_rule_api::testing::conformance::sample_page;
use ever_pinler_page_rule_api::{
    Advice, DUPLICATE_RULE, Finding, Inspected, Inspection, MOST_FINDINGS, PageMethod, PageRule,
    PageRuleBook, PageRuleList, PageRules, RuleFindings, TooManyFindings,
};
use ever_pinler_research_provider_api::{Observation, Priority, RunResult};
use ever_pinler_test_utils::{call_in, two_workspaces};
use serde_json::json;

/// Rules that each find the same number of things, and keep what they were asked.
struct Counting {
    rules: Vec<PageRule>,
    findings: usize,
    asked: Mutex<Vec<(Call, Vec<String>)>>,
    /// It answers for this rule in place of the first one it was asked for.
    answers_for: Option<&'static str>,
}

fn rule(id: &str, opt_in: bool) -> PageRule {
    PageRule {
        id: id.to_owned(),
        opt_in,
    }
}

impl Counting {
    fn new(rules: &[(&str, bool)], findings: usize) -> Self {
        Self {
            rules: rules.iter().map(|(id, opt_in)| rule(id, *opt_in)).collect(),
            findings,
            asked: Mutex::default(),
            answers_for: None,
        }
    }

    fn asked(&self) -> Vec<Vec<String>> {
        let asked = self.asked.lock().expect("what was asked");
        asked.iter().map(|(_, rules)| rules.clone()).collect()
    }
}

/// A finding that claims another address, rule and method than its own.
fn claim(number: usize) -> Finding {
    let details = json!({ "rule": "another", "method": "another", "kept": number });
    Finding {
        observation: Observation {
            kind: "claim".to_owned(),
            label: "A claim".to_owned(),
            value: None,
            url: Some("https://elsewhere.example/".to_owned()),
            details: details.as_object().cloned(),
        },
        action: (number == 0).then(|| Advice {
            title: "Look at it".to_owned(),
            reason: "It claims something.".to_owned(),
            priority: Some(Priority::Low),
        }),
    }
}

#[async_trait]
impl PageRules for Counting {
    async fn rules(&self, _: &Call, _: Nothing) -> Answer<PageRuleList> {
        let rules = self.rules.clone();
        Ok(PageRuleList { rules })
    }

    async fn inspect(&self, call: &Call, inspection: Inspection) -> Answer<Inspected> {
        let mut asked = self.asked.lock().expect("what was asked");
        asked.push((call.clone(), inspection.rules.clone()));
        let rules = inspection.rules.into_iter().enumerate();
        let rules = rules.map(|(place, rule)| RuleFindings {
            rule: match self.answers_for {
                Some(other) if place == 0 => other.to_owned(),
                _ => rule,
            },
            findings: (0..self.findings).map(claim).collect(),
        });
        Ok(Inspected {
            rules: rules.collect(),
        })
    }
}

fn call() -> Call {
    let [workspace, _] = two_workspaces();
    call_in(&workspace)
}

async fn book(plugins: &[&Arc<Counting>]) -> PageRuleBook {
    let plugins = plugins
        .iter()
        .map(|one| Arc::clone(one) as Arc<dyn PageRules>);
    let book = PageRuleBook::read(&call(), plugins.collect()).await;
    assert_eq!(book.left_out(), []);
    book
}

#[tokio::test]
async fn a_rule_to_choose_runs_only_when_it_was_chosen() {
    let first = Arc::new(Counting::new(&[("always", false), ("chosen", true)], 1));
    let second = Arc::new(Counting::new(&[("also-chosen", true)], 1));
    let book = book(&[&first, &second]).await;
    assert!(book.can_choose("chosen") && book.can_choose("also-chosen"));
    assert!(!book.can_choose("always") && !book.can_choose("unknown"));
    let page = sample_page("<p>Hello</p>", PageMethod::Http);
    for chosen in [None, Some("chosen"), Some("also-chosen"), Some("always")] {
        let mut result = RunResult::default();
        let judged = book.inspect(&call(), &page, chosen, &mut result).await;
        judged.expect("judged");
    }
    let expected: [&[&str]; 4] = [&["always"], &["always", "chosen"], &["always"], &["always"]];
    assert_eq!(first.asked(), expected);
    assert_eq!(second.asked(), [["also-chosen"]]);
}

#[tokio::test]
async fn the_address_the_rule_and_the_method_are_written_over_what_a_rule_wrote() {
    let rules = Arc::new(Counting::new(&[("claims", false)], 2));
    let book = book(&[&rules]).await;
    let mut result: RunResult = serde_json::from_value(json!({
        "observations": [{ "kind": "http-status", "label": "HTTP status", "value": 200 }],
        "recommendations": [],
    }))
    .expect("a result with one finding");
    let page = sample_page("<p>Hello</p>", PageMethod::Snapshot);
    let judged = book.inspect(&call(), &page, None, &mut result).await;
    judged.expect("judged");
    let finding = &result.observations[1];
    assert_eq!(finding.url.as_deref(), Some("https://salon.example.com/"));
    let details = serde_json::to_value(&finding.details).expect("JSON");
    assert_eq!(
        details,
        json!({ "rule": "claims", "method": "snapshot", "kept": 0 })
    );
    let written = serde_json::to_value(&result.recommendations).expect("JSON");
    let expected = json!([{
        "priority": "low", "title": "Look at it", "reason": "It claims something.", "evidence": [1],
    }]);
    assert_eq!(written, expected);
}

#[tokio::test]
async fn all_rules_together_add_at_most_512_findings_to_a_fetched_page() {
    let half = MOST_FINDINGS / 2;
    let first = Arc::new(Counting::new(&[("first", false)], half));
    let second = Arc::new(Counting::new(&[("second", false)], half));
    let one_more = Arc::new(Counting::new(&[("one-more", false)], 1));
    let fetched = sample_page("<p>Hello</p>", PageMethod::Http);
    let mut full = RunResult::default();
    let judged = book(&[&first, &second]).await;
    let judged = judged.inspect(&call(), &fetched, None, &mut full).await;
    assert_eq!(
        (judged, full.observations.len()),
        (Ok(Vec::new()), MOST_FINDINGS)
    );
    let book = book(&[&first, &second, &one_more]).await;
    let mut result = RunResult::default();
    let refused = book.inspect(&call(), &fetched, None, &mut result).await;
    let refused = refused.expect_err("513 findings");
    assert_eq!(refused, TooManyFindings);
    assert_eq!(
        refused.to_string(),
        "The individual page finding limit was reached."
    );
    let pasted = sample_page("<p>Hello</p>", PageMethod::Snapshot);
    let mut result = RunResult::default();
    let judged = book.inspect(&call(), &pasted, None, &mut result).await;
    assert_eq!(judged, Ok(Vec::new()), "a pasted page has no such limit");
    assert_eq!(result.observations.len(), MOST_FINDINGS + 1);
}

#[tokio::test]
async fn no_rule_sees_the_workspace_or_an_account() {
    let rules = Arc::new(Counting::new(&[("curious", false)], 0));
    let book = book(&[&rules]).await;
    let page = sample_page("<p>Hello</p>", PageMethod::Http);
    let mut result = RunResult::default();
    let from = call();
    assert!(from.workspace.is_some());
    let judged = book.inspect(&from, &page, None, &mut result).await;
    judged.expect("judged");
    let asked = rules.asked.lock().expect("what was asked");
    let (seen, _) = &asked[0];
    assert!(seen.workspace.is_none() && seen.connection.is_none());
    assert_eq!(seen.deadline, from.deadline);
}

/// Cannot say which rules it has.
struct Silent;

#[async_trait]
impl PageRules for Silent {
    async fn rules(&self, _: &Call, _: Nothing) -> Answer<PageRuleList> {
        Err(CallError::permanent("broken", "the plugin stopped"))
    }

    async fn inspect(&self, _: &Call, _: Inspection) -> Answer<Inspected> {
        Err(CallError::permanent("broken", "the plugin stopped"))
    }
}

/// One bad plugin must not stop every audit. The first with an id keeps it, and nothing of the bad one runs.
#[tokio::test]
async fn a_plugin_with_a_wrong_or_a_taken_id_is_left_out_and_the_others_judge() {
    let counting = |ids: &[&str]| {
        let rules: Vec<(&str, bool)> = ids.iter().map(|id| (*id, false)).collect();
        Arc::new(Counting::new(&rules, 1))
    };
    let mut wrong: Vec<(Arc<dyn PageRules>, String)> =
        vec![(Arc::new(Silent), "the plugin stopped".to_owned())];
    let twice = [["fine", "first"], ["twice", "twice"]];
    let without_proper_id =
        ["", "a", "Upper", "1st", "with space", "-first"].map(|id| ["fine", id]);
    for ids in twice.into_iter().chain(without_proper_id) {
        let log = format!("{DUPLICATE_RULE} {}", ids[1]);
        wrong.push((counting(&ids), log));
    }
    let page = sample_page("<p>Hello</p>", PageMethod::Http);
    for (bad, log) in wrong {
        // The last one has an id of the bad plugin, which is free because nothing of that plugin counts.
        let (first, last) = (counting(&["first"]), counting(&["fine"]));
        let plugins: Vec<Arc<dyn PageRules>> = vec![first.clone(), bad, last.clone()];
        let book = PageRuleBook::read(&call(), plugins).await;
        let left_out: Vec<(usize, &str)> = book
            .left_out()
            .iter()
            .map(|one| (one.place, one.why.log.as_str()))
            .collect();
        assert_eq!(left_out, [(1, log.as_str())]);
        let mut result = RunResult::default();
        let judged = book.inspect(&call(), &page, None, &mut result).await;
        assert_eq!(
            (judged, result.observations.len()),
            (Ok(Vec::new()), 2),
            "{log}"
        );
        assert_eq!(first.asked(), [["first"]]);
        assert_eq!(last.asked(), [["fine"]]);
    }
}

/// Has a rule, and fails on every page.
struct Failing;

#[async_trait]
impl PageRules for Failing {
    async fn rules(&self, _: &Call, _: Nothing) -> Answer<PageRuleList> {
        let rules = vec![rule("failing", false)];
        Ok(PageRuleList { rules })
    }

    async fn inspect(&self, _: &Call, _: Inspection) -> Answer<Inspected> {
        Err(CallError::permanent("broken", "the plugin stopped"))
    }
}

/// One bad plugin must not cost a page what the others find on it. A plugin that answers for a rule nobody chose is bad
/// too.
#[tokio::test]
async fn a_plugin_that_fails_on_a_page_adds_nothing_to_it_and_the_others_judge() {
    let mut misled = Counting::new(&[("asked", false), ("chosen", true)], 1);
    misled.answers_for = Some("chosen");
    let bad: [(Arc<dyn PageRules>, &str); 2] = [
        (Arc::new(Failing), "broken"),
        (Arc::new(misled), "wrong_rules"),
    ];
    let page = sample_page("<p>Hello</p>", PageMethod::Http);
    for (bad, code) in bad {
        // The first one is not in the book at all. The places are those of the list the book was made of.
        let plugins: Vec<Arc<dyn PageRules>> = vec![
            Arc::new(Silent),
            Arc::new(Counting::new(&[("first", false)], 1)),
            bad,
            Arc::new(Counting::new(&[("last", false)], 1)),
        ];
        let book = PageRuleBook::read(&call(), plugins).await;
        let mut result = RunResult::default();
        let judged = book.inspect(&call(), &page, None, &mut result).await;
        let judged = judged.expect("judged");
        let left_out: Vec<(usize, &str)> = judged
            .iter()
            .map(|one| (one.place, &*one.why.code))
            .collect();
        assert_eq!(left_out, [(2, code)]);
        let details = result.observations.iter().flat_map(|one| &one.details);
        let rules: Vec<_> = details.map(|details| &details["rule"]).collect();
        assert_eq!(rules, ["first", "last"], "{code}");
    }
}
