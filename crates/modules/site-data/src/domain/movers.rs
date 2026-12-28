// SPDX-License-Identifier: Apache-2.0
//! Which queries or pages won or lost clicks between two periods of the same length, and the likely reason.
//!
//! The reason is a guess, tried in a fixed order: new, lost, another page took the query, the position changed by one
//! or more, the impressions changed by 30 percent or more (demand), the click rate changed by 30 percent or more (how
//! the result is shown).

use crate::domain::figures::{Sums, whole};

/// The fewest clicks a row has in one of the two periods to count as a mover.
pub(crate) const FEWEST_CLICKS: i64 = 5;
/// The change of position that counts.
const POSITION_STEP: f64 = 1.0;
/// The share of change of impressions or click rate that counts.
const SHARE_STEP: f64 = 0.3;

/// A query or a page in both periods.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Compared {
    pub(crate) key: String,
    pub(crate) before: Sums,
    pub(crate) after: Sums,
    /// For a query: the page with the most impressions in each period.
    pub(crate) top_page_before: Option<String>,
    pub(crate) top_page_after: Option<String>,
}

/// Where a mover stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Side {
    Winner,
    Loser,
    New,
    Lost,
}

/// The likely reason of a move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reason {
    New,
    Lost,
    /// Another page of the site now ranks for the query.
    OtherPage,
    Position,
    /// More or fewer people searched.
    Demand,
    /// The result is shown or read differently.
    ClickRate,
    /// None of the above.
    Unclear,
}

impl Reason {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::New => "new",
            Self::Lost => "lost",
            Self::OtherPage => "other_page",
            Self::Position => "position",
            Self::Demand => "demand",
            Self::ClickRate => "click_rate",
            Self::Unclear => "unclear",
        }
    }
}

/// Whether a row has enough clicks in one of the periods.
#[must_use]
pub(crate) fn counts(row: &Compared) -> bool {
    row.before.clicks >= FEWEST_CLICKS || row.after.clicks >= FEWEST_CLICKS
}

/// Where a row stands; nothing when its clicks did not change.
#[must_use]
pub(crate) fn side_of(row: &Compared) -> Option<Side> {
    if row.before.impressions == 0 {
        return Some(Side::New);
    }
    if row.after.impressions == 0 {
        return Some(Side::Lost);
    }
    match row.after.clicks.cmp(&row.before.clicks) {
        std::cmp::Ordering::Greater => Some(Side::Winner),
        std::cmp::Ordering::Less => Some(Side::Loser),
        std::cmp::Ordering::Equal => None,
    }
}

fn changed_by_share(before: Option<f64>, after: Option<f64>) -> bool {
    let Some((before, after)) = before.zip(after) else {
        return false;
    };
    before > 0.0 && (after / before - 1.0).abs() >= SHARE_STEP
}

/// The likely reason of a move.
#[must_use]
pub(crate) fn reason_of(row: &Compared) -> Reason {
    if row.before.impressions == 0 {
        return Reason::New;
    }
    if row.after.impressions == 0 {
        return Reason::Lost;
    }
    let pages = (&row.top_page_before, &row.top_page_after);
    if let (Some(before), Some(after)) = pages
        && before != after
    {
        return Reason::OtherPage;
    }
    let position = row.before.position().zip(row.after.position());
    if position.is_some_and(|(before, after)| (after - before).abs() >= POSITION_STEP) {
        return Reason::Position;
    }
    let impressions = (whole(row.before.impressions), whole(row.after.impressions));
    let demand = changed_by_share(Some(impressions.0), Some(impressions.1));
    if demand {
        return Reason::Demand;
    }
    if changed_by_share(row.before.click_rate(), row.after.click_rate()) {
        return Reason::ClickRate;
    }
    Reason::Unclear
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

    fn row(before: Sums, after: Sums) -> Compared {
        Compared {
            key: "example shoes".to_owned(),
            before,
            after,
            top_page_before: Some("https://example.com/shoes".to_owned()),
            top_page_after: Some("https://example.com/shoes".to_owned()),
        }
    }

    #[test]
    fn one_case_for_each_reason_in_its_order() {
        let steady = sums(50, 1_000, 3.0);
        let new = row(Sums::default(), steady);
        assert_eq!(
            (reason_of(&new), side_of(&new)),
            (Reason::New, Some(Side::New))
        );
        let lost = row(steady, Sums::default());
        assert_eq!(
            (reason_of(&lost), side_of(&lost)),
            (Reason::Lost, Some(Side::Lost))
        );
        let mut other_page = row(steady, sums(20, 1_000, 6.0));
        other_page.top_page_after = Some("https://example.com/boots".to_owned());
        assert_eq!(
            reason_of(&other_page),
            Reason::OtherPage,
            "before the position"
        );
        let position = row(steady, sums(20, 1_000, 4.0));
        assert_eq!(reason_of(&position), Reason::Position);
        assert_eq!(side_of(&position), Some(Side::Loser));
        let demand = row(steady, sums(70, 1_400, 3.4));
        assert_eq!(reason_of(&demand), Reason::Demand);
        let shown = row(steady, sums(75, 1_100, 3.0));
        assert_eq!(reason_of(&shown), Reason::ClickRate);
        let unclear = row(steady, sums(55, 1_050, 3.2));
        assert_eq!(reason_of(&unclear), Reason::Unclear);
    }

    #[test]
    fn a_mover_has_five_clicks_in_one_of_the_periods() {
        assert!(counts(&row(sums(5, 100, 4.0), sums(0, 90, 6.0))));
        assert!(counts(&row(sums(0, 0, 0.0), sums(5, 90, 6.0))));
        assert!(!counts(&row(sums(4, 100, 4.0), sums(4, 90, 6.0))));
        let even = row(sums(10, 100, 4.0), sums(10, 120, 4.0));
        assert_eq!(side_of(&even), None);
    }
}
