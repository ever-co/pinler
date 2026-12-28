// SPDX-License-Identifier: Apache-2.0
//! The points of a chart over time. A point holds the answers of its day, or of its week when the chart is long. A pair
//! nobody asked that day keeps its last answers for a few days, marked, so one missed sample does not bend the line;
//! after that it leaves the chart. The headline figures never do this.

use std::collections::BTreeMap;

use time::{Date, Duration};
use uuid::Uuid;

use crate::domain::figures::{CompanyPeriod, position_of, real, tone_of};

/// How many days a pair keeps its last answers on a chart: its cycle and three days. A pair that is on is asked at
/// least once a day, so its cycle is a day at most.
pub(crate) const KEPT: i64 = 4;
/// A chart over more days than this has a point a week.
const DAILY: i64 = 90;

/// What one point of a chart stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    Day,
    /// Seven days from a Monday.
    Week,
}

impl Step {
    /// The step of a chart from one day to another.
    pub(crate) fn of(from: Date, to: Date) -> Self {
        if (to - from).whole_days() < DAILY {
            Self::Day
        } else {
            Self::Week
        }
    }

    /// The first day of the point a day belongs to.
    pub(crate) fn begin(self, day: Date) -> Date {
        match self {
            Self::Day => day,
            Self::Week => {
                let into = i64::from(day.weekday().number_days_from_monday());
                day.saturating_sub(Duration::days(into))
            }
        }
    }

    const fn long(self) -> Duration {
        match self {
            Self::Day => Duration::DAY,
            Self::Week => Duration::WEEK,
        }
    }
}

/// The days from the first to the last one, both counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Days {
    pub(crate) from: Date,
    pub(crate) to: Date,
}

/// Some days of a period, and whether they are read one by one or as whole weeks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Part {
    pub(crate) step: Step,
    pub(crate) days: Days,
}

impl Days {
    /// How the period is read. The weeks are added up already, so a long period is its whole weeks and the days that are
    /// left at its two ends, six at most at each.
    pub(crate) fn parts(self) -> Vec<Part> {
        let days = |from, to| Part {
            step: Step::Day,
            days: Self { from, to },
        };
        if Step::of(self.from, self.to) == Step::Day {
            return vec![days(self.from, self.to)];
        }
        let first = Step::Week.begin(self.from.saturating_add(Duration::days(6)));
        let after = Step::Week.begin(self.to.saturating_add(Duration::DAY));
        let last = after.saturating_sub(Duration::DAY);
        let weeks = Part {
            step: Step::Week,
            days: Self {
                from: first,
                to: last,
            },
        };
        let ends = [
            days(self.from, first.saturating_sub(Duration::DAY)),
            days(after, self.to),
        ];
        let ends = ends.into_iter().filter(|one| one.days.from <= one.days.to);
        std::iter::once(weeks).chain(ends).collect()
    }
}

/// A day of a chart and a point its answers stand on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Stands {
    pub(crate) day: Date,
    pub(crate) point: Date,
    /// Set where the answers are kept for a later point: only for a pair without any after this day until that one.
    pub(crate) until: Option<Date>,
}

/// The points of a chart from one day to another: the first day of each.
pub(crate) fn points(from: Date, to: Date, step: Step) -> Vec<Date> {
    let mut points = Vec::new();
    let mut point = step.begin(from);
    while point <= to {
        points.push(point);
        let next = point.saturating_add(step.long());
        if next == point {
            break;
        }
        point = next;
    }
    points
}

/// Where each day of a chart stands: on its own point, and on the later ones its answers may be kept for. The days before
/// `from` serve only to be kept.
pub(crate) fn calendar(from: Date, to: Date, step: Step) -> Vec<Stands> {
    let mut stands = Vec::new();
    for point in points(from, to, step) {
        let first = point.max(from);
        let last = point
            .saturating_add(step.long())
            .saturating_sub(Duration::DAY)
            .min(to);
        let mut day = first;
        while day <= last {
            stands.push(Stands {
                day,
                point,
                until: None,
            });
            day = day.saturating_add(Duration::DAY);
        }
        stands.extend((1..=KEPT).map(|age| Stands {
            day: first.saturating_sub(Duration::days(age)),
            point,
            until: Some(last),
        }));
    }
    stands
}

/// The answers read of a pair on a day. A whole week stands on its last day that has any.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ReadOn {
    pub(crate) all: i32,
    /// Those of the day itself. A later point keeps only these.
    pub(crate) last: i32,
}

