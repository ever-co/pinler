// SPDX-License-Identifier: Apache-2.0
//! The seam for the judge of answers, `visibility.judge@1`.
//!
//! Before any judge is asked, the module finds every place where a tracked company's name, other name or domain stands
//! in an answer, and cuts a passage around each: these are the candidates. A company without a candidate is not
//! named and costs nothing. The judge reads the answer and the candidates, and rules once per company that has any:
//! a real mention, another meaning of the word, another company of the same name, or that the engine knows nothing of
//! it; whether the answer puts it forward; its tone. It never writes a quote: it names the number of the candidate
//! that carries the verdict, so the passage a person sees is always the stored text.
//!
//! [`verdict_problems`] is the rule every judge keeps and every caller checks.

#[cfg(feature = "testing")]
pub mod testing;

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_core::contract;
use ever_pinler_core::contract::{Answer, CallError, Nothing};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A place in the answer where a company may be named, with the passage around it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Candidate {
    /// Its number, unique within the request.
    pub number: u32,
    /// Where the passage starts, counted in characters of the stored answer.
    pub start: u32,
    /// Where it ends, after its last character.
    pub end: u32,
    /// The passage, as cleaned for reading.
    pub text: String,
}

/// A tracked company, as the judge sees it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct JudgedCompany {
    /// Its id.
    pub id: String,
    /// Its name and other names.
    pub names: Vec<String>,
    /// Its domains.
    pub domains: Vec<String>,
    /// What it does, in one line, so that two companies of one name can be told apart.
    pub description: String,
    /// Where it may be named.
    pub candidates: Vec<Candidate>,
}

/// One answer to judge.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct JudgeRequest {
    /// The answer, as cleaned for reading.
    pub answer: String,
    /// Its language, where it is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// The companies with candidates.
    pub companies: Vec<JudgedCompany>,
}

/// What a company is in an answer that has a candidate for it.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum MentionState {
    /// A real mention of the company.
    Named,
    /// The word means something else here.
    OtherMeaning,
    /// Another company of the same name.
    OtherCompany,
    /// The engine says it does not know the company.
    KnowsNothing,
}

/// The tone in which an answer speaks of a company.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    /// Praise.
    Positive,
    /// Plain.
    Neutral,
    /// Praise and criticism.
    Mixed,
    /// Criticism.
    Negative,
}

/// The ruling on one company.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Verdict {
    /// The id of the company.
    pub company: String,
    /// What it is in the answer.
    pub state: MentionState,
    /// The answer puts it forward as a choice. Only a real mention can be.
    pub recommended: bool,
    /// The tone, for a real mention where the judge rules on one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<Tone>,
    /// How sure the judge is of the state, from 0 to 1.
    pub state_confidence: f64,
    /// How sure it is of the tone, from 0 to 1, where it gave one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone_confidence: Option<f64>,
    /// The number of the candidate that carries the verdict.
    pub passage: u32,
}

/// The verdicts on one answer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Judged {
    /// One per company of the request.
    pub verdicts: Vec<Verdict>,
    /// The version of the judge that ruled, as [`VisibilityJudge::version`] says it.
    pub version: String,
    /// It ruled on names alone, with no reading: every candidate counts as named, with no tone.
    pub by_name_only: bool,
    /// The companies it could not rule on, which stay unjudged and are asked again later.
    #[serde(default)]
    pub unjudged: Vec<String>,
}

/// The version of a judge.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct JudgeVersion {
    /// It changes whenever a verdict could change: the request, the schema, the model or the way candidates are cut.
    pub version: String,
    /// It rules on names alone.
    pub by_name_only: bool,
}

contract! {
    /// A judge of answers. Several stand side by side; each project chooses one.
    ///
    /// `judge` can cost money, so a lost answer is never asked again. Its errors are for the log only.
    pub trait VisibilityJudge = "visibility.judge" @ 1, Contribution {
        /// Rules on every company of the request.
        fn judge(JudgeRequest) -> Judged as "judge", resend Never;
        /// Its version. It calls nobody.
        fn version(Nothing) -> JudgeVersion as "version", resend Safe;
    }
}

/// What is wrong with the verdicts on a request.
#[must_use]
pub fn verdict_problems(request: &JudgeRequest, judged: &Judged) -> Vec<String> {
    let mut problems = Vec::new();
    if judged.version.trim().is_empty() {
        problems.push("the verdicts carry no version".to_owned());
    }
    let asked: BTreeMap<&str, &JudgedCompany> = request
        .companies
        .iter()
        .map(|company| (company.id.as_str(), company))
        .collect();
    let mut ruled = BTreeSet::new();
    for verdict in &judged.verdicts {
        let Some(company) = asked.get(verdict.company.as_str()) else {
            problems.push(format!(
                "a verdict on {}, which was not asked",
                verdict.company
            ));
            continue;
        };
        if !ruled.insert(verdict.company.as_str()) {
            problems.push(format!("two verdicts on {}", verdict.company));
        }
        problems.extend(one_verdict_problems(company, verdict, judged.by_name_only));
    }
    for unjudged in &judged.unjudged {
        if !ruled.insert(unjudged.as_str()) || !asked.contains_key(unjudged.as_str()) {
            problems.push(format!(
                "{unjudged} is unjudged and judged, or was not asked"
            ));
        }
    }
    let with_candidates = request
        .companies
        .iter()
        .filter(|company| !company.candidates.is_empty());
    for company in with_candidates {
        if !ruled.contains(company.id.as_str()) {
            problems.push(format!("no verdict on {}", company.id));
        }
    }
    problems
}

