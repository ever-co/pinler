// SPDX-License-Identifier: Apache-2.0
//! The seam for rules that say what to do about the findings of a run, `recommendation.rule@1`.
//!
//! They run after every run of a research provider, one after the other: a later rule sees what an earlier one added.
//! [`with_recommendations`] asks them. A rule reads only the result and the project: it calls nobody and never gets a
//! credential.
//!
//! The rules are an extra beside what a supplier found and was paid for, so none of them can end a run: what a rule adds
//! is taken whole or left out whole, and the others go on.

#[cfg(feature = "testing")]
pub mod testing;

use std::sync::Arc;

use ever_pinler_core::contract;
use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_plugin_api::client::{LARGEST_RESULT, within_size};
use ever_pinler_research_provider_api::{Project, Recommendation, RunResult};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// What the log keeps when a rule adds a recommendation without evidence, or with evidence that does not exist.
pub const INVALID_EVIDENCE: &str = "Rule returned an invalid evidence reference.";

/// What a rule judges.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Evaluation {
    /// What the run found, with the recommendations it has so far.
    pub result: RunResult,
    /// The project the run was for.
    pub project: Project,
}

/// What a rule adds.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct Added {
    /// The recommendations, each with at least one finding of the run as its evidence.
    pub recommendations: Vec<Recommendation>,
}

contract! {
    /// Rules that add recommendations to what a run found. Every plugin that fills it adds its own.
    ///
    /// A rule calls nobody, so the same result always gets the same recommendations.
    pub trait RecommendationRules = "recommendation.rule" @ 1, Contribution {
        /// The recommendations to add to this result.
        fn evaluate(Evaluation) -> Added as "evaluate", resend Safe;
    }
}

/// A call that says nothing about the workspace or its accounts.
fn bare(call: &Call) -> Call {
    let mut bare = call.clone();
    bare.workspace = None;
    bare.connection = None;
    bare
}

/// A rule that added nothing, because it failed or something was wrong with what it added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftOut {
    /// Its place among the rules that were asked.
    pub place: usize,
    /// What went wrong, for the log.
    pub why: CallError,
}

/// A result after every rule was asked.
#[derive(Debug, Clone, PartialEq)]
pub struct Judged {
    /// What the run found, with the additions of the rules in their order.
    pub result: RunResult,
    /// The rules whose additions are not in it. Whoever asked names them in its log, because a person has to mend them.
    pub left_out: Vec<LeftOut>,
}

/// The result with what every rule adds, in the order of the rules. A rule that fails, that names a finding the run does
/// not have, that writes what cannot be stored, or that makes the result larger than a run may be, adds nothing.
pub async fn with_recommendations(
    call: &Call,
    rules: &[Arc<dyn RecommendationRules>],
    project: &Project,
    mut result: RunResult,
) -> Judged {
    let mut left_out = Vec::new();
    for (place, rule) in rules.iter().enumerate() {
        let evaluation = Evaluation {
            result: result.clone(),
            project: project.clone(),
        };
        let added = rule.evaluate(&bare(call), evaluation).await;
        let before = result.recommendations.len();
        if let Err(why) = added.and_then(|added| add(&mut result, added)) {
            result.recommendations.truncate(before);
            left_out.push(LeftOut { place, why });
        }
    }
    Judged { result, left_out }
}

/// Adds what a rule said. After an error the result may hold a part of it.
fn add(result: &mut RunResult, added: Added) -> Answer<()> {
    let count = result.observations.len() as u64;
    let holds = |one: &Recommendation| {
        !one.evidence.is_empty() && one.evidence.iter().all(|place| *place < count)
    };
    if !added.recommendations.iter().all(holds) {
        return Err(CallError::permanent("invalid_evidence", INVALID_EVIDENCE));
    }
    // The database takes no such text, so the whole run would be lost with it.
    let has_zero = |one: &Recommendation| one.title.contains('\0') || one.reason.contains('\0');
    if added.recommendations.iter().any(has_zero) {
        let log = "a recommendation holds a zero character";
        return Err(CallError::permanent("invalid_text", log));
    }
    result.recommendations.extend(added.recommendations);
    within_size(result, LARGEST_RESULT)
}
