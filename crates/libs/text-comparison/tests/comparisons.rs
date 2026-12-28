// SPDX-License-Identifier: Apache-2.0
//! Stored comparisons with their sentences, chances worked out with whole numbers, and simulated comparisons.

#![allow(clippy::expect_used, reason = "a test stops at a case it cannot read")]

use ever_pinler_text_comparison::{
    Comparison, Counted, Letter, Sent, State, Text, Wrong, people_needed, verdict,
};
use serde::Deserialize;
use time::OffsetDateTime;
use time::macros::{datetime, format_description};

const FIRST: OffsetDateTime = datetime!(2027-03-01 09:00 UTC);
const LAST: OffsetDateTime = datetime!(2027-03-01 10:00 UTC);
const LATER: OffsetDateTime = datetime!(2027-03-04 09:00 UTC);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    texts: Vec<(u32, u32)>,
    #[serde(default = "seven_hundred_fifty")]
    planned: u32,
    counted: Option<String>,
    #[serde(default = "yes")]
    is_sent: bool,
    last: Option<String>,
    now: Option<String>,
    #[serde(default)]
    is_stopped: bool,
    words: String,
}

const fn seven_hundred_fifty() -> u32 {
    750
}

const fn yes() -> bool {
    true
}

fn moment(text: Option<&String>, usual: OffsetDateTime) -> OffsetDateTime {
    let form = format_description!(
        "[year]-[month]-[day] [hour]:[minute]:[second] [offset_hour sign:mandatory]"
    );
    text.map_or(usual, |text| OffsetDateTime::parse(text, form).expect(text))
}

fn texts(numbers: &[(u32, u32)]) -> Vec<Text> {
    numbers
        .iter()
        .map(|&(did, people)| Text { people, did })
        .collect()
}

/// A comparison whose mails went out three days ago.
fn comparison(planned: u32, numbers: &[(u32, u32)]) -> Comparison {
    Comparison {
        counted: Counted::Clicked,
        planned,
        texts: texts(numbers),
        sent: Some(Sent {
            first: FIRST,
            last: LAST,
        }),
        is_stopped: false,
    }
}

#[test]
fn stored_comparisons_have_their_sentence() {
    let cases: Vec<Case> = serde_json::from_str(include_str!("cases.json")).expect("the cases");
    assert_eq!(cases.len(), 71);
    for case in &cases {
        let mut given = comparison(case.planned, &case.texts);
        given.counted = match case.counted.as_deref() {
            None => Counted::Clicked,
            Some("answered") => Counted::Answered,
            Some(other) => {
                assert_eq!(other, "filled-in");
                Counted::FilledIn
            }
        };
        given.is_stopped = case.is_stopped;
        given.sent = case.is_sent.then(|| Sent {
            first: FIRST,
            last: moment(case.last.as_ref(), LAST),
        });
        let found = verdict(&given, moment(case.now.as_ref(), LATER)).expect(&case.words);
        assert_eq!(found.words(), case.words);
    }
}

/// The chance that stands in a state, with the two texts it is about.
fn chance_of(numbers: &[(u32, u32)]) -> (Letter, Letter, f64) {
    let found = verdict(&comparison(1, numbers), LATER).expect("a verdict");
    match found.state() {
        State::Better { text, next, chance } => (*text, *next, *chance),
        State::NoDifference {
            highest,
            widest,
            chance,
            ..
        } => (*highest, *widest, *chance),
        other => unreachable!("{other:?}"),
    }
}

#[test]
fn chances_are_those_of_the_exact_test() {
    for (one, two, right) in [
        ((24, 800), (49, 800), 0.003_756),
        ((24, 800), (29, 800), 0.576_717),
        ((40, 800), (47, 800), 0.508_500),
        ((40, 800), (60, 800), 0.049_247),
        ((0, 800), (6, 800), 0.030_957),
        ((0, 800), (0, 800), 1.0),
        ((24, 800), (25, 800), 1.0),
        ((20, 20), (14, 20), 0.020_196),
        ((1, 50), (7, 50), 0.059_446),
        ((100, 2515), (150, 2520), 0.001_436),
        ((1500, 50_000), (1700, 50_000), 0.000_348),
    ] {
        for pair in [[one, two], [two, one]] {
            let (_, _, found) = chance_of(&pair);
            assert!((found - right).abs() < 0.000_001, "{pair:?}: {found}");
        }
    }
    // Numbers at the end of what fits, where a chance is nothing or all.
    let most = u32::MAX;
    for (pair, right) in [
        ([(0, most), (most, most)], 0.0),
        ([(most, most), (most, most)], 1.0),
        ([(0, most), (0, 1)], 1.0),
        ([(1, 1), (0, most)], 0.0),
    ] {
        let (_, _, found) = chance_of(&pair);
        assert!((found - right).abs() < 0.000_001, "{pair:?}: {found}");
    }
}

