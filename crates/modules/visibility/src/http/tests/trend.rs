// SPDX-License-Identifier: Apache-2.0
//! The points of a chart, which the database adds up, against the same days added up here one by one: every measure, a
//! chart with a point a day and one with a point a week, with days left out, answers nobody read yet, and a competitor
//! that fewer answers were read for.

use std::collections::BTreeMap;

use axum::http::{Method, StatusCode};
use ever_pinler_core::id::SystemIds;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_test_utils::{TEST_NOW, two_workspaces};
use sea_orm::entity::prelude::*;
use serde_json::Value;
use time::{Date, Duration};

use super::{server, the_brand};
use crate::domain::caps::day_of;
use crate::domain::days::{CompanyDay, Counts, Pair, PairDay};
use crate::domain::trend::{KEPT, Step, points};
use crate::store::days::{Writing, write};
use crate::store::figures::{Days, Filter, period};
use crate::store::trend::{Chart, Sums};

/// How long the days go back.
const LONG: i64 = 170;

/// Numbers that look random and are the same in every run.
struct Dice(u64);

impl Dice {
    fn up_to(&mut self, most: i32) -> i32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        let sides = u64::try_from(most + 1).expect("a number of sides");
        i32::try_from(self.0 % sides).expect("a side")
    }
}

fn a_company_day(dice: &mut Dice, read: i32) -> CompanyDay {
    let named = dice.up_to(read);
    let placed = dice.up_to(named);
    let positive = dice.up_to(named);
    let negative = dice.up_to(named - positive);
    CompanyDay {
        named,
        placed,
        position_sum: i64::from(placed) + i64::from(dice.up_to(3 * placed)),
        first_places: 0,
        positive,
        negative,
        neutral: named - positive - negative,
        ..CompanyDay::default()
    }
}

/// The counts of one day of six pairs. A third of the pairs has no answer, and of some no answer was read yet.
fn a_day(dice: &mut Dice, pairs: &[Pair], companies: &[Uuid]) -> Counts {
    let mut counts = Counts::default();
    for pair in pairs {
        if dice.up_to(2) == 0 {
            continue;
        }
        let answered = 1 + dice.up_to(4);
        let of_pair = PairDay {
            planned: answered,
            answered,
            ..PairDay::default()
        };
        counts.pairs.insert(pair.clone(), of_pair);
        let read = dice.up_to(answered);
        for (place, company) in companies.iter().enumerate() {
            // The last company came later, so fewer answers were read for it.
            let is_last = place + 1 == companies.len();
            let read = if is_last { dice.up_to(read) } else { read };
            if read == 0 {
                continue;
            }
            let key = (pair.clone(), *company);
            counts.reads.insert(key.clone(), read);
            let told = a_company_day(dice, read);
            if told.named > 0 {
                counts.companies.insert(key, told);
            }
        }
    }
    counts
}

/// What one pair says of a company at a point.
#[derive(Default, Clone, Copy)]
struct Told {
    read: i32,
    of: CompanyDay,
}

/// The counts of a pair by company over the days of a point, or of the day it is kept from.
fn told_by(
    days: &BTreeMap<Date, Counts>,
    pair: &Pair,
    from: Date,
    to: Date,
) -> BTreeMap<Uuid, Told> {
    let mut told: BTreeMap<Uuid, Told> = BTreeMap::new();
    for counts in days.range(from..=to).map(|(_, counts)| counts) {
        for ((of, company), read) in &counts.reads {
            if of == pair {
                told.entry(*company).or_default().read += read;
            }
        }
        for ((of, company), day) in &counts.companies {
            if of == pair {
                let sum = &mut told.entry(*company).or_default().of;
                sum.named += day.named;
                sum.placed += day.placed;
                sum.position_sum += day.position_sum;
                sum.positive += day.positive;
                sum.neutral += day.neutral;
                sum.negative += day.negative;
            }
        }
    }
    told
}

