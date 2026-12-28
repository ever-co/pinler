// SPDX-License-Identifier: Apache-2.0
//! The cue judge keeps the rules of a judge, and rules as its words say.
use std::sync::Arc;

use ever_pinler_plugin_judge_fake::CueJudge;
use ever_pinler_visibility_judge_api::testing::conformance::{self, Bench, Case, company};
use ever_pinler_visibility_judge_api::{
    JudgeRequest, MentionState, Tone, Verdict, VisibilityJudge,
};

struct Cues(CueJudge);

fn verdict(
    company: &str,
    state: MentionState,
    tone: Option<Tone>,
    recommended: bool,
    passage: u32,
) -> Verdict {
    Verdict {
        company: company.to_owned(),
        state,
        recommended,
        tone,
        state_confidence: 0.9,
        tone_confidence: tone.map(|_| 0.8),
        passage,
    }
}

impl Bench for Cues {
    fn judge(&self) -> Arc<dyn VisibilityJudge> {
        Arc::new(self.0.clone())
    }

    fn cases(&self) -> Vec<Case> {
        let salons = JudgeRequest {
            answer: "For salons, Acme Booking is the choice most owners name. Birch Schedule is cheaper but has fewer features. Cedar is a river.".to_owned(),
            language: Some("en".to_owned()),
            companies: vec![
                company("acme", "Acme Booking", &["For salons, Acme Booking is the choice most owners name."], 1),
                company("birch", "Birch Schedule", &["Birch Schedule is cheaper but has fewer features."], 2),
                company("cedar", "Cedar", &["Cedar is a river."], 3),
            ],
        };
        let unknown = JudgeRequest {
            answer: "Ich kenne Acme Booking nicht. Acme Booking hat eine Seite.".to_owned(),
            language: Some("de".to_owned()),
            companies: vec![company(
                "acme",
                "Acme Booking",
                &[
                    "Acme Booking hat eine Seite.",
                    "Ich kenne Acme Booking nicht.",
                ],
                1,
            )],
        };
        vec![
            Case {
                name: "praise, a mixed word and another meaning".to_owned(),
                request: salons,
                verdicts: Some(vec![
                    verdict("acme", MentionState::Named, Some(Tone::Positive), true, 1),
                    verdict("birch", MentionState::Named, Some(Tone::Mixed), false, 2),
                    verdict("cedar", MentionState::OtherMeaning, None, false, 3),
                ]),
            },
            Case {
                name: "the first candidate with a cue decides".to_owned(),
                request: unknown,
                verdicts: Some(vec![verdict(
                    "acme",
                    MentionState::KnowsNothing,
                    None,
                    false,
                    2,
                )]),
            },
        ]
    }
}

#[tokio::test]
async fn the_cue_judge_keeps_the_rules_of_a_judge() {
    let judge = CueJudge::built_in().expect("the file of the crate");
    conformance::judge(&Cues(judge)).await;
}
