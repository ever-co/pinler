// SPDX-License-Identifier: Apache-2.0
//! The readability tool answers what the old functions answered.

use std::convert::Infallible;

use ever_pinler_golden_cases::{CaseText, GoldenError, cases, check, check_calls, with_digests};
use ever_pinler_readability::{analyze, count_syllables};
use serde_json::{Value, json};

mod made;

/// The long texts of the cases, made again.
fn long_texts() -> Vec<String> {
    let paragraph = format!("{} ", made::sentences(10, 15));
    let mut texts = made::slow_texts();
    texts.push(made::sentences(12, 26));
    texts.push(format!("{} ", made::sentences(11, 26)));
    texts.push(format!("{paragraph}cat.\n\n{paragraph}"));
    texts
}

#[test]
fn syllables() -> Result<(), GoldenError> {
    check(
        cases!("public-tools/readability-syllables"),
        |(word,): (String,)| count_syllables(&word),
    )?;
    check_calls(
        cases!("public-tools/text-old-tests"),
        "countSyllables",
        |(word,): (String,)| Ok::<_, Infallible>(count_syllables(&word)),
    )
}

#[test]
fn texts() -> Result<(), GoldenError> {
    let made = long_texts();
    let answer = |(text,): (CaseText,)| with_digests(json!(analyze(&text.among(&made))));
    check(cases!("public-tools/readability-texts"), answer)?;
    check(cases!("public-tools/readability-edges"), answer)?;
    check_calls(
        cases!("public-tools/text-old-tests"),
        "analyzeReadability",
        |asked| Ok::<_, Infallible>(answer(asked)),
    )
}

#[test]
fn members_keep_their_order() {
    let file: Value = serde_json::from_str(cases!("public-tools/text-member-order").text).unwrap();
    let all = file["cases"].as_array().unwrap().iter();
    for case in all.filter(|case| case["input"][0] == "analyzeReadability") {
        let text = case["input"][1].as_str().unwrap();
        let report = serde_json::to_string(&analyze(text)).unwrap();
        assert_eq!(
            with_digests(Value::from(report)),
            case["output"],
            "{}",
            case["name"]
        );
    }
}