/// A point by hand: each pair with what it says there, and how many of them keep an earlier day.
fn a_point(
    days: &BTreeMap<Date, Counts>,
    pairs: &[Pair],
    first: Date,
    last: Date,
) -> (Vec<BTreeMap<Uuid, Told>>, i64) {
    let mut found = Vec::new();
    let mut kept = 0;
    for pair in pairs {
        let own = told_by(days, pair, first, last);
        if !own.is_empty() {
            found.push(own);
            continue;
        }
        let earlier = (1..=KEPT).map(|age| first - Duration::days(age));
        let earlier = earlier.map(|day| told_by(days, pair, day, day));
        if let Some(earlier) = earlier.into_iter().find(|told| !told.is_empty()) {
            found.push(earlier);
            kept += 1;
        }
    }
    (found, kept)
}

fn part(one: i64, of: i64) -> f64 {
    let whole = |count: i64| f64::from(i32::try_from(count).expect("a small count"));
    whole(one) / whole(of)
}

/// The value of a company at a point, by hand.
fn value(measure: &str, point: &[BTreeMap<Uuid, Told>], company: Uuid) -> Option<f64> {
    let told: Vec<Told> = point
        .iter()
        .filter_map(|pair| pair.get(&company))
        .copied()
        .collect();
    let share = |told: &Told| part(told.of.named.into(), told.read.into());
    let sum = |of: fn(&CompanyDay) -> i64| told.iter().map(|one| of(&one.of)).sum::<i64>();
    match measure {
        "visibility" => {
            let pairs = i64::try_from(told.len()).expect("a small count");
            (pairs > 0).then(|| told.iter().map(share).sum::<f64>() * part(1, pairs))
        }
        "shareOfVoice" => {
            let whole: f64 = point.iter().flat_map(BTreeMap::values).map(share).sum();
            (whole > 0.0).then(|| told.iter().map(share).sum::<f64>() / whole)
        }
        "position" => {
            let placed = sum(|of| of.placed.into());
            (placed > 0).then(|| part(sum(|of| of.position_sum), placed))
        }
        _ => {
            let (good, plain) = (sum(|of| of.positive.into()), sum(|of| of.neutral.into()));
            let all = good + plain + sum(|of| of.negative.into());
            (all > 0).then(|| part(100 * good + 50 * plain, all))
        }
    }
}

#[tokio::test]
async fn a_chart_shows_what_its_days_say_added_up_one_by_one() {
    let server = server().await;
    let brand = server.brand_company(the_brand()).await;
    let companies = [
        brand,
        server.competitor("Glow Desk").await,
        server.competitor("Salon Pilot").await,
    ];
    let pairs = ["US", "DE", "FR", "ES", "IT", "PL"].map(|country| Pair {
        prompt: server.setup.prompt,
        engine: server.setup.engine,
        country: country.to_owned(),
    });
    let mut dice = Dice(0x5EED_CAFE);
    let last = day_of(TEST_NOW);
    let mut days = BTreeMap::new();
    let txn = server.txn().await;
    let write_day = async |day, counts: &Counts| {
        let to = Writing {
            txn: &txn,
            ids: &SystemIds,
            project: server.project,
            day,
            now: TEST_NOW,
        };
        write(&to, counts.clone()).await.expect("counts");
    };
    for age in 0..LONG {
        // Some days have nothing at all, so a pair is also kept to its fourth day and no longer.
        let day = last - Duration::days(age);
        let counts = if age % 17 > 11 {
            Counts::default()
        } else {
            a_day(&mut dice, &pairs, &companies)
        };
        write_day(day, &counts).await;
        days.insert(day, counts);
    }
    // Late answers: two days are counted again, one of them now without any.
    for (age, counts) in [
        (60, a_day(&mut dice, &pairs, &companies)),
        (75, Counts::default()),
    ] {
        let day = last - Duration::days(age);
        write_day(day, &counts).await;
        days.insert(day, counts);
    }
    txn.commit().await.expect("committed");
    server.weeks_are_their_days().await;

    // The weeks of a long period are read as weeks, and it may begin and end on any day of one.
    let mut periods = vec![(30, 0), (89, 3), (90, 0), (110, 0), (111, 1)];
    periods.extend((0..6).map(|_| {
        let end = i64::from(dice.up_to(20));
        (90 + i64::from(dice.up_to(50)), end)
    }));
    for (long, end) in periods {
        let last = last - Duration::days(end);
        let from = last - Duration::days(long);
        let step = Step::of(from, last);
        assert_eq!(step == Step::Week, long >= 90);
        for measure in ["visibility", "shareOfVoice", "position", "tone"] {
            let path = format!("/trend?from={from}&to={last}&measure={measure}");
            let (status, view) = server.send(&server.owner, Method::GET, &path, None).await;
            assert_eq!(status, StatusCode::OK, "{view}");
            let firsts = points(from, last, step);
            assert_eq!(view["points"].as_array().map(Vec::len), Some(firsts.len()));
            for (place, first) in firsts.iter().enumerate() {
                let next = firsts
                    .get(place + 1)
                    .map_or(last, |next| *next - Duration::DAY);
                let (told, kept) = a_point(&days, &pairs, Ord::max(*first, from), next);
                let about = format!("{measure} of {first}, {from} to {last}");
                let shown = &view["points"][place];
                assert_eq!(shown["keptPairs"], kept, "{about}");
                let answers = told
                    .iter()
                    .map(|pair| pair.values().map(|one| one.read).max());
                let answers: i32 = answers.map(Option::unwrap_or_default).sum();
                assert_eq!(shown["answers"], answers, "{about}");
                for company in view["companies"].as_array().into_iter().flatten() {
                    let id: Uuid = company["id"]
                        .as_str()
                        .and_then(|id| id.parse().ok())
                        .expect("an id");
                    let expected = value(measure, &told, id);
                    let found = company["values"][place].as_f64();
                    let is_near = match (found, expected) {
                        (Some(found), Some(expected)) => (found - expected).abs() < 1e-9,
                        (None, None) => true,
                        _ => false,
                    };
                    assert!(is_near, "{about}: {found:?} is not {expected:?}");
                }
            }
        }
    }
}

