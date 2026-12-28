// SPDX-License-Identifier: Apache-2.0
//! 95 rules about 70 made-up people: the sentence of each, who fits it, and that every test is among them.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

mod audience;
mod mistakes;
mod own_fields;

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_audience_rule::testing::File;
use ever_pinler_audience_rule::{
    AnsweredRule, Asked, Backend, Fields, Held, Named, OnePerson, check,
};
use ever_pinler_core::id::ContactId;
use ever_pinler_people_api::{Rule, RuleTest};
use serde_json::{Value, json};

/// The word a test is written with, such as `starts-with`.
fn word_of(test: &RuleTest) -> String {
    match serde_json::to_value(test).expect("JSON") {
        Value::Object(members) => members.keys().cloned().collect(),
        other => other.as_str().unwrap_or_default().to_owned(),
    }
}

fn rule(json: Value) -> Rule {
    serde_json::from_value(json).expect("a rule")
}

/// A rule that asks no module.
fn answered<'a>(rule: &'a Rule, fields: &'a Fields) -> AnsweredRule<'a> {
    let checked = check(rule, fields).expect("a right rule");
    let answered = checked.answered(&Held::default());
    answered.expect("a rule without a field of a module")
}

/// The code of a refusal, with the place and the sentence of everything that is wrong.
fn refused(asked: Value, fields: &Fields) -> (String, Vec<(String, String)>) {
    let problem = check(&rule(asked), fields).expect_err("a refusal");
    let errors = problem.errors.into_iter();
    let errors = errors.map(|one| (one.path, one.message)).collect();
    (problem.code.into_owned(), errors)
}

#[test]
fn the_file_asks_every_test_often_enough() {
    let file = File::read();
    assert_eq!((file.people.len(), file.cases.len()), (70, 95));
    let mut asked: BTreeMap<String, usize> = BTreeMap::new();
    for case in &file.cases {
        let conditions = case.rule.conditions();
        let words = conditions.iter().map(|one| word_of(&one.condition.test));
        for word in words.collect::<BTreeSet<String>>() {
            *asked.entry(word).or_default() += 1;
        }
    }
    assert_eq!(asked.len(), 16, "{asked:?}");
    assert!(asked.values().all(|rules| *rules >= 3), "{asked:?}");
    assert!(asked["not-known"] >= 10);
    let names: BTreeSet<&str> = file.people.iter().map(|one| one.name.as_str()).collect();
    assert_eq!(names.len(), 70);
    let mut chosen = file.cases.iter().flat_map(|case| &case.people);
    assert!(chosen.all(|name| names.contains(name.as_str())));
}

#[test]
fn every_rule_is_said_in_its_sentence() {
    let file = File::read();
    let fields = file.fields();
    for case in &file.cases {
        let checked = check(&case.rule, &fields).expect("a right rule");
        let said = checked.sentence(|field, named| file.name(field, named));
        assert_eq!(said, case.sentence);
    }
}

#[test]
fn every_person_fits_the_rules_the_file_names() {
    let file = File::read();
    let fields = file.fields();
    let mut answers = 0;
    for person in &file.people {
        let known = file.known(person);
        let one = OnePerson {
            ids: &[],
            known: &known,
            now: file.now,
        };
        for case in &file.cases {
            let rule = answered(&case.rule, &fields);
            let expected = case.people.contains(&person.name);
            let (name, sentence) = (&person.name, &case.sentence);
            assert_eq!(rule.ask(&one), expected, "{name}: {sentence}");
            answers += 1;
        }
    }
    assert_eq!(answers, 70 * 95);
}

/// A backend that writes down what it is asked, as a query would be written.
struct Written;

impl Backend for Written {
    type Part = String;

    fn ask(&self, asked: &Asked<'_>) -> String {
        format!("{} {}", asked.field.name, word_of(asked.test))
    }

    fn held(&self, ids: &[ContactId]) -> String {
        format!("one of {}", ids.len())
    }

    fn all(&self, parts: Vec<String>) -> String {
        format!("({})", parts.join(" and "))
    }

    fn any(&self, parts: Vec<String>) -> String {
        format!("({})", parts.join(" or "))
    }

    fn not(&self, part: String) -> String {
        format!("not {part}")
    }
}

#[test]
fn another_backend_answers_single_tests_and_the_library_puts_them_together() {
    let file = File::read();
    let fields = file.fields();
    let last = &file.cases[79].rule;
    let expected =
        "not (people.tag any-of or (people.country any-of and not subscribers.status any-of))";
    assert_eq!(answered(last, &fields).ask(&Written), expected);
}

#[test]
fn a_caller_learns_which_names_a_sentence_needs() {
    let file = File::read();
    let fields = file.fields();
    let first = &file.cases[0].rule;
    let checked = check(first, &fields).expect("a right rule");
    let needed = checked.needs_names();
    let needed: Vec<(&str, bool)> = needed
        .iter()
        .map(|(field, named)| (field.name.as_str(), matches!(named, Named::About(_))))
        .collect();
    assert_eq!(
        needed,
        [("subscribers.status", true), ("people.tag", false)]
    );
    let asks = checked.asks();
    let asks: Vec<String> = asks.iter().map(ToString::to_string).collect();
    assert_eq!(asks, ["people.country", "people.tag", "subscribers.status"]);
}

#[test]
fn everything_a_field_does_not_take_is_said_at_once() {
    let fields = File::read().fields();
    let paint = "00000000-0000-4000-8000-00000000a003";
    let rule = json!({ "all": [
        { "where": { "field": "people.shoe-size", "test": { "equals": 42 } } },
        { "not": { "where": { "field": "people.country", "test": { "contains": "D" } } } },
        { "any": [] },
        { "not": { "where": { "field": "people.tag", "about": paint, "test": { "any-of": ["t-beta"] } } } },
        { "where": { "field": "people.country", "test": { "none-of": ["DE", "de"] } } },
        { "where": { "field": "people.trial", "about": paint, "test": { "any-of": ["yes"] } } },
    ] });
    let (code, errors) = refused(rule, &fields);
    assert_eq!(code, "validation_failed");
    let expected = [
        ("rule.all.2.any", "needs at least one condition"),
        (
            "rule.all.0.where.field",
            "names a field that does not exist: people.shoe-size",
        ),
        ("rule.all.1.not.where.test", "cannot be compared this way"),
        (
            "rule.all.3.not.where.about",
            "cannot be given for this field",
        ),
        ("rule.all.4.where.test", "must be one of its choices"),
        ("rule.all.5.where.about", "cannot be given for this field"),
        ("rule.all.5.where.test", "cannot be compared this way"),
    ];
    let expected = expected.map(|(place, words)| (place.to_owned(), words.to_owned()));
    assert_eq!(errors, expected);
}

#[test]
fn a_rule_about_a_part_that_is_off_names_the_field() {
    let file = File::read();
    let is_of_scoring = |name: &str| name.starts_with("scoring.");
    let (off, on): (Vec<_>, Vec<_>) = file
        .fields
        .into_iter()
        .partition(|field| is_of_scoring(field.name.as_str()));
    let fields = Fields::new(on).and_off(off);
    let score = json!({ "where": { "field": "scoring.score", "test": { "more-than": 80 } } });
    let problem = check(&rule(score), &fields).expect_err("a refusal");
    assert_eq!(
        (problem.status, &*problem.code),
        (409, "field_not_available")
    );
    let sentence = "This rule asks about score, which belongs to a part that is off here.";
    assert_eq!(problem.message, sentence);
}
