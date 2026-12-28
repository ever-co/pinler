// SPDX-License-Identifier: Apache-2.0
//! What a person should hear of in the figures of a project: that the brand is named less than before, by more than
//! chance explains, and which prompts began to lead to competitors only.

use std::collections::{BTreeMap, BTreeSet};

use time::Date;
use uuid::Uuid;

use super::days::Pair;
use super::figures::{Figure, Period, change};

/// The days without it after which something told is over.
const OVER_AFTER: i64 = 3;

/// Both periods narrowed to what was asked in each of them: the prompts, each on its engine and in its country, with
/// answers read for the company before and now. A prompt added since, or an engine switched off, moves the figure of
/// the brand too, and nobody named it less for that. The overview shows it as the part `same` of a change.
pub(crate) fn asked_in_both(before: &Period, now: &Period, company: Uuid) -> [Period; 2] {
    let is_read = |period: &Period, pair: &Pair| {
        period
            .get(pair)
            .is_some_and(|counts| counts.read_for(company) > 0)
    };
    [before, now].map(|period| {
        let kept = period
            .iter()
            .filter(|(pair, _)| is_read(before, pair) && is_read(now, pair));
        kept.map(|(pair, counts)| (pair.clone(), counts.clone()))
            .collect()
    })
}

/// Whether the brand is named less than before, by more than chance explains.
pub(crate) fn dropped(before: Option<Figure>, now: Option<Figure>) -> bool {
    match (before, now) {
        (Some(before), Some(now)) => now.value < before.value && change(&before, &now).is_clear,
        _ => false,
    }
}

/// What changed since a person was told last.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct News {
    /// Began since: tell of these.
    pub(crate) began: BTreeSet<Uuid>,
    /// Ended since: forget them, so that they are told again once they begin again.
    pub(crate) ended: BTreeSet<Uuid>,
}

pub(crate) fn news(told: &BTreeSet<Uuid>, now: &BTreeSet<Uuid>) -> News {
    News {
        began: now.difference(told).copied().collect(),
        ended: told.difference(now).copied().collect(),
    }
}

/// What holds today, beside what a person was told and the last day each of that held.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Standing {
    /// Began: tell of these.
    pub(crate) began: BTreeSet<Uuid>,
    /// Was told, and holds today too.
    pub(crate) holds: BTreeSet<Uuid>,
    /// Is over: it was told, and did not hold for some days.
    pub(crate) over: BTreeSet<Uuid>,
}

/// What a person should hear of today. Something told that does not hold today is not over yet: a figure near the line
/// passes it from day to day, and each time would be news again.
pub(crate) fn standing(told: &BTreeMap<Uuid, Date>, now: &BTreeSet<Uuid>, today: Date) -> Standing {
    let mut found = Standing::default();
    for id in now {
        let place = if told.contains_key(id) {
            &mut found.holds
        } else {
            &mut found.began
        };
        place.insert(*id);
    }
    let gone = told
        .iter()
        .filter(|(id, held)| !now.contains(*id) && (today - **held).whole_days() >= OVER_AFTER);
    found.over = gone.map(|(id, _)| *id).collect();
    found
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use time::Duration;

    use super::*;
    use crate::domain::figures::{CompanyPeriod, Narrowed, PairPeriod, Read, visibility};

    const BRAND: Uuid = Uuid::from_u128(1);

    fn period(pairs: &[(u128, i64, i64)]) -> Period {
        let pairs = pairs.iter().map(|(prompt, named, answers)| {
            let pair = Pair {
                prompt: Uuid::from_u128(*prompt),
                engine: Uuid::from_u128(9),
                country: "US".to_owned(),
            };
            let told = CompanyPeriod {
                named: *named,
                ..CompanyPeriod::default()
            };
            let counts = PairPeriod {
                planned: *answers,
                answered: *answers,
                reads: vec![Read {
                    answers: *answers,
                    companies: Arc::from([BRAND]),
                }],
                companies: BTreeMap::from([(BRAND, told)]),
            };
            (pair, counts)
        });
        pairs.collect()
    }

    #[test]
    fn a_fall_is_looked_for_where_both_periods_were_asked() {
        let before = period(&[(1, 8, 10), (2, 6, 10), (3, 10, 10)]);
        let now = period(&[(1, 8, 10), (2, 5, 10), (4, 0, 90)]);
        let [then, since] = asked_in_both(&before, &now, BRAND)
            .map(|week| visibility(&week, BRAND).expect("a figure"));
        assert_eq!((then.pairs, since.pairs), (2, 2));
        assert!((then.value - 0.7).abs() < 1e-9, "{then:?}");
        assert!((since.value - 0.65).abs() < 1e-9, "{since:?}");
        let parts = Narrowed::to(&before, &now, BRAND).parts(|one| visibility(one, BRAND));
        let same = parts.expect("the parts of the change").same;
        assert!(
            (same - (since.value - then.value)).abs() < 1e-9,
            "as the overview splits it: {same}"
        );
    }

    #[test]
    fn something_told_is_over_after_three_days_without_it() {
        let set = |ids: &[u128]| -> BTreeSet<Uuid> {
            ids.iter().map(|id| Uuid::from_u128(*id)).collect()
        };
        let today = Date::from_calendar_date(2026, time::Month::March, 9).expect("a day");
        let held = |id: u128, days: i64| (Uuid::from_u128(id), today - Duration::days(days));
        let told = BTreeMap::from([held(1, 1), held(2, 2), held(3, 3), held(4, 9)]);
        let found = standing(&told, &set(&[1, 5]), today);
        let expected = Standing {
            began: set(&[5]),
            holds: set(&[1]),
            over: set(&[3, 4]),
        };
        assert_eq!(found, expected);
    }

    fn figure(value: f64) -> Figure {
        Figure {
            value,
            low: value - 0.04,
            high: value + 0.04,
            error: 0.02,
            answers: 600,
            pairs: 9,
        }
    }

    #[test]
    fn only_a_clear_fall_is_a_drop() {
        let half = Some(figure(0.5));
        assert!(dropped(half, Some(figure(0.3))));
        assert!(!dropped(half, Some(figure(0.7))), "a rise");
        assert!(!dropped(half, Some(figure(0.48))), "within chance");
        assert!(!dropped(half, None), "nothing was answered");
        assert!(!dropped(None, half));
    }

    #[test]
    fn each_thing_is_news_once_until_it_ended() {
        let set = |ids: &[u128]| -> BTreeSet<Uuid> {
            ids.iter().map(|id| Uuid::from_u128(*id)).collect()
        };
        let found = news(&set(&[1, 2]), &set(&[2, 3]));
        assert_eq!(found.began, set(&[3]));
        assert_eq!(found.ended, set(&[1]));
        assert_eq!(news(&set(&[2]), &set(&[2])), News::default());
    }
}