#[tokio::test]
async fn a_large_import_moves_no_figure_before_its_answers_are_read() {
    let server = server().await;
    let brand = server.brand_company(the_brand()).await;
    let day = day_of(TEST_NOW);
    let pair = Pair {
        prompt: server.setup.prompt,
        engine: server.setup.engine,
        country: "US".to_owned(),
    };
    let named = CompanyDay {
        named: 8,
        ..CompanyDay::default()
    };
    let shown = async |answered: i32, read: i32| {
        let of_pair = PairDay {
            planned: answered,
            answered,
            ..PairDay::default()
        };
        let read = (read > 0).then_some(((pair.clone(), brand), read));
        let counts = Counts {
            pairs: BTreeMap::from([(pair.clone(), of_pair)]),
            companies: read.iter().map(|(key, _)| (key.clone(), named)).collect(),
            reads: read.into_iter().collect(),
            ..Counts::default()
        };
        let txn = server.txn().await;
        let to = Writing {
            txn: &txn,
            ids: &SystemIds,
            project: server.project,
            day,
            now: TEST_NOW,
        };
        write(&to, counts).await.expect("counts");
        txn.commit().await.expect("committed");
        let mut found = Vec::new();
        for (path, value) in [
            ("/overview?days=1", "/companies/0/visibility/value"),
            ("/trend?days=1", "/companies/0/values/0"),
        ] {
            let (status, view) = server.send(&server.owner, Method::GET, path, None).await;
            assert_eq!(status, StatusCode::OK, "{view}");
            found.push(view.pointer(value).and_then(Value::as_f64));
        }
        found
    };
    assert_eq!(shown(10, 10).await, [Some(0.8); 2]);
    assert_eq!(
        shown(5_000, 10).await,
        [Some(0.8); 2],
        "4,990 wait to be read"
    );
    assert_eq!(shown(5_000, 0).await, [None; 2], "nothing, and not 0 %");
}