#[test]
fn people_are_as_many_as_the_gap_needs() {
    for (usual, wanted, texts, right) in [
        (0.03, 0.06, 2, Some(746)),
        (0.06, 0.03, 2, Some(746)),
        (0.10, 0.15, 2, Some(683)),
        (0.03, 0.045, 2, Some(2515)),
        // Three and four texts are three and six pairs, and each pair gets its part of the 5 in 100.
        (0.03, 0.06, 3, Some(995)),
        (0.03, 0.06, 4, Some(1151)),
        (0.10, 0.15, 3, Some(911)),
        (0.10, 0.15, 4, Some(1054)),
        (0.03, 0.03, 2, None),
        (0.03, 0.030_000_1, 2, None),
        (0.0, 0.06, 2, None),
        (0.03, 1.0, 2, None),
        (-0.03, 0.06, 2, None),
        (f64::NAN, 0.06, 2, None),
        (0.03, f64::INFINITY, 2, None),
        (0.03, 0.06, 1, None),
        (0.03, 0.06, 5, None),
    ] {
        assert_eq!(
            people_needed(usual, wanted, texts),
            right,
            "{usual} {wanted} {texts}"
        );
    }
}

#[test]
fn nothing_is_said_before_the_people_and_the_days_are_there() {
    let days = [
        datetime!(2027-03-01 09:00 UTC),
        datetime!(2027-03-02 23:00 UTC),
        datetime!(2027-03-03 09:59:59 UTC),
    ];
    for now in days {
        let state = verdict(&comparison(750, &[(0, 900), (400, 900)]), now).expect("a verdict");
        assert!(matches!(state.state(), State::TooEarly { .. }), "{now}");
    }
    for people in [0, 1, 300, 749] {
        for did in [0, people / 2, people] {
            let given = comparison(750, &[(did, people), (900, 900)]);
            for now in [LATER, datetime!(2028-03-04 09:00 UTC)] {
                let found = verdict(&given, now).expect("a verdict");
                assert!(
                    matches!(found.state(), State::TooEarly { .. }),
                    "{did} of {people}"
                );
                assert!(found.words().starts_with("Too early to say. "));
            }
        }
    }
}

#[test]
fn what_is_no_comparison_is_refused() {
    let two = [(1, 10), (2, 10)];
    for (given, wrong) in [
        (comparison(10, &[]), Wrong::Texts),
        (comparison(10, &two[..1]), Wrong::Texts),
        (comparison(10, &[(1, 10); 5]), Wrong::Texts),
        (comparison(0, &two), Wrong::Planned),
        (comparison(10, &[(1, 10), (11, 10)]), Wrong::Counts),
    ] {
        assert_eq!(verdict(&given, LATER), Err(wrong));
    }
}

/// A row of numbers that looks random and is the same every time.
struct Row(u64);

impl Row {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        let [a, b, c, d, ..] = (mixed ^ (mixed >> 31)).to_be_bytes();
        f64::from(u32::from_be_bytes([a, b, c, d])) / (f64::from(u32::MAX) + 1.0)
    }
}

/// How often so many people or fewer click, for each number of them.
fn at_most(people: u32, share: f64) -> Vec<f64> {
    let mut all = Vec::new();
    let (mut part, mut sum) = ((1.0 - share).powf(f64::from(people)), 0.0);
    for did in 0..=people {
        sum += part;
        all.push(sum);
        part *= f64::from(people - did) / f64::from(did + 1) * share / (1.0 - share);
    }
    all
}

/// Of 10,000 comparisons of texts with these shares: how many name a better one.
fn named(row: &mut Row, planned: u32, shares: &[f64]) -> u32 {
    let tables: Vec<_> = shares
        .iter()
        .map(|share| at_most(planned, *share))
        .collect();
    let mut named = 0;
    for _ in 0..10_000 {
        let numbers: Vec<_> = tables
            .iter()
            .map(|table| {
                let place = row.next();
                let did = table.partition_point(|sum| *sum < place);
                (u32::try_from(did).expect("a number").min(planned), planned)
            })
            .collect();
        let found = verdict(&comparison(planned, &numbers), LATER).expect("a verdict");
        named += u32::from(matches!(found.state(), State::Better { .. }));
    }
    named
}

#[test]
fn equal_texts_get_a_winner_in_at_most_five_of_a_hundred() {
    let mut row = Row(2027);
    for texts in 2..=4 {
        for (usual, wanted) in [(0.03, 0.06), (0.10, 0.15), (0.30, 0.40)] {
            let planned = people_needed(usual, wanted, texts).expect("a number");
            let equal = named(&mut row, planned, &vec![usual; texts]);
            assert!(equal <= 500, "{texts} texts, {usual}: {equal}");
        }
    }
}

#[test]
fn a_real_gap_is_seen_in_most_comparisons() {
    let mut row = Row(12);
    for (usual, wanted) in [(0.03, 0.06), (0.10, 0.15), (0.30, 0.40)] {
        let planned = people_needed(usual, wanted, 2).expect("a number");
        let seen = named(&mut row, planned, &[usual, wanted]);
        assert!(
            (7_500..=8_500).contains(&seen),
            "{usual} to {wanted}: {seen}"
        );
    }
}
