// SPDX-License-Identifier: Apache-2.0
//! Recommendation rules add to what the supplier found before the run is kept, each with its action.

use std::future::pending;
use std::sync::Arc;
use std::time::Duration;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_jobs::{JobEnd, JobHandler as _};
use ever_pinler_recommendation_rule_api::{Added, Evaluation, RecommendationRules};
use ever_pinler_research_provider_api::{Priority, Recommendation};
use serde_json::{Value, json};
use tokio::sync::Notify;

use super::{Server, measure, server};
use crate::ResearchModule;
use crate::collect::Collect;

/// Says one thing about the finding at this place, or fails without one.
struct AboutFinding(Option<u64>);

#[async_trait]
impl RecommendationRules for AboutFinding {
    async fn evaluate(&self, _: &Call, evaluation: Evaluation) -> Answer<Added> {
        let Some(place) = self.0 else {
            return Err(CallError::permanent("broken", "the rule stopped"));
        };
        let known = evaluation.result.recommendations.len();
        let recommendation = Recommendation {
            priority: Some(Priority::Low),
            title: format!("Read finding {place}"),
            reason: format!("{} has {known} others.", evaluation.project.domain),
            evidence: vec![place],
        };
        Ok(Added {
            recommendations: vec![recommendation],
        })
    }
}

/// A rule that never answers.
enum Stuck {
    /// It waits, and says when it was asked.
    Waits(Arc<Notify>),
    /// It keeps its thread, as an endless calculation would.
    Calculates,
    Panics,
}

#[async_trait]
impl RecommendationRules for Stuck {
    async fn evaluate(&self, _: &Call, _: Evaluation) -> Answer<Added> {
        match self {
            Self::Waits(asked) => {
                asked.notify_one();
                pending().await
            }
            Self::Calculates => loop {
                std::thread::sleep(Duration::from_millis(5));
            },
            Self::Panics => panic!("the planted rule panics"),
        }
    }
}

/// A run that found the same without any rule, with the actions it made.
async fn without_rules() -> (Value, Vec<(String, String)>) {
    let server = server().await;
    let run = server.start(measure(2, "espresso beans")).await;
    server.collect(&run).await.expect("the run completes");
    (server.read(&run).await, server.actions().await)
}

async fn assert_found_the_same(server: &Server, run: &Value) {
    let (expected, actions) = without_rules().await;
    let read = server.read(run).await;
    for part in ["status", "error", "observations", "recommendations", "cost"] {
        assert_eq!(read[part], expected[part], "{part}");
    }
    assert_eq!(server.actions().await, actions);
    let end = ("completed".to_owned(), "measure".to_owned());
    assert_eq!(server.finished(), [end]);
}

async fn server_with_rule(rule: impl RecommendationRules + 'static) -> Server {
    let mut server = server().await;
    server.host = server.host.offer::<dyn RecommendationRules>(Arc::new(rule));
    server
}

#[tokio::test]
async fn a_rule_adds_its_recommendation_after_those_of_the_supplier_with_an_action_of_its_own() {
    let server = server_with_rule(AboutFinding(Some(1))).await;
    let run = server.start(measure(2, "espresso beans")).await;
    server.collect(&run).await.expect("the run completes");
    let read = server.read(&run).await;
    assert_eq!(read["status"], "completed");
    let expected = json!({
        "priority": "low",
        "title": "Read finding 1",
        "reason": "harbor-cafe.example.com has 2 others.",
        "evidence": [1],
    });
    assert_eq!(read["recommendations"][2], expected);
    let actions = server.actions().await;
    let last = ("low".to_owned(), "Read finding 1".to_owned());
    assert_eq!((actions.len(), actions.last()), (3, Some(&last)));
}

/// The supplier has been paid by the time the rules are asked, so the person gets what it found.
#[tokio::test]
async fn a_rule_that_fails_or_names_a_finding_the_run_does_not_have_costs_only_its_own_additions() {
    let without = server().await;
    let run = without.start(measure(2, "espresso beans")).await;
    without.collect(&run).await.expect("the run completes");
    let expected = without.read(&run).await;
    for rule in [AboutFinding(None), AboutFinding(Some(2))] {
        let server = server_with_rule(rule).await;
        let run = server.start(measure(2, "espresso beans")).await;
        server.collect(&run).await.expect("the run completes");
        let read = server.read(&run).await;
        assert_eq!(read["status"], "completed");
        assert_eq!(read["error"], expected["error"]);
        for part in ["observations", "recommendations"] {
            assert_eq!(read[part], expected[part], "{part}");
        }
        assert_eq!(server.actions().await, without.actions().await);
    }
}

#[tokio::test]
async fn a_rule_that_hangs_or_panics_costs_a_paid_run_nothing() {
    let rules = [
        Stuck::Waits(Arc::default()),
        Stuck::Calculates,
        Stuck::Panics,
    ];
    for rule in rules {
        let server = server_with_rule(rule).await;
        let run = server.start(measure(2, "espresso beans")).await;
        let collect = Collect {
            rule_limit: Duration::from_millis(200),
        };
        let cx = server.host.context(&ResearchModule);
        let ended = collect.run(&cx, &server.job_of(&run)).await;
        ended.expect("the run completes");
        assert_found_the_same(&server, &run).await;
    }
}

/// The server stops, or the hour of the job is over, while a rule is asked. The supplier was paid, so the run completes
/// with its answer and nobody is told to check the usage and to start another one.
#[tokio::test]
async fn a_job_that_ends_while_a_rule_is_asked_completes_its_run_with_the_answer() {
    let asked = Arc::new(Notify::new());
    let server = server_with_rule(Stuck::Waits(Arc::clone(&asked))).await;
    let run = server.start(measure(2, "espresso beans")).await;
    let collect = Collect {
        rule_limit: Duration::from_secs(5),
    };
    let cx = server.host.context(&ResearchModule);
    let job = server.job_of(&run);
    tokio::select! {
        _ = collect.run(&cx, &job) => panic!("the rule never answers"),
        () = asked.notified() => {}
    }
    let waiting = server.read(&run).await;
    assert_eq!(waiting["status"], "running");
    assert_eq!(waiting["observations"], json!([]), "nobody sees it yet");

    server.end(&run, JobEnd::PastLimit).await;
    assert_found_the_same(&server, &run).await;
    server.end(&run, JobEnd::PastLimit).await;
    assert_eq!(server.finished().len(), 1, "a run ends once");
}
