// SPDX-License-Identifier: Apache-2.0
//! Rules that wait, that calculate without an end and that panic, each asked through the wrapper.
#![expect(clippy::panic, reason = "a planted rule panics")]

use std::future::pending;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use ever_pinler_apart::{Apart, PANICKED, TIMED_OUT};
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_page_rule_api::testing::conformance::sample_page;
use ever_pinler_page_rule_api::{
    Inspected, Inspection, PageMethod, PageRule, PageRuleList, PageRules, RuleFindings,
};
use ever_pinler_recommendation_rule_api::testing::conformance::sample_project;
use ever_pinler_recommendation_rule_api::{Added, Evaluation, RecommendationRules};
use ever_pinler_research_provider_api::RunResult;
use ever_pinler_test_utils::{call_in, two_workspaces};

const SHORT: Duration = Duration::from_millis(100);
const LONG: Duration = Duration::from_secs(20);

/// What a planted rule does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Does {
    Answers,
    Fails,
    Waits,
    Calculates,
    Panics,
}

struct Planted {
    does: Does,
    asked: AtomicUsize,
}

impl Planted {
    fn that(does: Does) -> Arc<Self> {
        let asked = AtomicUsize::new(0);
        Arc::new(Self { does, asked })
    }

    async fn act(&self) -> Answer<()> {
        self.asked.fetch_add(1, Ordering::Relaxed);
        match self.does {
            Does::Answers => Ok(()),
            Does::Fails => Err(CallError::permanent("broken", "the rule stopped")),
            Does::Waits => pending().await,
            // It never gives its thread back, as an endless calculation would.
            Does::Calculates => loop {
                std::thread::sleep(Duration::from_millis(5));
            },
            Does::Panics => panic!("the planted rule panics"),
        }
    }
}

#[async_trait]
impl PageRules for Planted {
    async fn rules(&self, _: &Call, _: Nothing) -> Answer<PageRuleList> {
        self.act().await?;
        let rule = PageRule {
            id: "planted".to_owned(),
            opt_in: false,
        };
        Ok(PageRuleList { rules: vec![rule] })
    }

    async fn inspect(&self, _: &Call, inspection: Inspection) -> Answer<Inspected> {
        self.act().await?;
        let rules = inspection.rules.into_iter();
        let nothing = |rule| RuleFindings {
            rule,
            findings: Vec::new(),
        };
        Ok(Inspected {
            rules: rules.map(nothing).collect(),
        })
    }
}

#[async_trait]
impl RecommendationRules for Planted {
    async fn evaluate(&self, _: &Call, _: Evaluation) -> Answer<Added> {
        self.act().await?;
        Ok(Added::default())
    }
}

fn call() -> Call {
    let [workspace, _] = two_workspaces();
    call_in(&workspace)
}

fn inspection() -> Inspection {
    Inspection {
        page: sample_page("<p>Hello</p>", PageMethod::Http),
        rules: vec!["planted".to_owned()],
    }
}

fn evaluation() -> Evaluation {
    Evaluation {
        result: RunResult::default(),
        project: sample_project(),
    }
}

#[tokio::test]
async fn an_answer_and_an_error_come_back_as_they_are() {
    let rules = Planted::that(Does::Answers);
    let page = Apart::new(Arc::clone(&rules) as Arc<dyn PageRules>, LONG);
    let known = page.rules(&call(), Nothing {}).await.expect("its rules");
    assert_eq!(known.rules[0].id, "planted");
    let inspected = page.inspect(&call(), inspection()).await;
    assert_eq!(inspected.expect("judged").rules[0].rule, "planted");
    let advice = Apart::new(rules as Arc<dyn RecommendationRules>, LONG);
    let added = advice.evaluate(&call(), evaluation()).await;
    assert_eq!(added, Ok(Added::default()));

    let failing = Planted::that(Does::Fails);
    let advice = Apart::new(failing as Arc<dyn RecommendationRules>, LONG);
    let failed = advice.evaluate(&call(), evaluation()).await;
    let expected = CallError::permanent("broken", "the rule stopped");
    assert_eq!(failed, Err(expected));
}

/// One that waits and one that calculates: both end after their time, and neither is asked a second time.
#[tokio::test]
async fn rules_that_give_no_answer_end_after_their_time_and_are_not_asked_again() {
    for does in [Does::Waits, Does::Calculates] {
        let rules = Planted::that(does);
        let advice = Apart::new(Arc::clone(&rules) as Arc<dyn RecommendationRules>, SHORT);
        let began = Instant::now();
        for time in ["first", "second"] {
            let failed = advice.evaluate(&call(), evaluation()).await;
            let failed = failed.expect_err("no answer");
            assert_eq!(failed.code, TIMED_OUT, "{does:?}, the {time} time");
        }
        assert!(began.elapsed() < LONG, "{does:?}");
        assert_eq!(rules.asked.load(Ordering::Relaxed), 1, "{does:?}");
    }
}

/// A panic may lie in one page, so the rules are asked about the next one.
#[tokio::test]
async fn rules_that_panic_cost_only_their_answer() {
    let rules = Planted::that(Does::Panics);
    let page = Apart::new(Arc::clone(&rules) as Arc<dyn PageRules>, LONG);
    for _ in 0..2 {
        let failed = page.inspect(&call(), inspection()).await;
        let failed = failed.expect_err("a panic");
        assert_eq!(
            (&*failed.code, failed.log.as_str()),
            (PANICKED, "the planted rule panics")
        );
    }
    assert_eq!(rules.asked.load(Ordering::Relaxed), 2);
}
