// SPDX-License-Identifier: Apache-2.0
//! Where a project stands among the results of a search.

use std::ops::RangeInclusive;

use ever_pinler_core::contract::Answer;
use ever_pinler_host_rules::belongs_to_site;
use ever_pinler_research_provider_api::{Observation, Observed, Recommendation, RunResult};
use url::Url;

use crate::details::{Details, observation};
use crate::links::{host_of, is_search_redirect};
use crate::project::project_site;

/// What counts as a position.
const POSITIONS: RangeInclusive<u64> = 1..=2_147_483_647;

/// The results of one search, before anybody looks for the project among them.
#[derive(Debug, Clone, Default)]
pub struct RankPage {
    /// What was searched for.
    pub keyword: String,
    /// The results with their position as the value, in the order of the page. One without a usable link stays among
    /// them and names no site.
    pub organic: Vec<Observation>,
    /// How many rows the supplier sent, or nothing when it sent no list.
    pub supplied: Option<u64>,
    /// How the search was made.
    pub details: Details,
}

/// Finds the project among the results: an observation `rank` with its best position, then the results themselves.
///
/// Five things can be said, as the member `state` of its details, and they are kept apart because "not found" is only
/// true when the whole page could be read: `found`, `not in returned results`, `empty result list`, `partial result
/// list` and `result coverage unavailable`.
///
/// # Errors
///
/// When the domain of the project names no host. The search is paid for by then, so a plugin asks [`project_site`] before
/// it sends one.
pub fn rank_result(domain: &str, page: RankPage) -> Answer<RunResult> {
    let host = project_site(domain)?;
    let host = host.strip_suffix('.').unwrap_or(&host);
    let sites = page
        .organic
        .iter()
        .filter_map(|row| site(row).map(|site| (row, site)));
    let sites: Vec<(&Observation, String)> = sites.collect();
    let returned = sites.len() as u64;
    let owned = sites.iter().filter(|(_, site)| belongs_to_site(site, host));
    let owned: Vec<&Observation> = owned.map(|(row, _)| *row).collect();
    let ranked = owned
        .iter()
        .filter_map(|row| position(row).map(|place| (place, *row)));
    let best = ranked.min_by_key(|(place, _)| *place).map(|(_, row)| row);
    let shown = best.or_else(|| owned.first().copied());
    let state = state(shown.is_some(), returned, page.supplied);
    let details = page
        .details
        .with("returned", returned)
        .with("suppliedRows", page.supplied)
        .with("state", state);
    let rank = Observation {
        value: best.and_then(|row| row.value.clone()),
        url: shown.and_then(|row| row.url.clone()),
        ..observation("rank", page.keyword, details)
    };
    Ok(RunResult {
        recommendations: advice(state),
        observations: std::iter::once(rank).chain(page.organic).collect(),
        cost: None,
    })
}

const FOUND: &str = "found";
const ABSENT: &str = "not in returned results";
const EMPTY: &str = "empty result list";
const PARTIAL: &str = "partial result list";
const UNKNOWN: &str = "result coverage unavailable";

fn state(found: bool, returned: u64, supplied: Option<u64>) -> &'static str {
    let is_whole = supplied == Some(returned);
    match (found, is_whole, returned) {
        (true, _, _) => FOUND,
        (_, true, 0) => EMPTY,
        (_, true, _) => ABSENT,
        (_, false, 0) => UNKNOWN,
        (_, false, _) => PARTIAL,
    }
}

fn advice(state: &str) -> Vec<Recommendation> {
    if state != ABSENT {
        return Vec::new();
    }
    let compare = "The project domain did not appear among the returned organic results. Compare the leading pages and search intent.";
    vec![Recommendation {
        priority: None,
        title: "Review the pages ranking for this query".to_owned(),
        reason: compare.to_owned(),
        evidence: vec![0, 1],
    }]
}

/// The host of the page a result leads to. A redirect of the search engine names no publisher.
fn site(row: &Observation) -> Option<String> {
    let url = Url::parse(row.url.as_deref()?).ok()?;
    (!is_search_redirect(&url)).then(|| host_of(&url).to_owned())
}

fn position(row: &Observation) -> Option<u64> {
    let Some(Observed::Number(number)) = &row.value else {
        return None;
    };
    number.as_u64().filter(|place| POSITIONS.contains(place))
}

#[cfg(test)]
mod tests {
    use serde_json::{Map, Value, json};

    use super::*;
    use crate::values::{list, number, object, rows};