/// Days with many and with few answers, so that the mean of the points is another one than the value of the period: by the
/// points the last competitor would be shown, and by the period the one before it.
#[tokio::test]
async fn a_chart_shows_the_competitors_that_the_table_says_are_closest() {
    let server = server().await;
    let brand = server.brand_company(the_brand()).await;
    let mut named = vec![(brand, [6, 1])];
    for (name, counts) in [
        ("Glow Desk", [6, 1]),
        ("Salon Pilot", [6, 1]),
        ("Chair Time", [6, 1]),
        ("Cut Plan", [5, 2]),
        ("Book Mirror", [7, 1]),
    ] {
        named.push((server.competitor(name).await, counts));
    }
    let pair = Pair {
        prompt: server.setup.prompt,
        engine: server.setup.engine,
        country: "US".to_owned(),
    };
    let last = day_of(TEST_NOW);
    let txn = server.txn().await;
    for (place, read) in [10, 2].into_iter().enumerate() {
        let told = named.iter().map(|(company, counts)| {
            let day = CompanyDay {
                named: counts[place],
                ..CompanyDay::default()
            };
            ((pair.clone(), *company), day)
        });
        let of_pair = PairDay {
            planned: read,
            answered: read,
            ..PairDay::default()
        };
        let counts = Counts {
            pairs: BTreeMap::from([(pair.clone(), of_pair)]),
            companies: told.collect(),
            reads: named
                .iter()
                .map(|(company, _)| ((pair.clone(), *company), read))
                .collect(),
            ..Counts::default()
        };
        let to = Writing {
            txn: &txn,
            ids: &SystemIds,
            project: server.project,
            day: last - Duration::days(i64::try_from(place).expect("a small count")),
            now: TEST_NOW,
        };
        write(&to, counts).await.expect("counts");
    }
    txn.commit().await.expect("committed");
    let read = async |path: &str| {
        let (status, view) = server.send(&server.owner, Method::GET, path, None).await;
        assert_eq!(status, StatusCode::OK, "{view}");
        view["companies"].as_array().cloned().unwrap_or_default()
    };
    let table = read("/overview?days=2").await;
    let value = |one: &Value| one["visibility"]["value"].as_f64();
    let own = value(&table[0]).expect("the figure of the brand");
    let mut closest: Vec<(f64, &str)> = table[1..]
        .iter()
        .filter_map(|one| {
            let far = (value(one)? - own).abs();
            Some((far, one["name"].as_str().expect("a name")))
        })
        .collect();
    assert_eq!(closest.len(), 5, "no answer was read for the sixth");
    closest.sort_by(|one, other| one.0.total_cmp(&other.0).then_with(|| one.1.cmp(other.1)));
    let expected: Vec<&str> = closest.into_iter().take(4).map(|(_, name)| name).collect();
    assert!(expected.contains(&"Cut Plan"), "{expected:?}");
    let chart = read("/trend?days=2").await;
    let shown: Vec<&str> = chart[1..]
        .iter()
        .filter_map(|one| one["name"].as_str())
        .collect();
    assert_eq!(shown, expected);
}

/// Left to the row policy, Postgres asks for the workspace of every row, and a year has a million of them.
#[tokio::test]
async fn the_statements_of_the_figures_name_the_workspace() {
    let server = server().await;
    let brand = server.brand_company(the_brand()).await;
    let (app, statements) = server.database.app_naming_workspaces().await;
    let scope = TenantScope::for_workspace(two_workspaces()[0].id);
    let txn = app.tenant_txn(&scope).await.expect("a transaction");
    let last = day_of(TEST_NOW);
    let days = Days {
        from: last - Duration::days(LONG),
        to: last,
    };
    let some = vec![server.setup.prompt];
    let narrow = Filter {
        engines: vec!["fake-search".to_owned()],
        prompts: some.clone(),
        personas: some,
        countries: vec!["US".to_owned()],
        tags: vec!["booking".to_owned()],
        intents: vec!["commercial".to_owned()],
        branded: Some(false),
    };
    for filter in [Filter::default(), narrow] {
        let chart = Chart {
            workspace: scope.workspace().uuid(),
            project: server.project,
            filter: &filter,
            days,
        };
        for sums in [
            Sums::Shares(&[brand]),
            Sums::AllShares,
            Sums::Counts(&[brand]),
        ] {
            chart.sums(&txn, sums).await.expect("a chart");
        }
        period(&txn, server.project, &filter, days)
            .await
            .expect("the figures");
    }
    assert_eq!(statements.left_out(), Vec::<String>::new());
}