/// Where the days of a pair stand that have answers read, with the number of each: on their own point, and where the pair
/// has no later answer, on the points they are kept for.
pub(crate) fn standing<'a>(
    read: &'a BTreeMap<Date, ReadOn>,
    calendar: &'a [Stands],
) -> impl Iterator<Item = (&'a Stands, i32)> {
    calendar.iter().filter_map(|one| {
        let answers = *read.get(&one.day)?;
        let later = one.until.and_then(|until| {
            let after = one.day.saturating_add(Duration::DAY);
            read.range(after..=until).next()
        });
        let answers = one.until.map_or(answers.all, |_| answers.last);
        later.is_none().then_some((one, answers))
    })
}

/// What the answers of a point say of one company.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct CompanySums {
    /// The share of its answers in which each pair names it, summed over the pairs.
    pub(crate) weight: f64,
    /// The pairs with an answer read for it.
    pub(crate) pairs: i64,
    pub(crate) counts: CompanyPeriod,
}

impl CompanySums {
    /// Adds the sums of other pairs.
    pub(crate) fn add(&mut self, other: &Self) {
        self.weight += other.weight;
        self.pairs += other.pairs;
        self.counts.add(other.counts);
    }

    /// The share of the answers that name it, each pair weighing the same.
    pub(crate) fn visibility(&self) -> Option<f64> {
        (self.pairs > 0).then(|| self.weight / real(self.pairs))
    }
}

/// What a point is made of.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct PointSums {
    /// The answers that were read.
    pub(crate) answers: i64,
    /// The pairs that keep earlier answers.
    pub(crate) kept: i64,
    pub(crate) companies: BTreeMap<Uuid, CompanySums>,
}

impl PointSums {
    /// The share of the answers that name a company, each pair weighing the same.
    pub(crate) fn visibility(&self, company: Uuid) -> Option<f64> {
        self.companies.get(&company)?.visibility()
    }

    /// Its share of the mentions of all companies. The sums have to be of all of them.
    pub(crate) fn share_of_voice(&self, company: Uuid) -> Option<f64> {
        let whole: f64 = self.companies.values().map(|sums| sums.weight).sum();
        let own = self.companies.get(&company).map_or(0.0, |sums| sums.weight);
        (whole > 0.0).then(|| own / whole)
    }

    pub(crate) fn position(&self, company: Uuid) -> Option<f64> {
        let counts = &self.companies.get(&company)?.counts;
        position_of(counts, 1).map(|figure| figure.value)
    }

