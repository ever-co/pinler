// SPDX-License-Identifier: Apache-2.0
//! What to do next with the search rows of the last 28 settled days: six kinds of rows, each with its rule, the clicks
//! it could gain where they can be worked out, and the advice.

use std::collections::BTreeMap;

use ever_pinler_site_source_api::Day;

use crate::domain::figures::{Sums, whole};

/// The fewest impressions of a query almost on the first page.
const ALMOST_IMPRESSIONS: i64 = 50;
/// The positions of a query almost on the first page.
const ALMOST_POSITIONS: (f64, f64) = (4.0, 20.0);
/// The fewest impressions of a row with a low click rate.
const LOW_RATE_IMPRESSIONS: i64 = 200;
/// The share of the expected click rate under which a rate is low.
const LOW_RATE_SHARE: f64 = 0.5;
/// The share of the impressions of a query, and the fewest impressions, each of two pages gets.
const TWO_PAGES_SHARE: f64 = 0.1;
const TWO_PAGES_IMPRESSIONS: i64 = 20;
/// The fewest clicks of a page in the 28 days before, and the share it keeps at most, to be losing clicks.
pub(crate) const LOSING_CLICKS: i64 = 20;
pub(crate) const LOSING_KEPT: f64 = 0.7;
/// The fewest impressions of a new query.
const NEW_IMPRESSIONS: i64 = 20;
/// The position the gain of a query is worked out for.
const GAIN_POSITION: u32 = 3;
/// The expected click rate of the first ten whole positions in the starting table: round values read from published
/// studies of Search Console data for queries without a brand, at or a little under their means.
const STARTING_RATES: [f64; 10] = [
    0.18, 0.09, 0.06, 0.04, 0.03, 0.02, 0.015, 0.012, 0.01, 0.008,
];
/// The expected click rate of the positions 11 to 20 in every curve, kept under the tenth; beyond them none is
/// expected.
const LOWER_RATE: f64 = 0.005;
const LAST_EXPECTED: f64 = 20.0;
/// The settled days a project's own curve is read from.
pub(crate) const OWN_CURVE_DAYS: u32 = 90;
/// The fewest impressions each of the first ten positions needs before a project has its own curve.
const OWN_CURVE_IMPRESSIONS: i64 = 1_000;

/// The six kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Kind {
    AlmostThere,
    LowClickRate,
    TwoPages,
    LosingClicks,
    NewQuery,
    Decaying,
}

impl Kind {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::AlmostThere => "almost_there",
            Self::LowClickRate => "low_click_rate",
            Self::TwoPages => "two_pages",
            Self::LosingClicks => "losing_clicks",
            Self::NewQuery => "new_query",
            Self::Decaying => "decaying",
        }
    }

    /// What to do, as a person reads it.
    pub(crate) const fn advice(self) -> &'static str {
        match self {
            Self::AlmostThere => "Improve the page that ranks for this query.",
            Self::LowClickRate => "Rewrite the title and the description.",
            Self::TwoPages => "Keep the stronger page; merge or redirect the other.",
            Self::LosingClicks => "Refresh the page.",
            Self::NewQuery => "Add the query to a keyword list.",
            Self::Decaying => "Refresh the page, or merge it into a stronger one.",
        }
    }
}

/// The expected click rate by whole position: the public starting table, or a project's own rates of its first ten
/// positions once each had enough impressions.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Curve {
    first_ten: [f64; 10],
    own: bool,
}

impl Curve {
    pub(crate) const STARTING: Self = Self {
        first_ten: STARTING_RATES,
        own: false,
    };

    /// The project's own curve from the clicks and impressions of its rows at each whole position, when each of the
    /// first ten positions had at least 1,000 impressions; the starting table otherwise.
    #[must_use]
    pub(crate) fn of(positions: &[(i32, Sums)]) -> Self {
        let mut first_ten = [0.0; 10];
        for (place, rate) in (1_i32..).zip(first_ten.iter_mut()) {
            let found = positions.iter().find(|(position, _)| *position == place);
            let seen = found.filter(|(_, sums)| sums.impressions >= OWN_CURVE_IMPRESSIONS);
            let Some(own_rate) = seen.and_then(|(_, sums)| sums.click_rate()) else {
                return Self::STARTING;
            };
            *rate = own_rate;
        }
        Self {
            first_ten,
            own: true,
        }
    }

    /// `own` or `starting`, as the screen names it.
    #[must_use]
    pub(crate) const fn name(&self) -> &'static str {
        if self.own { "own" } else { "starting" }
    }

    /// The expected click rate of a position, rounded to the nearest whole one.
    #[must_use]
    pub(crate) fn rate(&self, position: f64) -> f64 {
        let whole_position = position.round();
        if whole_position > LAST_EXPECTED {
            return 0.0;
        }
        let place = (1_u8..)
            .zip(self.first_ten)
            .find(|(at, _)| f64::from(*at) >= whole_position);
        place.map_or(LOWER_RATE, |(_, rate)| rate)
    }
}

