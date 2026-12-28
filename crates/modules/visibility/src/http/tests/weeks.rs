// SPDX-License-Identifier: Apache-2.0
//! The weeks against their days: what a week counts is what its days count together, whatever changed a day, and a long
//! period has the same figures from its weeks as from its days alone.

use std::collections::BTreeMap;

use ever_pinler_core::clock::Clock as _;
use sea_orm::entity::prelude::*;
use time::{Date, Duration};

use super::Server;
use crate::domain::caps::day_of;
use crate::domain::figures::{Period, Read};
use crate::domain::trend::Step;
use crate::store::counted::Counted;
use crate::store::figures::{Days, Filter, period, sums};
use crate::tables::days::{day_company, day_pair, day_read};
use crate::tables::weeks::{week_company, week_pair, week_read};

/// A week of a pair.
type Week = (Uuid, Date, Uuid, Uuid, String);

macro_rules! week {
    ($row:expr, $day:expr) => {
        (
            $row.project_id,
            Step::Week.begin($day),
            $row.prompt_id,
            $row.engine_id,
            $row.country.clone(),
        )
    };
}

/// All rows of a table.
macro_rules! all {
    ($txn:expr, $table:ident) => {
        $table::Entity::find()
            .all($txn.conn())
            .await
            .expect("the rows")
    };
}

macro_rules! told {
    ($row:expr) => {
        [
            $row.named.into(),
            $row.recommended.into(),
            $row.knows_nothing.into(),
            $row.placed.into(),
            $row.position_sum,
            $row.position_squares,
            $row.first_places.into(),
            $row.positive.into(),
            $row.neutral.into(),
            $row.mixed.into(),
            $row.negative.into(),
        ]
    };
}

impl Server {
    /// Every week row is the sum of its days, and every day is in a week.
    pub(super) async fn weeks_are_their_days(&self) {
        let txn = self.txn().await;
        let mut days = all!(txn, day_pair);
        days.sort_by_key(|row| row.day);
        let mut pairs: BTreeMap<Week, (i32, i32, i32, Option<Date>, i32)> = BTreeMap::new();
        for row in days {
            let week = pairs.entry(week!(row, row.day)).or_default();
            week.0 += row.planned;
            week.1 += row.answered;
            week.2 += row.read;
            if row.read > 0 {
                (week.3, week.4) = (Some(row.day), row.read);
            }
        }
        let weeks = all!(txn, week_pair).into_iter().map(|row| {
            let of = week!(row, row.week);
            let counts = (row.planned, row.answered, row.read);
            (
                of,
                (counts.0, counts.1, counts.2, row.last_day, row.last_read),
            )
        });
        assert_eq!(weeks.collect::<BTreeMap<_, _>>(), pairs);

        let mut reads: BTreeMap<(Week, Vec<Uuid>), i32> = BTreeMap::new();
        for row in all!(txn, day_read) {
            let of = (week!(row, row.day), row.companies.clone());
            *reads.entry(of).or_default() += row.answers;
        }
        let weeks = all!(txn, week_read)
            .into_iter()
            .map(|row| ((week!(row, row.week), row.companies.clone()), row.answers));
        assert_eq!(weeks.collect::<BTreeMap<_, _>>(), reads);

        let mut companies: BTreeMap<(Week, Uuid), [i64; 11]> = BTreeMap::new();
        for row in all!(txn, day_company) {
            let sums = companies
                .entry((week!(row, row.day), row.company_id))
                .or_default();
            let counts: [i64; 11] = told!(row);
            for (sum, count) in sums.iter_mut().zip(counts) {
                *sum += count;
            }
        }
        let weeks = all!(txn, week_company)
            .into_iter()
            .map(|row| ((week!(row, row.week), row.company_id), told!(row)));
        assert_eq!(weeks.collect::<BTreeMap<_, _>>(), companies);
    }
}

/// The same figures in one order, with the answers read for each company in place of the lists they are stored by.
fn in_order(period: Period) -> Vec<String> {
    let read = |reads: &[Read]| {
        let mut answers: BTreeMap<Uuid, i64> = BTreeMap::new();
        for one in reads {
            for company in one.companies.iter() {
                *answers.entry(*company).or_default() += one.answers;
            }
        }
        answers
    };
    let pairs = period.into_iter().map(|(pair, counts)| {
        let reads = read(&counts.reads);
        let (planned, answered) = (counts.planned, counts.answered);
        format!(
            "{pair:?} {planned} {answered} {reads:?} {:?}",
            counts.companies
        )
    });
    pairs.collect()
}

#[tokio::test]
async fn a_long_period_has_the_same_figures_from_its_weeks_as_from_its_days() {
    let (server, _) = Server::ninety_days_counted().await;
    let today = day_of(server.host.clock().now());
    let txn = server.txn().await;
    let workspace = txn.scope().workspace().uuid();
    let countries = vec!["US".to_owned()];
    let filters = [
        Filter::default(),
        Filter {
            countries,
            branded: Some(false),
            ..Filter::default()
        },
    ];
    for filter in &filters {
        let mut has_answers = 0;
        for (long, end) in [(90, 0), (91, 0), (93, 1), (97, 4), (120, 6), (364, 2)] {
            let to = today - Duration::days(end);
            let from = to - Duration::days(long);
            let days = Days { from, to };
            let weeks = period(&txn, server.project, filter, days).await;
            let by_day = Counted::by_day(workspace, server.project, filter, days);
            let by_day = sums(&txn, &by_day).await.expect("the days");
            has_answers += by_day.len();
            assert_eq!(
                in_order(weeks.expect("the weeks")),
                in_order(by_day),
                "{from} to {to}"
            );
        }
        assert!(has_answers > 0);
    }
}