    pub(crate) fn tone(&self, company: Uuid) -> Option<f64> {
        let counts = &self.companies.get(&company)?.counts;
        tone_of(counts, 1).map(|figure| figure.value)
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    fn days_at(stands: &[Stands], point: Date) -> (Vec<Date>, Vec<Date>) {
        let of = |kept: bool| {
            let these = stands.iter().filter(|one| one.point == point);
            let these = these.filter(|one| one.until.is_some() == kept);
            these.map(|one| one.day).collect()
        };
        (of(false), of(true))
    }

    #[test]
    fn a_pair_keeps_its_last_answers_until_it_has_new_ones_and_four_days_at_most() {
        let (from, to) = (date!(2026 - 06 - 02), date!(2026 - 06 - 12));
        let day = |answers| ReadOn {
            all: answers,
            last: answers,
        };
        let read = BTreeMap::from([
            (date!(2026 - 05 - 31), day(2)),
            (date!(2026 - 06 - 05), day(3)),
        ]);
        let calendar = calendar(from, to, Step::of(from, to));
        let mut found: Vec<(Date, i32, bool)> = standing(&read, &calendar)
            .map(|(one, answers)| (one.point, answers, one.until.is_some()))
            .collect();
        found.sort_unstable();
        let expected = [
            (date!(2026 - 06 - 02), 2, true),
            (date!(2026 - 06 - 03), 2, true),
            (date!(2026 - 06 - 04), 2, true),
            (date!(2026 - 06 - 05), 3, false),
            (date!(2026 - 06 - 06), 3, true),
            (date!(2026 - 06 - 07), 3, true),
            (date!(2026 - 06 - 08), 3, true),
            (date!(2026 - 06 - 09), 3, true),
        ];
        assert_eq!(found, expected);
    }

    #[test]
    fn a_week_stands_on_its_point_with_all_its_answers_and_is_kept_with_those_of_its_last_day() {
        let (from, to) = (date!(2026 - 01 - 01), date!(2026 - 12 - 31));
        let week = ReadOn { all: 9, last: 2 };
        // The last answers of the week of 5 January came on its Friday, of the week of 19 January on its Tuesday.
        let read = BTreeMap::from([(date!(2026 - 01 - 09), week), (date!(2026 - 01 - 20), week)]);
        let calendar = calendar(from, to, Step::Week);
        let mut found: Vec<(Date, i32, bool)> = standing(&read, &calendar)
            .map(|(one, answers)| (one.point, answers, one.until.is_some()))
            .collect();
        found.sort_unstable();
        let expected = [
            (date!(2026 - 01 - 05), 9, false),
            (date!(2026 - 01 - 12), 2, true),
            (date!(2026 - 01 - 19), 9, false),
        ];
        assert_eq!(found, expected);
    }

    #[test]
    fn a_long_period_is_its_whole_weeks_and_the_days_at_its_ends() {
        let part = |step, from, to| Part {
            step,
            days: Days { from, to },
        };
        let parts = |from, to| Days { from, to }.parts();
        let (from, to) = (date!(2026 - 01 - 01), date!(2026 - 03 - 31));
        assert_eq!(parts(from, to), [part(Step::Day, from, to)]);
        let (from, to) = (date!(2026 - 01 - 01), date!(2026 - 12 - 31));
        let expected = [
            part(Step::Week, date!(2026 - 01 - 05), date!(2026 - 12 - 27)),
            part(Step::Day, from, date!(2026 - 01 - 04)),
            part(Step::Day, date!(2026 - 12 - 28), to),
        ];
        assert_eq!(parts(from, to), expected);
        let (monday, sunday) = (date!(2026 - 01 - 05), date!(2026 - 12 - 27));
        assert_eq!(parts(monday, sunday), [part(Step::Week, monday, sunday)]);
    }

    #[test]
    fn a_day_stands_on_its_own_point_and_is_kept_for_four_more() {
        let (from, to) = (date!(2026 - 06 - 02), date!(2026 - 06 - 07));
        let stands = calendar(from, to, Step::of(from, to));
        assert_eq!(points(from, to, Step::Day).len(), 6);
        let (own, kept) = days_at(&stands, from);
        assert_eq!(own, [from]);
        assert_eq!(
            kept,
            [
                date!(2026 - 06 - 01),
                date!(2026 - 05 - 31),
                date!(2026 - 05 - 30),
                date!(2026 - 05 - 29)
            ],
            "kept from before the chart begins"
        );
        let first = stands.iter().filter(|one| one.day == from);
        let first: Vec<(Date, Option<Date>)> = first.map(|one| (one.point, one.until)).collect();
        let later = (1..=4).map(|age| from + Duration::days(age));
        let mut expected = vec![(from, None)];
        expected.extend(later.map(|point| (point, Some(point))));
        assert_eq!(first, expected);
    }

    #[test]
    fn a_year_has_a_point_a_week_and_each_day_stands_on_one() {
        let (from, to) = (date!(2026 - 01 - 01), date!(2026 - 12 - 31));
        let step = Step::of(from, to);
        let points = points(from, to, step);
        assert_eq!(points.len(), 53);
        assert_eq!(points[0], date!(2025 - 12 - 29), "the Monday of its week");
        let stands = calendar(from, to, step);
        assert_eq!(stands.iter().filter(|one| one.until.is_none()).count(), 365);
        let (own, _) = days_at(&stands, points[0]);
        assert_eq!(own.len(), 4, "the chart begins on a Thursday");
        let (own, kept) = days_at(&stands, points[1]);
        assert_eq!(own.len(), 7);
        let last = [4, 3, 2, 1].map(|day| date!(2026 - 01 - 01).replace_day(day).ok());
        assert_eq!(kept.into_iter().map(Some).collect::<Vec<_>>(), last);
    }

    #[test]
    fn a_point_without_a_reader_has_no_visibility_and_without_a_mention_no_voice() {
        let (brand, rival) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let sums = |weight, pairs| CompanySums {
            weight,
            pairs,
            ..CompanySums::default()
        };
        let mut point = PointSums::default();
        assert_eq!(
            (point.visibility(brand), point.share_of_voice(brand)),
            (None, None)
        );
        point.companies = BTreeMap::from([(brand, sums(1.5, 2)), (rival, sums(0.5, 2))]);
        assert_eq!(point.visibility(brand), Some(0.75));
        assert_eq!(point.share_of_voice(brand), Some(0.75));
        assert_eq!((point.position(brand), point.tone(brand)), (None, None));
    }
}