fn one_verdict_problems(
    company: &JudgedCompany,
    verdict: &Verdict,
    by_name_only: bool,
) -> Vec<String> {
    let mut problems = Vec::new();
    let id = &company.id;
    let passage_exists = company
        .candidates
        .iter()
        .any(|candidate| candidate.number == verdict.passage);
    if !passage_exists {
        problems.push(format!(
            "the verdict on {id} names passage {}, which it does not have",
            verdict.passage
        ));
    }
    let named = verdict.state == MentionState::Named;
    if !named && (verdict.recommended || verdict.tone.is_some()) {
        problems.push(format!(
            "{id} is not named and yet recommended or given a tone"
        ));
    }
    if verdict.tone.is_some() != verdict.tone_confidence.is_some() {
        problems.push(format!("the tone of {id} and its confidence come apart"));
    }
    let confidences = [Some(verdict.state_confidence), verdict.tone_confidence];
    if confidences
        .into_iter()
        .flatten()
        .any(|one| !(0.0..=1.0).contains(&one))
    {
        problems.push(format!("a confidence of {id} lies outside 0 to 1"));
    }
    if by_name_only && (!named || verdict.tone.is_some()) {
        problems.push(format!(
            "a verdict by name alone on {id} says more than the name"
        ));
    }
    problems
}

/// The verdicts when they keep the rule, else a permanent error for the log.
pub fn checked_verdicts(request: &JudgeRequest, judged: Judged) -> Answer<Judged> {
    let problems = verdict_problems(request, &judged);
    if problems.is_empty() {
        return Ok(judged);
    }
    Err(CallError::permanent(
        "invalid_verdicts",
        problems.join("; "),
    ))
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Resend};

    use super::*;

    fn request() -> JudgeRequest {
        let candidate = |number, text: &str| Candidate {
            number,
            start: 0,
            end: 4,
            text: text.to_owned(),
        };
        JudgeRequest {
            answer: "Acme is good. Birch too.".to_owned(),
            language: Some("en".to_owned()),
            companies: vec![
                JudgedCompany {
                    id: "acme".to_owned(),
                    names: vec!["Acme".to_owned()],
                    domains: vec!["acme.test".to_owned()],
                    description: "Booking for salons.".to_owned(),
                    candidates: vec![candidate(1, "Acme is good.")],
                },
                JudgedCompany {
                    id: "birch".to_owned(),
                    names: vec!["Birch".to_owned()],
                    domains: vec![],
                    description: "Booking for gyms.".to_owned(),
                    candidates: vec![candidate(2, "Birch too.")],
                },
            ],
        }
    }

    fn named(company: &str, passage: u32) -> Verdict {
        Verdict {
            company: company.to_owned(),
            state: MentionState::Named,
            recommended: true,
            tone: Some(Tone::Positive),
            state_confidence: 0.9,
            tone_confidence: Some(0.8),
            passage,
        }
    }

    fn judged(verdicts: Vec<Verdict>) -> Judged {
        Judged {
            verdicts,
            version: "judge-1".to_owned(),
            by_name_only: false,
            unjudged: Vec::new(),
        }
    }

    #[test]
    fn a_verdict_could_cost_money_and_is_never_asked_again() {
        let operations = <dyn VisibilityJudge as Contract>::operations();
        let marks: Vec<(&str, Resend)> = operations
            .iter()
            .map(|one| (one.name.as_str(), one.resend))
            .collect();
        assert_eq!(marks, [("judge", Resend::Never), ("version", Resend::Safe)]);
        let name = <dyn VisibilityJudge as Contract>::CONTRACT.to_string();
        assert_eq!(name, "visibility.judge@1");
    }

    #[test]
    fn verdicts_that_keep_the_rule_pass() {
        let good = judged(vec![named("acme", 1), named("birch", 2)]);
        assert_eq!(verdict_problems(&request(), &good), Vec::<String>::new());
        let mut waiting = judged(vec![named("acme", 1)]);
        waiting.unjudged = vec!["birch".to_owned()];
        assert_eq!(verdict_problems(&request(), &waiting), Vec::<String>::new());
    }

    #[test]
    fn a_verdict_never_points_at_a_passage_that_is_not_there() {
        let wrong = judged(vec![named("acme", 2), named("birch", 2)]);
        let problems = verdict_problems(&request(), &wrong);
        assert_eq!(
            problems,
            ["the verdict on acme names passage 2, which it does not have"]
        );
        let refused = checked_verdicts(&request(), wrong).expect_err("a wrong passage");
        assert_eq!(refused.code, "invalid_verdicts");
    }

    #[test]
    fn every_company_gets_one_verdict_that_keeps_its_states_apart() {
        let mut not_named = named("birch", 2);
        not_named.state = MentionState::OtherMeaning;
        let mut far = named("acme", 1);
        far.state_confidence = 1.5;
        let cases = [
            (judged(vec![named("acme", 1)]), vec!["no verdict on birch"]),
            (
                judged(vec![named("acme", 1), named("acme", 1), named("birch", 2)]),
                vec!["two verdicts on acme"],
            ),
            (
                judged(vec![named("acme", 1), not_named]),
                vec!["birch is not named and yet recommended or given a tone"],
            ),
            (
                judged(vec![far, named("birch", 2)]),
                vec!["a confidence of acme lies outside 0 to 1"],
            ),
            (
                judged(vec![named("acme", 1), named("birch", 2), named("cedar", 1)]),
                vec!["a verdict on cedar, which was not asked"],
            ),
        ];
        for (verdicts, expected) in cases {
            assert_eq!(verdict_problems(&request(), &verdicts), expected);
        }
        let mut by_name = judged(vec![named("acme", 1), named("birch", 2)]);
        by_name.by_name_only = true;
        assert_eq!(verdict_problems(&request(), &by_name).len(), 2);
    }
}
