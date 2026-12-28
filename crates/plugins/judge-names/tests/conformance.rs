// SPDX-License-Identifier: Apache-2.0
//! The judge by name alone keeps the rules of a judge.

use std::sync::Arc;

use ever_pinler_plugin_judge_names::{NamesJudge, VERSION};
use ever_pinler_visibility_judge_api::testing::conformance::{self, Bench, Case, company};
use ever_pinler_visibility_judge_api::{JudgeRequest, MentionState, Verdict, VisibilityJudge};

struct Names;

fn named(company: &str, passage: u32) -> Verdict {
    Verdict {
        company: company.to_owned(),
        state: MentionState::Named,
        recommended: false,
        tone: None,
        state_confidence: 1.0,
        tone_confidence: None,
        passage,
    }
}

impl Bench for Names {
    fn judge(&self) -> Arc<dyn VisibilityJudge> {
        Arc::new(NamesJudge)
    }

    fn cases(&self) -> Vec<Case> {
        let request = JudgeRequest {
            answer: "Acme is fine. Birch is cheaper. Acme again.".to_owned(),
            language: Some("en".to_owned()),
            companies: vec![
                company("acme", "Acme", &["Acme is fine.", "Acme again."], 1),
                company("birch", "Birch", &["Birch is cheaper."], 3),
                company("cedar", "Cedar", &[], 4),
            ],
        };
        vec![Case {
            name: "every name counts, on its first passage".to_owned(),
            request,
            verdicts: Some(vec![named("acme", 1), named("birch", 3)]),
        }]
    }
}

#[tokio::test]
async fn the_judge_by_name_keeps_the_rules_of_a_judge() {
    conformance::judge(&Names).await;
    assert_eq!(VERSION, "names-1");
}
