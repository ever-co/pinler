// SPDX-License-Identifier: Apache-2.0
//! Every formula against golden cases that were worked out apart from this code, and the rules that hold for any period.

use serde::Deserialize;

use super::*;

const GOLDEN: &str = include_str!("../../../fixtures/figures-golden.json");
/// What two ways of summing may differ by.
const NEAR: f64 = 1e-9;

#[derive(Deserialize)]
struct Golden {
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    name: String,
    before: Vec<GoldenPair>,
    after: Vec<GoldenPair>,
    expected: Expected,
}

#[derive(Deserialize)]
struct GoldenPair {
    prompt: u128,
    engine: u128,
    country: String,
    planned: i64,
    answered: i64,
    companies: BTreeMap<String, GoldenCompany>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoldenCompany {
    named: i64,
    recommended: i64,
    position_sum: i64,
    placed: i64,
    position_squares: i64,
    first_places: i64,
    positive: i64,
    neutral: i64,
    mixed: i64,
    negative: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Expected {
    brand: ExpectedCompany,
    rival: ExpectedCompany,
    share_of_voice: Both<BTreeMap<String, ExpectedShare>>,
    share_of_recommendations: Both<BTreeMap<String, ExpectedShare>>,
}

#[derive(Deserialize)]
struct Both<T> {
    before: T,
    after: T,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExpectedCompany {
    visibility: ExpectedPair,
    position: ExpectedPair,
    first_place: ExpectedPair,
    tone: ExpectedPair,
    parts: Option<ExpectedParts>,
}

#[derive(Deserialize)]
struct ExpectedPair {
    before: Option<ExpectedFigure>,
    after: Option<ExpectedFigure>,
    change: Option<ExpectedChange>,
}

#[derive(Deserialize)]
struct ExpectedFigure {
    value: f64,
    low: f64,
    high: f64,
    error: f64,
    answers: i64,
    pairs: usize,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExpectedShare {
    #[serde(flatten)]
    figure: ExpectedFigure,
    mentions: i64,
    of_mentions: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExpectedChange {
    by: f64,
    is_clear: bool,
}

#[derive(Deserialize)]
struct ExpectedParts {
    same: f64,
    engines: f64,
    prompts: f64,
    others: f64,
}

fn golden() -> Vec<Case> {
    let golden: Golden = serde_json::from_str(GOLDEN).expect("the golden cases");
    golden.cases
}

fn id_of(company: &str) -> Uuid {
    Uuid::from_u128(match company {
        "brand" => 1,
        "rival" => 2,
        _ => 3,
    })
}

fn period(pairs: &[GoldenPair]) -> Period {
    let counted = pairs.iter().map(|pair| {
        let companies = pair.companies.iter().map(|(name, counts)| {
            let counts = CompanyPeriod {
                named: counts.named,
                recommended: counts.recommended,
                knows_nothing: 0,
                position_sum: counts.position_sum,
                placed: counts.placed,
                position_squares: counts.position_squares,
                first_places: counts.first_places,
                positive: counts.positive,
                neutral: counts.neutral,
                mixed: counts.mixed,
                negative: counts.negative,
            };
            (id_of(name), counts)
        });
        let key = Pair {
            prompt: Uuid::from_u128(pair.prompt),
            engine: Uuid::from_u128(pair.engine),
            country: pair.country.clone(),
        };
        let counts = PairPeriod {
            planned: pair.planned,
            answered: pair.answered,
            reads: read_for_all(pair.answered),
            companies: companies.collect(),
        };
        (key, counts)
    });
    counted.collect()
}

/// Answers read for each of the three companies.
fn read_for_all(answers: i64) -> Vec<Read> {
    let companies = ["brand", "rival", "other"].map(id_of).into();
    let read = Read { answers, companies };
    (answers > 0).then_some(read).into_iter().collect()
}

fn near(found: f64, expected: f64) -> bool {
    (found - expected).abs() < NEAR
}

fn assert_figure(found: Option<Figure>, expected: Option<&ExpectedFigure>, about: &str) {
    let (found, expected) = match (found, expected) {
        (None, None) => return,
        (Some(found), Some(expected)) => (found, expected),
        (found, expected) => panic!("{about}: {found:?}, expected {}", expected.is_some()),
    };
    let numbers = [
        (found.value, expected.value),
        (found.low, expected.low),
        (found.high, expected.high),
        (found.error, expected.error),
    ];
    for (found, expected) in numbers {
        assert!(near(found, expected), "{about}: {found} is not {expected}");
    }
    assert_eq!(found.answers, expected.answers, "{about}");
    assert_eq!(found.pairs, expected.pairs, "{about}");
}

fn assert_shares(
    found: &BTreeMap<Uuid, Share>,
    expected: &BTreeMap<String, ExpectedShare>,
    about: &str,
) {
    assert_eq!(found.len(), expected.len(), "{about}");
    for (company, expected) in expected {
        let found = found.get(&id_of(company)).expect("a share");
        assert_figure(Some(found.figure), Some(&expected.figure), about);
        assert_eq!(found.mentions, expected.mentions, "{about}");
        assert_eq!(found.of_mentions, expected.of_mentions, "{about}");
    }
}

type Formula = fn(&Period, Uuid) -> Option<Figure>;

#[test]
fn every_figure_of_a_company_is_the_one_worked_out_by_hand() {
    for case in golden() {
        let (before, after) = (period(&case.before), period(&case.after));
        for (company, expected) in [
            ("brand", &case.expected.brand),
            ("rival", &case.expected.rival),
        ] {
            let id = id_of(company);
            let formulas: [(&str, Formula, &ExpectedPair); 4] = [
                ("visibility", visibility, &expected.visibility),
                ("position", position, &expected.position),
                ("first place", first_place, &expected.first_place),
                ("tone", tone, &expected.tone),
            ];
            for (figure, formula, expected) in formulas {
                let about = format!("{}: {figure} of the {company}", case.name);
                let (was, is) = (formula(&before, id), formula(&after, id));
                assert_figure(was, expected.before.as_ref(), &about);
                assert_figure(is, expected.after.as_ref(), &about);
                let moved = was.zip(is).map(|(was, is)| change(&was, &is));
                match (moved, &expected.change) {
                    (None, None) => {}
                    (Some(moved), Some(expected)) => {
                        assert!(near(moved.by, expected.by), "{about}: {moved:?}");
                        assert_eq!(moved.is_clear, expected.is_clear, "{about}: {moved:?}");
                    }
                    (moved, _) => panic!("{about}: {moved:?}"),
                }
            }
        }
    }
}

#[test]
fn the_shares_are_the_ones_worked_out_by_hand_and_add_up_to_one() {
    for case in golden() {
        let expected = &case.expected;
        let ways = [
            (Voice::Named, &expected.share_of_voice),
            (Voice::Recommended, &expected.share_of_recommendations),
        ];
        for (voice, expected) in ways {
            for (pairs, expected) in [
                (&case.before, &expected.before),
                (&case.after, &expected.after),
            ] {
                let found = shares(&period(pairs), voice);
                let about = format!("{}: {voice:?}", case.name);
                assert_shares(&found, expected, &about);
                let sum: f64 = found.values().map(|share| share.figure.value).sum();
                assert!(found.is_empty() || near(sum, 1.0), "{about}: {sum}");
            }
        }
    }
}

#[test]
fn the_parts_of_a_change_are_the_ones_worked_out_by_hand_and_add_up_to_it() {
    let mut split = 0;
    for case in golden() {
        let (before, after) = (period(&case.before), period(&case.after));
        for (company, expected) in [
            ("brand", &case.expected.brand),
            ("rival", &case.expected.rival),
        ] {
            let id = id_of(company);
            let about = format!("{}: the parts of the {company}", case.name);
            let narrowed = Narrowed::to(&before, &after, id);
            let found = narrowed.parts(|period| visibility(period, id));
            let (Some(found), Some(expected)) = (found, &expected.parts) else {
                assert_eq!(found.is_some(), expected.parts.is_some(), "{about}");
                continue;
            };
            let numbers = [
                (found.same, expected.same),
                (found.engines, expected.engines),
                (found.prompts, expected.prompts),
                (found.others, expected.others),
            ];
            for (found, expected) in numbers {
                assert!(near(found, expected), "{about}: {found} is not {expected}");
            }
            let was = visibility(&before, id).map_or(0.0, |one| one.value);
            let is = visibility(&after, id).map_or(0.0, |one| one.value);
            let sum = found.same + found.engines + found.prompts + found.others;
            assert!(near(sum, is - was), "{about}: {sum}");
            split += 1;
        }
    }
    assert!(split >= 16, "{split} changes were split");
}

type Measured<'a> = &'a dyn Fn(&Period) -> Option<Figure>;

#[test]
fn the_parts_of_every_headline_figure_add_up_to_its_change() {
    let mut split = [0; 4];
    for case in golden() {
        let (before, after) = (period(&case.before), period(&case.after));
        for id in [id_of("brand"), id_of("rival")] {
            let narrowed = Narrowed::to(&before, &after, id);
            let voice =
                |period: &Period| shares(period, Voice::Named).get(&id).map(|one| one.figure);
            let figures: [Measured<'_>; 4] = [
                &|period| visibility(period, id),
                &voice,
                &|period| position(period, id),
                &|period| tone(period, id),
            ];
            for (at, figure) in figures.into_iter().enumerate() {
                let Some(found) = narrowed.parts(figure) else {
                    continue;
                };
                let was = figure(&before).expect("it has parts").value;
                let is = figure(&after).expect("it has parts").value;
                let sum = found.same + found.engines + found.prompts + found.others;
                assert!(near(sum, is - was), "{}: figure {at}: {sum}", case.name);
                split[at] += 1;
            }
        }
    }
    assert!(
        split.iter().all(|cases| *cases >= 8),
        "{split:?} changes were split"
    );
}

#[test]
fn few_answers_never_make_a_clear_change() {
    let figure = |value, answers, pairs| Figure {
        value,
        low: value,
        high: value,
        error: 0.001,
        answers,
        pairs,
    };
    let (low, high) = (figure(0.1, 400, 12), figure(0.9, 400, 12));
    assert!(change(&low, &high).is_clear);
    for few in [figure(0.9, 29, 12), figure(0.9, 400, 2)] {
        assert!(few.is_few());
        assert!(!change(&low, &few).is_clear);
        assert!(!change(&few, &low).is_clear);
    }
    assert!(!figure(0.9, 30, 3).is_few());
}

#[test]
fn a_period_without_answers_has_no_figure() {
    let pair = Pair {
        prompt: Uuid::from_u128(1),
        engine: Uuid::from_u128(1),
        country: "US".to_owned(),
    };
    let unanswered = PairPeriod {
        planned: 4,
        ..PairPeriod::default()
    };
    let period = Period::from([(pair, unanswered)]);
    let brand = id_of("brand");
    assert_eq!(visibility(&period, brand), None);
    assert_eq!(position(&period, brand), None);
    assert_eq!(first_place(&period, brand), None);
    assert_eq!(tone(&period, brand), None);
    assert_eq!(shares(&period, Voice::Named).len(), 0);
    let nothing = Narrowed::to(&period, &period, brand);
    assert_eq!(nothing.parts(|period| visibility(period, brand)), None);
    assert_eq!(coverage(&period), Some(0.0));
    assert_eq!(coverage(&Period::new()), None);
}

#[test]
fn an_answer_nobody_read_yet_moves_no_figure() {
    let pair = |prompt| Pair {
        prompt: Uuid::from_u128(prompt),
        engine: Uuid::from_u128(1),
        country: "US".to_owned(),
    };
    let (brand, rival) = (id_of("brand"), id_of("rival"));
    let read = |answers, companies: &[Uuid]| Read {
        answers,
        companies: companies.into(),
    };
    let named = |named| CompanyPeriod {
        named,
        ..CompanyPeriod::default()
    };
    // Of ten answers four were read, two of them before the rival was tracked. Of the other prompt none was.
    let half = PairPeriod {
        planned: 10,
        answered: 10,
        reads: vec![read(2, &[brand, rival]), read(2, &[brand])],
        companies: BTreeMap::from([(brand, named(2)), (rival, named(1))]),
    };
    let waits = PairPeriod {
        planned: 5,
        answered: 5,
        ..PairPeriod::default()
    };
    let period = Period::from([(pair(1), half), (pair(2), waits.clone())]);
    let of = |company| visibility(&period, company).map(|one| (one.value, one.answers, one.pairs));
    assert_eq!(of(brand), Some((0.5, 4, 1)));
    assert_eq!(of(rival), Some((0.5, 2, 1)));
    assert_eq!(of(id_of("other")), None, "nobody looked for it");
    let voice = shares(&period, Voice::Named);
    let share = &voice[&brand].figure;
    assert_eq!((share.value, share.answers, share.pairs), (0.5, 4, 1));

    let unread = Period::from([(pair(2), waits)]);
    assert_eq!(visibility(&unread, brand), None, "nothing, and not 0 %");
    let unknown = Narrowed::to(&period, &unread, brand);
    assert_eq!(unknown.parts(|period| visibility(period, brand)), None);
    assert_eq!(coverage(&unread), Some(1.0));
}
