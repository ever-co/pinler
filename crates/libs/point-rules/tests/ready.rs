// SPDX-License-Identifier: Apache-2.0
//! The two ready scores of the module, against the people and companies that were worked out by hand.

#![allow(clippy::expect_used, reason = "a test stops at a case it cannot read")]

use std::collections::BTreeMap;

use ever_pinler_point_rules::{
    Fact, FactValue, Happening, Known, Never, Rules, Score, Test, When, Words, count,
};
use serde::Deserialize;
use time::Date;
use time::macros::format_description;

const INTEREST: &str = include_str!("../../../modules/scoring/data/ready/interest.yaml");
const WORTH_A_LOOK: &str = include_str!("../../../modules/scoring/data/ready/worth-a-look.yaml");
const NEVER: &str = include_str!("../../../modules/scoring/data/never.yaml");
const PEOPLE: &str = include_str!("../../../modules/scoring/tests/people.json");
const COMPANIES: &str = include_str!("../../../modules/scoring/tests/companies.json");

/// The file of a language.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sentences {
    reasons: Words,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Cases {
    score: String,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    name: String,
    #[serde(default)]
    why: String,
    /// What the person of a project chose for the rules that ask for it.
    #[serde(default)]
    chosen: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    did: Vec<Did>,
    #[serde(default)]
    facts: Vec<KnownFact>,
    #[serde(default)]
    active: Vec<String>,
    right: Vec<Right>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Did {
    #[serde(rename = "did")]
    what: String,
    with: BTreeMap<String, String>,
    on: String,
    times: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct KnownFact {
    fact: String,
    value: FactValue,
    on: Option<String>,
    has_source: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Right {
    day: String,
    value: Option<i32>,
    sum: Option<i32>,
    gone: Option<u32>,
    #[serde(default)]
    lines: Vec<RightLine>,
}

#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct RightLine {
    rule: usize,
    on: Option<String>,
    times: u32,
    points: i32,
}

fn date(text: &str) -> Date {
    Date::parse(text, format_description!("[year]-[month]-[day]")).expect("a day")
}

fn known(case: &Case) -> Known {
    let did = case.did.iter().map(|one| Happening {
        did: one.what.clone(),
        with: one.with.clone(),
        on: date(&one.on),
        times: one.times,
    });
    let facts = case.facts.iter().map(|one| Fact {
        fact: one.fact.clone(),
        value: one.value.clone(),
        on: one.on.as_deref().map(date),
        has_source: one.has_source,
    });
    Known {
        did: did.collect(),
        facts: facts.collect(),
        active: case.active.iter().map(|day| date(day)).collect(),
    }
}

fn chosen(mut rules: Rules, chosen: &BTreeMap<String, Vec<String>>) -> Rules {
    for rule in &mut rules.rules {
        if let When::Fact {
            fact,
            test: Test::OneOf(words),
        } = &mut rule.when
            && words.is_empty()
        {
            words.extend(chosen.get(fact).into_iter().flatten().cloned());
        }
    }
    rules
}

fn lines(score: &Score) -> Vec<RightLine> {
    let lines = score.lines.iter().map(|line| RightLine {
        rule: line.rule,
        on: line.on.map(|on| on.to_string()),
        times: line.times,
        points: line.points,
    });
    lines.collect()
}

fn check(yaml: &str, cases: &str, how_many: usize) {
    let rules = Rules::read(yaml).expect("the rules");
    let never = Never::read(NEVER).expect("the list");
    assert_eq!(never.check(&rules), Ok(()));
    assert_eq!(Rules::read(&rules.to_yaml()).as_ref(), Ok(&rules));

    let cases: Cases = serde_json::from_str(cases).expect("the cases");
    assert_eq!(cases.score, rules.score);
    assert_eq!(cases.cases.len(), how_many);
    for case in &cases.cases {
        let rules = chosen(rules.clone(), &case.chosen);
        let known = known(case);
        assert_eq!(case.right.len(), 5);
        for right in &case.right {
            let score = count(&rules, &known, date(&right.day));
            let what = format!("{} on {}: {}", case.name, right.day, case.why);
            assert_eq!(score.as_ref().map(Score::value), right.value, "{what}");
            let Some(score) = score else {
                continue;
            };
            assert_eq!(lines(&score), right.lines, "{what}");
            assert_eq!(Some(score.sum()), right.sum, "{what}");
            assert_eq!(Some(score.gone), right.gone, "{what}");
        }
    }
}

#[test]
fn fifty_people_have_the_interest_that_was_worked_out() {
    check(INTEREST, PEOPLE, 50);
}

#[test]
fn every_line_of_the_ready_scores_has_a_sentence_in_two_languages() {
    let files = [
        (
            include_str!("../../../modules/scoring/data/words.en.yaml"),
            "Filled in *A*, 5 March",
        ),
        (
            include_str!("../../../modules/scoring/data/words.de.yaml"),
            "*A* ausgefüllt, 5. März",
        ),
    ];
    for (file, filled_in) in files {
        let words: Sentences = serde_saphyr::from_str(file).expect("the sentences");
        let words = words.reasons;
        assert_eq!(words.months.len(), 12);
        for rules in [INTEREST, WORTH_A_LOOK] {
            for rule in Rules::read(rules).expect("the rules").rules {
                let sentences = match &rule.when {
                    When::Did { did, .. } => &words.did[did],
                    When::Fact { fact, .. } => &words.facts[fact],
                    When::ActivePeople { .. } => continue,
                };
                let last = sentences.last().expect("a sentence");
                assert!(!last.contains('{'), "{last}");
            }
        }
        let known = Known {
            did: vec![Happening {
                did: "forms.filled-in".to_owned(),
                with: BTreeMap::from([("form".to_owned(), "a".to_owned())]),
                on: date("2027-03-05"),
                times: 1,
            }],
            ..Known::default()
        };
        let rules = Rules::read(INTEREST).expect("the rules");
        let score = count(&rules, &known, date("2027-03-05")).expect("a score");
        let line = &score.lines[0];
        let sentence = words.sentence(line, &rules.rules[line.rule], |_, value| {
            value.to_uppercase()
        });
        assert_eq!(sentence.as_deref(), Some(filled_in));
    }
}

#[test]
fn forty_companies_are_worth_the_look_that_was_worked_out() {
    check(WORTH_A_LOOK, COMPANIES, 40);
}