    fn page(answer: &Value) -> RankPage {
        let results = answer.get("organic_results");
        let organic = rows(results).map(|row| Observation {
            value: number(row.get("position")).map(Observed::Number),
            url: crate::safe_link(row.get("link")).map(String::from),
            ..observation("search-result", "a page", Details::new())
        });
        RankPage {
            keyword: "field guide".to_owned(),
            organic: organic.collect(),
            supplied: list(results).map(|rows| rows.len() as u64),
            details: Details::new().with("device", "desktop"),
        }
    }

    fn rank(domain: &str, results: &Value) -> RunResult {
        let answer = json!({ "organic_results": results });
        rank_result(domain, page(&answer)).expect("a result")
    }

    fn details(result: &RunResult) -> &Map<String, Value> {
        let first = result.observations.first().expect("the rank");
        first.details.as_ref().expect("details")
    }

    /// The cases of the old test `rank-coverage`, the first of its three suppliers for all of them.
    #[test]
    fn the_outcomes_of_a_search_are_told_apart() {
        let elsewhere = "https://outside.example/";
        let cases = [
            (json!(null), UNKNOWN, None, 0),
            (json!([]), EMPTY, None, 0),
            (json!([{ "link": "not a URL" }]), UNKNOWN, None, 0),
            (
                json!([{ "link": "https://www.google.com/goto?id=1" }]),
                UNKNOWN,
                None,
                0,
            ),
            (
                json!([{ "link": elsewhere }, { "link": "https://www.google.com/url?q=1" }]),
                PARTIAL,
                None,
                1,
            ),
            (
                json!([{ "link": elsewhere }, { "link": "bad" }]),
                PARTIAL,
                None,
                1,
            ),
            (
                json!([{ "link": elsewhere, "position": 1 }]),
                ABSENT,
                None,
                1,
            ),
            (
                json!([{ "link": "https://example.org/", "position": -1 }]),
                FOUND,
                None,
                1,
            ),
            (
                json!([{ "link": "https://example.org/", "position": 1.5 }]),
                FOUND,
                None,
                1,
            ),
            (
                json!([{ "link": "https://example.org/", "position": 2_147_483_648_u64 }]),
                FOUND,
                None,
                1,
            ),
            (
                json!([
                    { "link": "https://example.org/missing" },
                    { "link": "https://example.org/second", "position": 8 },
                    { "link": "https://example.org/third", "position": 3.0 }
                ]),
                FOUND,
                Some(3),
                3,
            ),
        ];
        for (results, state, place, returned) in cases {
            let result = rank("example.org", &results);
            let first = result.observations.first().expect("the rank");
            assert_eq!(first.kind, "rank");
            assert_eq!(
                first.value,
                place.map(|place: u64| Observed::Number(place.into())),
                "{results}"
            );
            let details = details(&result);
            assert_eq!(details.get("state"), Some(&json!(state)), "{results}");
            assert_eq!(details.get("returned"), Some(&json!(returned)), "{results}");
            assert_eq!(details.get("device"), Some(&json!("desktop")));
            let advised = result
                .recommendations
                .iter()
                .any(|one| one.title == "Review the pages ranking for this query");
            assert_eq!(advised, state == ABSENT, "{results}");
            assert!(result.evidence_holds());
        }
    }

    #[test]
    fn the_best_place_names_the_page_and_else_the_first_one() {
        let ranked = rank(
            "example.org",
            &json!([
                { "link": "https://example.org/second", "position": 8 },
                { "link": "https://www.example.org./third", "position": 3 },
                { "link": "https://example.org/also-third", "position": 3 }
            ]),
        );
        let first = ranked.observations.first().expect("the rank");
        assert_eq!(first.url.as_deref(), Some("https://www.example.org./third"));
        let unranked = rank(
            "https://example.org./",
            &json!([
                { "link": "https://example.org.other/" },
                { "link": "https://notexample.org/" },
                { "link": "https://shop.example.org/a" },
                { "link": "https://example.org/b" }
            ]),
        );
        let first = unranked.observations.first().expect("the rank");
        assert_eq!(first.url.as_deref(), Some("https://shop.example.org/a"));
        assert_eq!(unranked.observations.len(), 5);
    }

    #[test]
    fn a_project_without_a_host_is_refused() {
        let error = rank_result("https://", page(&json!({}))).expect_err("a refusal");
        assert_eq!(error.code, "invalid_project");
        assert_eq!(object(None), &Map::new());
    }
}
