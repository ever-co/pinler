// SPDX-License-Identifier: Apache-2.0
//! Rows of days with what is right for each, worked out by hand.

#![allow(clippy::expect_used, reason = "a test stops at a row it cannot read")]

use ever_pinler_number_rules::{Against, Kind, Line, Row, Rule, Rules, Words, judge};
use serde::Deserialize;

/// The words that the module of signals ships.
const ENGLISH: &str = include_str!("../../../modules/signals/data/words.en.yaml");
const GERMAN: &str = include_str!("../../../modules/signals/data/words.de.yaml");

/// The numbers that the module of signals ships.
const RULES: &str = include_str!("../../../modules/signals/data/number-rules.yaml");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    name: String,
    /// The sum by hand, where a row has it.
    #[serde(default)]
    why: String,
    kind: Kind,
    own: bool,
    line: Option<Line>,
    days: Vec<Option<f64>>,
    says: Option<Rule>,
    value: Option<f64>,
    usual: Option<[f64; 3]>,
    quiet: Option<usize>,
}

fn words(file: &str) -> Words {
    #[derive(Deserialize)]
    struct File {
        how_we_know: Words,
    }
    let file: File = serde_saphyr::from_str(file).expect("the words");
    file.how_we_know
}

fn rules() -> Rules {
    Rules::read(RULES).expect("the rules")
}

fn is_near(found: f64, right: f64) -> bool {
    (found - right).abs() < 1e-9
}

fn check(rules: &Rules, cases: &[Case]) {
    for case in cases {
        let row = Row {
            days: &case.days,
            kind: case.kind,
            is_own: case.own,
            line: case.line,
        };
        let found = judge(rules, &row);
        let name = &format!("{}: {}", case.name, case.why);
        assert_eq!(found.map(|found| found.rule), case.says, "{name}");
        assert_eq!(judge(rules, &row), found, "{name}");
        let Some(found) = found else {
            continue;
        };
        let value = case.value.expect(name);
        assert!(is_near(found.value, value), "{name}: {found:?}");
        let (usual, quiet) = match found.against {
            Against::Usual(usual) => (Some([usual.least, usual.middle, usual.most]), None),
            Against::Quiet(days) => (None, Some(days)),
            _ => (None, None),
        };
        assert_eq!(quiet, case.quiet, "{name}");
        assert_eq!(usual.is_some(), case.usual.is_some(), "{name}");
        let pairs = usual.iter().flatten().zip(case.usual.iter().flatten());
        for (found, right) in pairs {
            assert!(is_near(*found, *right), "{name}: {usual:?}");
        }
    }
}

#[test]
fn the_rows_worked_out_by_hand() {
    let cases: Vec<Case> = serde_json::from_str(include_str!("rows.json")).expect("the rows");
    check(&rules(), &cases);
}

#[test]
fn the_rows_of_the_module() {
    let rows = include_str!("../../../modules/signals/tests/number-rules.json");
    let cases: Vec<Case> = serde_json::from_str(rows).expect("the rows");
    assert_eq!(cases.len(), 60);
    check(&rules(), &cases);
}

#[test]
fn a_figure_that_is_no_number_is_a_gap() {
    let mut days = vec![Some(50.0); 30];
    days.push(Some(f64::NAN));
    assert_eq!(judge(&rules(), &Row::of(&days, Kind::Amount)), None);
    days[30] = Some(f64::INFINITY);
    assert_eq!(judge(&rules(), &Row::of(&days, Kind::Amount)), None);
    days[3] = Some(f64::NAN);
    days[30] = Some(90.0);
    let found = judge(&rules(), &Row::of(&days, Kind::Amount)).expect("an unusual day");
    assert_eq!(found.rule, Rule::FarMore);
    assert_eq!(judge(&rules(), &Row::of(&[], Kind::Level)), None);
}

#[test]
fn the_sentence_says_how_we_know() {
    let english = words(ENGLISH);
    let says = |days: &[f64], kind: Kind, line: Option<Line>| {
        let days: Vec<Option<f64>> = days.iter().copied().map(Some).collect();
        let row = Row {
            line,
            ..Row::of(&days, kind)
        };
        let found = judge(&rules(), &row).expect("a finding");
        found.how_we_know(&english, "4 March")
    };
    let mut days = [40.0, 50.0, 60.0].repeat(10);
    days.push(214.0);
    assert_eq!(
        says(&days, Kind::Amount, None),
        "Usual: 40 to 60 a day over the last 30 days. 4 March: 214."
    );
    let mut days = vec![1200.0; 30];
    days.push(1_214_000.0);
    assert_eq!(
        says(&days, Kind::Amount, None),
        "Usual: 1,200 a day over the last 30 days. 4 March: 1,214,000."
    );
    let mut days = vec![0.0; 21];
    days.push(12.0);
    assert_eq!(
        says(&days, Kind::Amount, None),
        "Nothing for 21 days. 4 March: 12."
    );
    let mut days = [0.0, 20.0].repeat(15);
    days.extend([40.0; 6]);
    assert_eq!(
        says(&days, Kind::Amount, None),
        "37.1 a day over the last 7 days, 16 a day over the last 30. 4 March: 40."
    );
    assert_eq!(
        says(&[4.12, 3.94], Kind::Level, Some(Line::Below(4.0))),
        "4.1 before, 3.9 on 4 March. Your line is 4."
    );
    let days = [Some(1.0), Some(1234.56), Some(-0.04)];
    let row = Row {
        line: Some(Line::Below(0.5)),
        ..Row::of(&days, Kind::Level)
    };
    let found = judge(&rules(), &row).expect("a finding");
    assert_eq!(
        found.how_we_know(&words(GERMAN), "4. März"),
        "Vorher 1.235, am 4. März 0. Die Grenze ist 0,5."
    );
}

#[test]
fn a_file_with_a_mistake_is_not_read() {
    for (wrong, right) in [
        ("least_spread: 0", "least_spread: 1"),
        ("least: -5", "least: 5"),
        ("flat_part: -0.1", "flat_part: 0.1"),
        ("least: .nan", "least: 5"),
        ("days_in_a_row: 0", "days_in_a_row: 3"),
        ("long_days: 3", "long_days: 30"),
        ("far_more: 3.0", "far_more: 5.0"),
        ("past_day: 30", "past_days: 30"),
        ("past_days: 30\nsecret: 1", "past_days: 30"),
        ("", "past_days: 30"),
    ] {
        assert!(RULES.contains(right), "{right}");
        let file = RULES.replacen(right, wrong, 1);
        assert!(Rules::read(&file).is_err(), "{wrong}");
    }
    assert!(Rules::read("").is_err());
}
