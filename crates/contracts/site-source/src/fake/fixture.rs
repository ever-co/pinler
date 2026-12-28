// SPDX-License-Identifier: Apache-2.0
//! The file a fake source is made from, and the rows it gives for a day.

use std::collections::BTreeMap;

use crate::{
    Day, Device, Inspection, SearchRow, SearchTotal, SearchType, SourceDescription, SourceProperty,
    VisitRow, description_problems,
};
use serde::Deserialize;

/// Queries the source hides, added to the totals of every country and device.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hidden {
    /// Clicks of hidden queries.
    pub clicks: u64,
    /// Impressions of hidden queries.
    pub impressions: u64,
    /// Their average position.
    pub position: f64,
}

/// A page and what the index knows of it.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Inspected {
    /// The full address.
    pub address: String,
    /// What the source answers for it.
    #[serde(flatten)]
    pub inspection: Inspection,
}

/// What a file of a fake source holds.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fixture {
    /// What the file is for.
    pub about: String,
    /// The day the source counts as today until a test moves it.
    pub today: Day,
    /// What it gives.
    pub description: SourceDescription,
    /// What the account reads.
    pub properties: Vec<SourceProperty>,
    /// Rows per page.
    pub page_size: usize,
    /// The search rows of every day, before the day's factor.
    pub search: Vec<SearchRow>,
    /// The queries it hides.
    pub hidden: Hidden,
    /// The visit rows of every day, before the day's factor.
    pub visits: Vec<VisitRow>,
    /// Pages the index knows.
    pub inspections: Vec<Inspected>,
}

impl Fixture {
    /// The fake a file describes.
    ///
    /// # Errors
    ///
    /// When the file is no description of a fake source, or contradicts itself.
    pub fn from_file(text: &str) -> Result<Self, String> {
        let fixture: Self = serde_json::from_str(text).map_err(|error| error.to_string())?;
        let problems = description_problems(&fixture.description);
        if !problems.is_empty() {
            return Err(problems.join("; "));
        }
        if fixture.page_size == 0 || fixture.properties.is_empty() {
            return Err("a page of no rows, or no property".to_owned());
        }
        Ok(fixture)
    }
}

/// The factor of a day for the row at this place, in tenths: 5 to 15.
fn tenths(day: Day, place: usize) -> u64 {
    let julian = u64::try_from(day.0.to_julian_day()).unwrap_or_default();
    let place = u64::try_from(place).unwrap_or_default();
    5 + (julian * 3 + place * 7) % 11
}

fn scaled(count: u64, day: Day, place: usize) -> u64 {
    count * tenths(day, place) / 10
}

/// The search rows of a day and search type, each with impressions.
#[must_use]
pub(crate) fn search_rows(fixture: &Fixture, day: Day, search_type: SearchType) -> Vec<SearchRow> {
    let images = search_type == SearchType::Image;
    let mut rows = Vec::new();
    for (place, row) in fixture.search.iter().enumerate() {
        let mut impressions = scaled(row.impressions, day, place);
        let mut clicks = scaled(row.clicks, day, place);
        if images {
            impressions /= 5;
            clicks /= 20;
        }
        if impressions == 0 {
            continue;
        }
        rows.push(SearchRow {
            clicks,
            impressions,
            ..row.clone()
        });
    }
    rows
}

type Split = (String, Device);

#[expect(
    clippy::cast_precision_loss,
    reason = "made-up counts stay far below the 52 bits a float holds exactly"
)]
fn float(count: u64) -> f64 {
    count as f64
}

/// The totals of a day: its rows per country and device, with the hidden queries.
#[must_use]
pub(crate) fn search_totals(
    fixture: &Fixture,
    rows: &[SearchRow],
    day: Day,
    settled: bool,
) -> Vec<SearchTotal> {
    let mut sums: BTreeMap<Split, (u64, u64, f64)> = BTreeMap::new();
    for row in rows {
        let sum = sums.entry((row.country.clone(), row.device)).or_default();
        sum.0 += row.clicks;
        sum.1 += row.impressions;
        sum.2 += row.position * float(row.impressions);
    }
    let hidden = &fixture.hidden;
    let place = fixture.search.len();
    let mut totals = Vec::new();
    for ((country, device), (clicks, impressions, position_sum)) in sums {
        let hidden_impressions = scaled(hidden.impressions, day, place);
        let hidden_clicks = scaled(hidden.clicks, day, place).min(hidden_impressions);
        let impressions = impressions + hidden_impressions;
        let hidden_sum = hidden.position * float(hidden_impressions);
        let position = (position_sum + hidden_sum) / float(impressions);
        totals.push(SearchTotal {
            day,
            country,
            device,
            clicks: clicks + hidden_clicks,
            impressions,
            position,
            settled,
        });
    }
    totals
}

/// The visit rows of a day.
#[must_use]
pub(crate) fn visit_rows(fixture: &Fixture, day: Day) -> Vec<VisitRow> {
    let scale = |count: Option<u64>, place| count.map(|count| scaled(count, day, place));
    let rows = fixture.visits.iter().enumerate().map(|(place, row)| {
        let mut revenue = row.revenue.clone();
        if let Some(money) = revenue.as_mut() {
            let factor = i64::try_from(tenths(day, place)).unwrap_or(10);
            money.micros = money.micros * factor / 10;
        }
        VisitRow {
            sessions: scale(row.sessions, place),
            users: scale(row.users, place),
            key_events: scale(row.key_events, place),
            revenue,
            ..row.clone()
        }
    });
    rows.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::SAMPLE;
    use crate::{check_search_row, check_search_total};

    #[test]
    fn every_day_of_the_sample_keeps_the_rules_of_rows() {
        let fixture = Fixture::from_file(SAMPLE).expect("the sample");
        let mut day = fixture.today;
        for _ in 0..40 {
            for search_type in [SearchType::Web, SearchType::Image] {
                let rows = search_rows(&fixture, day, search_type);
                assert_ne!(rows, Vec::new());
                assert!(rows.iter().all(|row| check_search_row(row).is_none()));
                let totals = search_totals(&fixture, &rows, day, true);
                assert!(
                    totals
                        .iter()
                        .all(|total| check_search_total(total).is_none())
                );
            }
            day = day.previous();
        }
    }

    #[test]
    fn the_factor_of_a_day_lies_between_half_and_one_and_a_half() {
        let fixture = Fixture::from_file(SAMPLE).expect("the sample");
        let factors: Vec<u64> = (0..30).map(|place| tenths(fixture.today, place)).collect();
        assert!(factors.iter().all(|factor| (5..=15).contains(factor)));
    }
}
