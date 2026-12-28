// SPDX-License-Identifier: Apache-2.0
//! The days of Search Console: the rows by query, page, country and device, and the totals of every query.
//!
//! The totals are counted by page as the rows are, because Google counts a site that is shown twice for one search once
//! in its totals by property, and then the rows of a day would add up to more than the day.
//!
//! Google gives no position for Discover and Google News, and a row here needs one, so those two are not read.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_plugin_api::outbound::{HttpRequest, Method};
use ever_pinler_plugin_api::plugin::not_offered;
use ever_pinler_site_source_api::{
    DataKind, Day, Device, PropertyScope, SearchDayAsk, SearchDayPage, SearchRow, SearchTotal,
    SearchTotalsAsk, SearchType, SourceDescription, check_search_row, check_search_total,
    site_not_supported,
};
use ever_pinler_supplier_evidence::TIMEOUT_MS;
use ever_pinler_supplier_evidence::values::{object, rows, text};
use serde_json::{Value, json};

use super::words::About;
use super::{GoogleSource, KEEPS_DAYS, is_over, start_of, token_of};
use crate::performance;
use crate::wire::{Row, at};

/// The rows of one page, the most Google gives.
pub const ROWS_PER_PAGE: u64 = 25_000;
/// The most rows Google gives of one day and search type
/// (`developers.google.com/webmaster-tools/v1/how-tos/all-your-data`, read on 2026-12-24).
const ROWS_PER_DAY: u32 = 50_000;
const CORRECTS_DAYS: u32 = 4;
/// The most pages the totals of a question are read in. A month has 31 days, some 250 countries and three devices, which
/// fits into one.
const MOST_TOTAL_PAGES: usize = 4;
/// Google counts its days in California, so the day before today can still be running there.
const RUNNING_DAYS: u32 = 2;
/// The pages Google inspects of a property in a day and in a minute (`developers.google.com/webmaster-tools/limits`,
/// read on 2026-12-24).
const INSPECTIONS_PER_DAY: u32 = 2_000;
const INSPECTIONS_PER_MINUTE: u32 = 600;

/// What Search Console gives.
pub(super) fn description() -> SourceDescription {
    SourceDescription {
        gives: vec![DataKind::Search, DataKind::Index],
        engine: Some("google".to_owned()),
        search_types: vec![
            SearchType::Web,
            SearchType::Image,
            SearchType::Video,
            SearchType::News,
        ],
        keeps_days: KEEPS_DAYS,
        corrects_days: CORRECTS_DAYS,
        rows_per_day: Some(ROWS_PER_DAY),
        inspections_per_day: Some(INSPECTIONS_PER_DAY),
        inspections_per_minute: Some(INSPECTIONS_PER_MINUTE),
        measures: Vec::new(),
        source_hosts: false,
    }
}

/// What Google calls a search type, when its rows have a position.
fn type_of(search_type: SearchType) -> Answer<&'static str> {
    match search_type {
        SearchType::Web => Ok("web"),
        SearchType::Image => Ok("image"),
        SearchType::Video => Ok("video"),
        SearchType::News => Ok("news"),
        SearchType::Discover | SearchType::GoogleNews => {
            Err(not_offered("search types without a position"))
        }
    }
}

/// The filter for the pages of a site, where the property holds more than this site.
fn part_of(ask: &SearchTotalsAsk) -> Answer<Option<Value>> {
    let Some(site) = ask.site.as_deref() else {
        return Ok(None);
    };
    let scope = PropertyScope::search_console(&ask.property);
    match scope {
        Some(scope) if scope.is_of_site(site) => Ok(None),
        Some(scope) if scope.covers_site(site) => Ok(Some(performance::pages_of(site))),
        _ => Err(site_not_supported(&ask.property, site)),
    }
}

/// The first day Google still collects, when it names one.
fn first_open_day(answer: &Row) -> Option<Day> {
    let metadata = object(answer.get("metadata"));
    // The interface writes its names in one style and this one in the other, so both are read.
    let named = ["first_incomplete_date", "firstIncompleteDate"];
    let mut named = named.into_iter().filter_map(|name| metadata.get(name));
    named.find_map(|day| Day::parse(text(Some(day))))
}

/// How many clicks or impressions. Google writes them as numbers that could have a fraction.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a count of a day is a whole number far below 2^53, and what is no count is left out"
)]
fn count(value: Option<&Value>) -> Option<u64> {
    let count = value.and_then(Value::as_f64)?;
    let is_count = (0.0..9e15).contains(&count);
    is_count.then(|| count.round() as u64)
}

fn position(row: &Row, impressions: u64) -> f64 {
    if impressions == 0 {
        return 0.0;
    }
    row.get("position").and_then(Value::as_f64).unwrap_or(0.0)
}

fn device(written: &str) -> Device {
    match written {
        "DESKTOP" => Device::Desktop,
        "MOBILE" => Device::Mobile,
        "TABLET" => Device::Tablet,
        _ => Device::Unknown,
    }
}

/// A row whose keys are the day, the query, the page, the country and the device.
fn search_row(row: &Row) -> Option<SearchRow> {
    let keys = row.get("keys");
    let impressions = count(row.get("impressions"))?;
    let row = SearchRow {
        query: text(at(keys, 1)).to_owned(),
        page: text(at(keys, 2)).to_owned(),
        country: text(at(keys, 3)).to_uppercase(),
        device: device(text(at(keys, 4))),
        clicks: count(row.get("clicks"))?,
        impressions,
        position: position(row, impressions),
    };
    check_search_row(&row).is_none().then_some(row)
}