/// A whole number rounded from a float, the nearest one, never below zero.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "used for counts of clicks, far below the range of a whole number"
)]
fn rounded(value: f64) -> i64 {
    i64::from(value.max(0.0).round() as u32)
}

/// The clicks a row could gain at a click rate, never below zero, to a whole click.
#[must_use]
pub(crate) fn gain_at(sums: Sums, rate: f64) -> i64 {
    let mine = sums.click_rate().unwrap_or_default();
    rounded(whole(sums.impressions) * (rate - mine))
}

/// A query almost on the first page, with the clicks it could gain at position 3.
#[must_use]
pub(crate) fn almost_there(sums: Sums, curve: &Curve) -> Option<i64> {
    let position = sums.position()?;
    let (top, bottom) = ALMOST_POSITIONS;
    let near = (top..=bottom).contains(&position);
    let seen = sums.impressions >= ALMOST_IMPRESSIONS;
    let rate = curve.rate(f64::from(GAIN_POSITION));
    (near && seen).then(|| gain_at(sums, rate))
}

/// A query or page whose click rate is under half the rate expected at its position, with the clicks it could gain
/// at that rate.
#[must_use]
pub(crate) fn low_click_rate(sums: Sums, curve: &Curve) -> Option<i64> {
    let (rate, position) = sums.click_rate().zip(sums.position())?;
    let expected = curve.rate(position);
    let low = rate < expected * LOW_RATE_SHARE;
    let seen = sums.impressions >= LOW_RATE_IMPRESSIONS;
    (low && seen && expected > 0.0).then(|| gain_at(sums, expected))
}

/// The pages of a query that each get a tenth of its impressions and at least 20; two or more make the kind.
#[must_use]
pub(crate) fn sharing_pages(query: Sums, pages: &[(String, Sums)]) -> Vec<&str> {
    let least = whole(query.impressions) * TWO_PAGES_SHARE;
    let strong = |(_, sums): &&(String, Sums)| {
        sums.impressions >= TWO_PAGES_IMPRESSIONS && whole(sums.impressions) >= least
    };
    let sharing: Vec<&str> = pages
        .iter()
        .filter(strong)
        .map(|(page, _)| page.as_str())
        .collect();
    if sharing.len() >= 2 {
        sharing
    } else {
        Vec::new()
    }
}

/// The days on which the page with the most impressions of a query changed, from the impressions of its pages day by
/// day. On a tie the first page by address leads.
#[must_use]
pub(crate) fn switches(pages: &[(Day, &str, i64)]) -> u32 {
    let mut leaders: BTreeMap<Day, (i64, &str)> = BTreeMap::new();
    for &(day, page, impressions) in pages {
        let leader = leaders.entry(day).or_insert((impressions, page));
        let ahead = impressions > leader.0 || (impressions == leader.0 && page < leader.1);
        if ahead {
            *leader = (impressions, page);
        }
    }
    let order: Vec<&str> = leaders.into_values().map(|(_, page)| page).collect();
    let changed = order.windows(2).filter(|pair| pair[0] != pair[1]).count();
    u32::try_from(changed).unwrap_or(u32::MAX)
}

/// A page that had at least 20 clicks in the 28 days before and kept at most 70 percent of them, with the clicks it
/// lost.
#[must_use]
pub(crate) fn losing_clicks(before: i64, after: i64) -> Option<i64> {
    let kept_little = whole(after) <= whole(before) * LOSING_KEPT;
    (before >= LOSING_CLICKS && kept_little).then_some(before - after)
}

/// A query first seen in the last 28 days.
#[must_use]
pub(crate) fn new_query(sums: Sums, seen_before: bool) -> bool {
    !seen_before && sums.impressions >= NEW_IMPRESSIONS
}

