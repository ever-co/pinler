// SPDX-License-Identifier: Apache-2.0
//! The candidates of answers in nine languages, against cases written by hand: each find and each passage, as stored
//! and as cleaned.

use std::collections::BTreeMap;

use ever_pinler_answer_text::passages::{Tracked, candidates};
use serde::{Deserialize, Serialize};

const CASES: &str = include_str!("cases/passages.json");

#[derive(Deserialize)]
struct File {
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    name: String,
    language: String,
    answer: String,
    companies: Vec<Company>,
    expect: BTreeMap<String, Expected>,
}

#[derive(Deserialize)]
struct Company {
    id: String,
    names: Vec<String>,
    domains: Vec<String>,
}

#[derive(Debug, PartialEq, Eq, Deserialize, Serialize)]
struct Expected {
    finds: Vec<String>,
    passages: Vec<Shown>,
}

#[derive(Debug, PartialEq, Eq, Deserialize, Serialize)]
struct Shown {
    stored: String,
    text: String,
}

fn stored(answer: &str, start: usize, end: usize) -> String {
    answer.chars().skip(start).take(end - start).collect()
}

#[test]
fn each_case_finds_its_names_and_cuts_its_passages() {
    let file: File = serde_json::from_str(CASES).expect("the cases");
    let languages: std::collections::BTreeSet<&str> = file
        .cases
        .iter()
        .map(|case| case.language.as_str())
        .collect();
    assert_eq!(languages.len(), 9, "English and eight more languages");
    for case in &file.cases {
        let tracked: Vec<Tracked<'_>> = case
            .companies
            .iter()
            .map(|company| Tracked {
                names: &company.names,
                domains: &company.domains,
            })
            .collect();
        let found = candidates(&case.answer, &tracked);
        let shown: BTreeMap<String, Expected> = case
            .companies
            .iter()
            .zip(found)
            .map(|(company, held)| {
                let finds = held
                    .finds
                    .iter()
                    .map(|span| stored(&case.answer, span.start, span.end))
                    .collect();
                let passages = held
                    .passages
                    .iter()
                    .map(|passage| Shown {
                        stored: stored(&case.answer, passage.span.start, passage.span.end),
                        text: passage.text.clone(),
                    })
                    .collect();
                (company.id.clone(), Expected { finds, passages })
            })
            .collect();
        let written = serde_json::to_string_pretty(&shown).expect("the candidates");
        assert_eq!(
            shown, case.expect,
            "{} ({}):\n{written}",
            case.name, case.language
        );
    }
}
