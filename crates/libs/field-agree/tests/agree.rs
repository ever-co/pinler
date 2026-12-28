// SPDX-License-Identifier: Apache-2.0
//! The cases were worked out by hand and stand in the file beside this one.

#![allow(clippy::expect_used, reason = "a test stops at a case it cannot read")]

use std::collections::BTreeMap;

use ever_pinler_field_agree::{
    Agreed, Agreement, Goes, Record, Side, Value, Winner, agree_field, agree_records, tidy,
};
use serde::Deserialize;
use time::{Duration, OffsetDateTime};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    name: String,
    goes: Goes,
    theirs: Has,
    ours: Has,
    agreed: Option<Agreed>,
    write: Option<Written>,
    emptied: Option<Side>,
    after: Option<Agreed>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Has {
    text: String,
    day: Option<i64>,
}

#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    to: Side,
    value: String,
    lost: Option<String>,
}

fn at(day: i64) -> OffsetDateTime {
    OffsetDateTime::UNIX_EPOCH + Duration::days(day)
}

fn value(has: &Has) -> Value<'_> {
    Value {
        text: &has.text,
        changed_at: has.day.map(at),
    }
}

/// The mark of a value is the value itself, so that a case can be read.
fn same(value: &str) -> String {
    value.to_owned()
}

fn written(agreement: &Agreement<'_>) -> Option<Written> {
    agreement.write.map(|write| Written {
        to: write.to,
        value: write.value.to_owned(),
        lost: write.lost.map(str::to_owned),
    })
}

#[test]
fn the_cases_worked_out_by_hand() {
    let cases: Vec<Case> = serde_json::from_str(include_str!("cases.json")).expect("the cases");
    assert!(cases.len() >= 40);
    for case in cases {
        let agreement = agree_field(
            value(&case.theirs),
            value(&case.ours),
            case.agreed.as_ref(),
            case.goes,
            same,
        );
        assert_eq!(written(&agreement), case.write, "{}", case.name);
        assert_eq!(agreement.emptied, case.emptied, "{}", case.name);
        assert_eq!(agreement.agreed, case.after, "{}", case.name);
    }
}

/// 200 fields over 50 rounds, with changes on both sides in between.
#[test]
fn ten_thousand_rounds_settle_at_once() {
    let mut seed = 11_u64;
    let mut next = |below: usize| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(seed >> 33).expect("a number") % below
    };
    let texts = ["", " ", "Ana", "Ana ", "Anna", "Anne", "é", "e\u{301}"];
    let ways = [
        Goes::BothWays(Winner::Theirs),
        Goes::BothWays(Winner::Ours),
        Goes::BothWays(Winner::Newer),
        Goes::OnlyIn,
        Goes::OnlyOut,
    ];
    for _ in 0..200 {
        let goes = ways[next(ways.len())];
        let mut theirs = Value::of(texts[next(texts.len())]);
        let mut ours = Value::of(texts[next(texts.len())]);
        let mut agreed: Option<Agreed> = None;
        for _ in 0..50 {
            for side in [&mut theirs, &mut ours] {
                if next(3) == 0 {
                    side.text = texts[next(texts.len())];
                    let day = i64::try_from(next(9)).expect("a day");
                    side.changed_at = (next(4) > 0).then(|| at(day));
                }
            }
            let agreement = agree_field(theirs, ours, agreed.as_ref(), goes, same);
            let again = agree_field(theirs, ours, agreed.as_ref(), goes, same);
            assert_eq!(again, agreement);

            if let Some(write) = agreement.write {
                let (target, source) = match write.to {
                    Side::Theirs => (&mut theirs, ours),
                    Side::Ours => (&mut ours, theirs),
                };
                assert_eq!(write.value, source.text);
                assert_ne!(tidy(write.value), "");
                assert!(write.lost.is_none_or(|lost| lost == target.text));
                let had = tidy(target.text);
                let was_agreed = agreed.as_ref().is_some_and(|agreed| agreed.mark == had);
                assert_eq!(write.lost.is_none(), had.is_empty() || was_agreed);
                target.text = write.value;
            }
            agreed = agreement.agreed;

            let second = agree_field(theirs, ours, agreed.as_ref(), goes, same);
            assert_eq!((second.write, second.emptied), (None, None));
            assert_eq!(second.agreed, agreed);
            let is_same = tidy(theirs.text) == tidy(ours.text);
            let is_empty = |value: Value<'_>| tidy(value.text).is_empty();
            let may_differ = matches!(goes, Goes::OnlyIn | Goes::OnlyOut);
            assert!(is_same || may_differ || is_empty(theirs) || is_empty(ours));
        }
    }
}

#[test]
fn a_field_that_was_not_read_is_left_alone() {
    let both = Goes::BothWays(Winner::Theirs);
    let fields = BTreeMap::from([("company", both), ("phone", both), ("role", both)]);
    let theirs = Record::from([("company", Value::of("")), ("role", Value::of("Baker"))]);
    let ours = Record::from([
        ("company", Value::of("Padaria Lua")),
        ("phone", Value::of("+351 910 000 000")),
        ("role", Value::of("Baker")),
        ("score", Value::of("61")),
    ]);
    let mark = |field: &str, value: &str| format!("{field}={value}");
    let found = agree_records(&theirs, &ours, &BTreeMap::new(), &fields, mark);

    let names: Vec<&str> = found.keys().copied().collect();
    assert_eq!(names, ["company", "role"]);
    let write = found["company"].write.expect("the company goes there");
    assert_eq!((write.to, write.value), (Side::Theirs, "Padaria Lua"));
    let agreed = found["role"].agreed.as_ref().expect("a mark");
    assert_eq!(agreed.mark, "role=Baker");
}

#[test]
fn what_was_agreed_is_stored_in_few_words() {
    let plain = Agreed {
        mark: "4f1c".to_owned(),
        emptied: None,
    };
    let text = serde_json::to_string(&plain).expect("text");
    assert_eq!(text, r#"{"mark":"4f1c"}"#);
    let emptied = Agreed {
        emptied: Some(Side::Theirs),
        ..plain
    };
    let text = serde_json::to_string(&emptied).expect("text");
    assert_eq!(text, r#"{"mark":"4f1c","emptied":"theirs"}"#);
    let back: Agreed = serde_json::from_str(&text).expect("the same");
    assert_eq!(back, emptied);
}