/// A page whose clicks fell in each of the last three 28-day periods: four periods, the oldest first.
#[must_use]
pub(crate) fn decaying(clicks: [i64; 4]) -> bool {
    clicks.windows(2).all(|pair| pair[1] < pair[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sums(clicks: i64, impressions: i32, position: f64) -> Sums {
        Sums {
            clicks,
            impressions: i64::from(impressions),
            position_sum: position * f64::from(impressions),
        }
    }

    #[test]
    fn the_expected_rate_follows_the_table_by_whole_position() {
        let rate = |position| Curve::STARTING.rate(position);
        assert_eq!(rate(1.2), 0.18);
        assert_eq!(rate(2.5), 0.06, "rounded to 3");
        assert_eq!(rate(10.0), 0.008);
        assert_eq!(rate(14.6), 0.005);
        assert_eq!(rate(21.0), 0.0);
        assert_eq!(Curve::STARTING.name(), "starting");
    }

    /// The rows of the first ten positions, each with these impressions and a click rate of a hundredth of its own
    /// impressions per position: 1,000 impressions at position 2 and 20 clicks give 2 percent.
    fn positions(impressions: i32) -> Vec<(i32, Sums)> {
        (1..=10)
            .map(|position| {
                let clicks = i64::from(impressions) * i64::from(11 - position) / 100;
                let at = f64::from(position);
                (position, sums(clicks, impressions, at))
            })
            .collect()
    }

    #[test]
    fn a_project_gets_its_own_curve_once_each_of_ten_positions_had_1000_impressions() {
        let own = Curve::of(&positions(1_000));
        assert_eq!(own.name(), "own");
        assert_eq!(own.rate(1.0), 0.10, "100 clicks of 1,000 at the first");
        assert_eq!(own.rate(3.4), 0.08);
        assert_eq!(own.rate(10.0), 0.01);
        assert_eq!(
            own.rate(14.0),
            0.005,
            "after the tenth, the lower rate of the table"
        );
        assert_eq!(own.rate(21.0), 0.0);

        assert_eq!(
            Curve::of(&positions(999)),
            Curve::STARTING,
            "too few impressions"
        );
        let mut nine = positions(5_000);
        nine.retain(|(position, _)| *position != 7);
        assert_eq!(Curve::of(&nine), Curve::STARTING, "a position without rows");
        assert_eq!(Curve::of(&[]), Curve::STARTING);

        let near = sums(1, 400, 8.0);
        assert_eq!(almost_there(near, &own), Some(31), "400 * (8% - 0.25%)");
        let shown_badly = sums(10, 1_000, 2.0);
        assert_eq!(
            low_click_rate(shown_badly, &own),
            Some(80),
            "1,000 * (9% - 1%)"
        );
    }

    #[test]
    fn one_case_for_each_kind() {
        let curve = Curve::STARTING;
        let near = sums(1, 400, 8.0);
        assert_eq!(almost_there(near, &curve), Some(23), "400 * (6% - 0.25%)");
        assert_eq!(
            almost_there(sums(1, 49, 8.0), &curve),
            None,
            "too few impressions"
        );
        assert_eq!(
            almost_there(sums(9, 400, 3.0), &curve),
            None,
            "already there"
        );

        let shown_badly = sums(10, 1_000, 2.0);
        assert_eq!(
            low_click_rate(shown_badly, &curve),
            Some(80),
            "1,000 * (9% - 1%)"
        );
        assert_eq!(
            low_click_rate(sums(50, 1_000, 2.0), &curve),
            None,
            "5% is above half of 9%"
        );

        let pages = [
            ("https://example.com/a".to_owned(), sums(5, 300, 4.0)),
            ("https://example.com/b".to_owned(), sums(2, 60, 7.0)),
            ("https://example.com/c".to_owned(), sums(0, 19, 9.0)),
        ];
        let query = sums(7, 400, 4.6);
        let sharing = sharing_pages(query, &pages);
        assert_eq!(sharing, ["https://example.com/a", "https://example.com/b"]);
        assert_eq!(sharing_pages(query, &pages[..1]), Vec::<&str>::new());

        assert_eq!(
            losing_clicks(20, 14),
            Some(6),
            "the old bounds: 20 before, 70 percent kept"
        );
        assert_eq!(losing_clicks(20, 15), None);
        assert_eq!(losing_clicks(19, 0), None);

        assert!(new_query(sums(0, 20, 30.0), false));
        assert!(!new_query(sums(0, 20, 30.0), true));
        assert!(!new_query(sums(0, 19, 30.0), false));

        assert!(decaying([90, 70, 50, 40]));
        assert!(!decaying([90, 70, 70, 40]));
    }

    #[test]
    fn two_pages_count_the_days_their_leader_changed() {
        let day = |text: &str| Day::parse(text).expect("a day");
        let (a, b) = ("https://example.com/a", "https://example.com/b");
        let pages = [
            (day("2026-02-01"), a, 30),
            (day("2026-02-01"), b, 20),
            (day("2026-02-02"), b, 40),
            (day("2026-02-02"), a, 10),
            (day("2026-02-03"), a, 25),
            (day("2026-02-03"), b, 25),
            (day("2026-02-04"), a, 50),
        ];
        assert_eq!(switches(&pages), 2, "a, b, a on a tie, a");
    }
}