/// A row whose keys are the day, the country and the device.
fn search_total(row: &Row, is_settled: &impl Fn(Day) -> bool) -> Option<SearchTotal> {
    let keys = row.get("keys");
    let day = Day::parse(text(at(keys, 0)))?;
    let impressions = count(row.get("impressions"))?;
    let total = SearchTotal {
        day,
        country: text(at(keys, 1)).to_uppercase(),
        device: device(text(at(keys, 2))),
        clicks: count(row.get("clicks"))?,
        impressions,
        position: position(row, impressions),
        settled: is_settled(day),
    };
    check_search_total(&total).is_none().then_some(total)
}

impl GoogleSource {
    /// Whether Google will not change a day again: it is over in California too, and before the first day Google still
    /// collects.
    fn stands(&self, day: Day, first_open: Option<Day>) -> bool {
        let is_collected = first_open.is_none_or(|open| day < open);
        is_collected && is_over(day, self.session.today(), RUNNING_DAYS)
    }

    async fn report(&self, property: &str, body: &Value) -> Answer<Row> {
        let request = HttpRequest::new(Method::Post, performance::address(property)?).json(body);
        let answer = self.session.ask(request, TIMEOUT_MS).await;
        answer.map_err(|no| no.into_call(self.google(), About::Property(property)))
    }

    /// A page of the rows of a day.
    pub(super) async fn search_rows(&self, ask: &SearchDayAsk) -> Answer<SearchDayPage> {
        let search_type = type_of(ask.search_type)?;
        let start = start_of(ask.page_token.as_deref())?;
        let body = json!({
            "startDate": ask.day,
            "endDate": ask.day,
            "type": search_type,
            "dimensions": ["date", "query", "page", "country", "device"],
            "dataState": "all",
            "rowLimit": ROWS_PER_PAGE,
            "startRow": start,
        });
        let answer = self.report(&ask.property, &body).await?;
        let given = rows(answer.get("rows")).count() as u64;
        let end = start + given;
        let cut = end >= u64::from(ROWS_PER_DAY);
        let is_full = given >= ROWS_PER_PAGE;
        // A day without web results may be one Google has not counted yet, so it is asked again while days are corrected.
        // Most sites have no result among the images, the videos or the news on most days: none there is an answer.
        let is_silent = end == 0 && ask.search_type == SearchType::Web;
        let is_settled = if is_silent {
            is_over(ask.day, self.session.today(), CORRECTS_DAYS)
        } else {
            self.stands(ask.day, first_open_day(&answer))
        };
        Ok(SearchDayPage {
            rows: rows(answer.get("rows")).filter_map(search_row).collect(),
            next: (is_full && !cut).then(|| token_of(end)),
            cut,
            settled: is_settled,
        })
    }

    /// The totals of the days of a question, the queries Google hides among them.
    pub(super) async fn totals(&self, ask: &SearchTotalsAsk) -> Answer<Vec<SearchTotal>> {
        let search_type = type_of(ask.search_type)?;
        let part = part_of(ask)?;
        let mut totals = Vec::new();
        let mut start = 0;
        for _ in 0..MOST_TOTAL_PAGES {
            let mut body = json!({
                "startDate": ask.first,
                "endDate": ask.last,
                "type": search_type,
                "dimensions": ["date", "country", "device"],
                "aggregationType": "byPage",
                "dataState": "all",
                "rowLimit": ROWS_PER_PAGE,
                "startRow": start,
            });
            if let Some(pages) = &part {
                body["dimensionFilterGroups"] = pages.clone();
            }
            let answer = self.report(&ask.property, &body).await?;
            let open = first_open_day(&answer);
            let is_settled = |day| self.stands(day, open);
            let given = rows(answer.get("rows")).count() as u64;
            totals
                .extend(rows(answer.get("rows")).filter_map(|row| search_total(row, &is_settled)));
            if given < ROWS_PER_PAGE {
                return Ok(totals);
            }
            start += given;
        }
        let log = format!("the totals of {} have no end", ask.property);
        Err(CallError::permanent("endless_answer", log))
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    fn row(value: &Value) -> Row {
        value.as_object().expect("an object").clone()
    }

    #[test]
    fn a_row_that_breaks_the_rules_of_a_row_is_left_out() {
        let keys = json!([
            "2026-03-01",
            "blue shoes",
            "https://example.com/a",
            "gbr",
            "MOBILE"
        ]);
        let good = json!({ "keys": keys, "clicks": 2.0, "impressions": 9.0, "position": 3.5 });
        let read = search_row(&row(&good)).expect("a row");
        assert_eq!(
            (read.country.as_str(), read.device),
            ("GBR", Device::Mobile)
        );
        assert_eq!((read.clicks, read.impressions), (2, 9));
        for (member, wrong) in [
            ("position", Value::Null),
            ("clicks", json!(10)),
            ("clicks", json!(-1)),
            ("impressions", json!("9")),
            (
                "keys",
                json!(["2026-03-01", "blue shoes", "/a", "gbr", "MOBILE"]),
            ),
            ("keys", Value::Null),
        ] {
            let mut bad = row(&good);
            bad.insert(member.to_owned(), wrong);
            assert_eq!(search_row(&bad), None, "{member}");
        }
    }

    #[test]
    fn the_first_open_day_is_read_in_both_styles() {
        let day = Some(Day(date!(2026 - 03 - 08)));
        for name in ["first_incomplete_date", "firstIncompleteDate"] {
            let answer = json!({ "metadata": { name: "2026-03-08" } });
            assert_eq!(first_open_day(&row(&answer)), day, "{name}");
        }
        assert_eq!(first_open_day(&row(&json!({}))), None);
    }
}
