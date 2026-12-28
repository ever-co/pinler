// SPDX-License-Identifier: Apache-2.0
//! What a run answers. The JSON form is the one the old providers wrote, member for member, so saved results, exports
//! and agent tools read the same.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Number, Value};

/// The value of an observation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Observed {
    /// A number, kept as the supplier wrote it.
    Number(Number),
    /// A text.
    Text(String),
}

/// One thing a run saw.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Observation {
    /// What kind of thing, such as `rank` or `keyword`.
    pub kind: String,
    /// What a person reads.
    pub label: String,
    /// Its value, or null.
    #[serde(default)]
    pub value: Option<Observed>,
    /// The page it is about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Whatever else the provider keeps about it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<Map<String, Value>>,
}

/// How urgent a recommendation is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
    /// First.
    High,
    /// Soon.
    Medium,
    /// When there is time.
    Low,
}

/// Something to do, with the observations that show why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Recommendation {
    /// How urgent it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<Priority>,
    /// What to do.
    pub title: String,
    /// Why.
    pub reason: String,
    /// The places of the observations that show it, counted from 0.
    pub evidence: Vec<u64>,
}

/// What a supplier charged for a run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Cost {
    /// How much, kept as the supplier wrote it.
    pub amount: Number,
    /// In which currency, such as `USD`.
    pub currency: String,
}

/// What a run answers.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct RunResult {
    /// What it saw, in order.
    pub observations: Vec<Observation>,
    /// What to do about it.
    pub recommendations: Vec<Recommendation>,
    /// What the supplier charged, where it says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<Cost>,
}

impl RunResult {
    /// Whether every recommendation points at observations the result has.
    #[must_use]
    pub fn evidence_holds(&self) -> bool {
        let count = self.observations.len() as u64;
        let points_inside = |index: &u64| *index < count;
        self.recommendations
            .iter()
            .all(|recommendation| recommendation.evidence.iter().all(points_inside))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_result_reads_and_writes_as_the_old_providers_wrote_it() {
        let old = json!({
            "observations": [
                { "kind": "source", "label": "Source", "value": "Recorded sample" },
                { "kind": "rank", "label": "numeric rank", "value": 5, "details": { "state": "found", "returned": 6 } },
                { "kind": "rank", "label": "recorded absence", "value": null, "details": { "state": "not in returned results" } },
                { "kind": "cost", "label": "Spend", "value": 0.015, "url": "https://www.example.com/" }
            ],
            "recommendations": [{ "priority": "high", "title": "Fix it", "reason": "It is broken.", "evidence": [1, 3] }],
            "cost": { "amount": 0.0125, "currency": "USD" }
        });
        let result: RunResult = serde_json::from_value(old.clone()).expect("a result");
        assert_eq!(serde_json::to_value(&result).expect("JSON"), old);
        assert!(result.evidence_holds());
        let mut wrong = result;
        wrong.recommendations[0].evidence = vec![4];
        assert!(!wrong.evidence_holds());
    }
}
