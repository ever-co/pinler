// SPDX-License-Identifier: Apache-2.0
//! How settled the sources of a prompt are: how much of what its answers cite on one day they cite on the next day they
//! are asked. The bounds of the labels are our own choice.

use std::collections::{BTreeMap, BTreeSet};

use time::Date;

/// The comparisons a figure takes at most, the latest ones.
const MOST: usize = 14;
/// From here on a figure rests on enough comparisons.
const FEW: usize = 3;
const CONTESTED: f64 = 40.0;
const SETTLED: f64 = 70.0;

/// What a figure means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Label {
    /// The sources change from day to day.
    Open,
    /// About half of them stay.
    Contested,
    /// Most of them stay.
    Settled,
}

/// How settled the sources of a prompt are.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Stability {
    /// From 0, nothing stays, to 100, all of it does.
    pub(crate) value: f64,
    /// The pairs of days it is made of.
    pub(crate) compared: usize,
}

impl Stability {
    pub(crate) const fn is_few(&self) -> bool {
        self.compared < FEW
    }

    pub(crate) const fn label(&self) -> Label {
        if self.value < CONTESTED {
            Label::Open
        } else if self.value < SETTLED {
            Label::Contested
        } else {
            Label::Settled
        }
    }
}

#[expect(clippy::cast_precision_loss, reason = "the domains of a day are few")]
fn alike(one: &BTreeSet<String>, next: &BTreeSet<String>) -> Option<f64> {
    let all = one.union(next).count();
    (all > 0).then(|| one.intersection(next).count() as f64 / all as f64)
}

/// The mean over the last pairs of days that follow each other among the days with answers. A day whose answers cite
/// nothing is a day with no domain; two such days in a row say nothing.
pub(crate) fn stability(days: &BTreeMap<Date, BTreeSet<String>>) -> Option<Stability> {
    let days: Vec<&BTreeSet<String>> = days.values().collect();
    let pairs = days.windows(2).filter_map(|pair| alike(pair[0], pair[1]));
    let mut pairs: Vec<f64> = pairs.collect();
    let last = pairs.split_off(pairs.len().saturating_sub(MOST));
    let compared = last.len();
    #[expect(clippy::cast_precision_loss, reason = "at most fourteen")]
    let value = (compared > 0).then(|| last.iter().sum::<f64>() / compared as f64 * 100.0)?;
    Some(Stability { value, compared })
}

#[cfg(test)]
mod tests {
    use time::Duration;

    use super::*;

    fn asked(days: &[&[&str]]) -> BTreeMap<Date, BTreeSet<String>> {
        let first = Date::from_calendar_date(2026, time::Month::March, 1).expect("a day");
        let day = |back: usize| first + Duration::days(i64::try_from(back).unwrap_or_default() * 2);
        let domains = |cited: &[&str]| cited.iter().map(|one| (*one).to_owned()).collect();
        days.iter()
            .enumerate()
            .map(|(at, cited)| (day(at), domains(cited)))
            .collect()
    }

    fn value(days: &[&[&str]]) -> Option<(f64, usize)> {
        stability(&asked(days)).map(|found| (found.value, found.compared))
    }

    #[test]
    fn it_is_the_mean_share_of_domains_that_stay_from_one_asked_day_to_the_next() {
        assert_eq!(value(&[&["a", "b"], &["a", "b"]]), Some((100.0, 1)));
        assert_eq!(value(&[&["a", "b"], &["b", "c", "d"]]), Some((25.0, 1)));
        assert_eq!(value(&[&["a"], &["a"], &["b"]]), Some((50.0, 2)));
        assert_eq!(
            value(&[&["a"], &[]]),
            Some((0.0, 1)),
            "a day that cites nothing"
        );
        assert_eq!(value(&[&[], &[]]), None, "nothing to compare");
        assert_eq!(value(&[&["a"]]), None, "one day");
        assert_eq!(value(&[]), None);
    }

    #[test]
    fn only_the_last_fourteen_comparisons_count_and_three_are_enough() {
        let mut days: Vec<&[&str]> = vec![&["a"], &["b"], &["c"]];
        days.extend(std::iter::repeat_n::<&[&str]>(&["c"], 14));
        assert_eq!(value(&days), Some((100.0, 14)));
        let label = |value, compared| Stability { value, compared };
        assert!(label(80.0, 2).is_few() && !label(80.0, 3).is_few());
        let labels = [0.0, 39.9, 40.0, 69.9, 70.0, 100.0].map(|value| label(value, 9).label());
        let expected = [
            Label::Open,
            Label::Open,
            Label::Contested,
            Label::Contested,
            Label::Settled,
            Label::Settled,
        ];
        assert_eq!(labels, expected);
    }
}
