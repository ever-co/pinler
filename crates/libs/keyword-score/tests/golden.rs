// SPDX-License-Identifier: Apache-2.0
//! A keyword has the rank the old function gave it, to the last digit.

use ever_pinler_golden_cases::{GoldenError, cases, check};
use ever_pinler_keyword_score::score;
use serde::Deserialize;

#[derive(Deserialize)]
struct Candidate {
    kind: String,
    volume: Option<f64>,
    difficulty: Option<f64>,
}

#[test]
fn ranks_as_before() -> Result<(), GoldenError> {
    check(
        cases!("keyword-score/suggestion-score"),
        |(candidate,): (Candidate,)| score(&candidate.kind, candidate.volume, candidate.difficulty),
    )
}
