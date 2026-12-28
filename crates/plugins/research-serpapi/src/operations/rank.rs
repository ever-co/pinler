// SPDX-License-Identifier: Apache-2.0
//! Where a project stands in the organic results of a search.

use ever_pinler_core::contract::Answer;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::manifest::{Metering, Offer};
use ever_pinler_plugin_api::settings::{Choices, Field};
use ever_pinler_research_provider_api::{Observation, Observed, Plan, RunRequest, RunResult};
use ever_pinler_supplier_evidence::values::{list, number, object, rows, text};
use ever_pinler_supplier_evidence::{
    Details, InputCheck, RankPage, is_blank, observation, project_site, rank_result, safe_link,
    supplied_rows,
};
use serde_json::{Map, Value};

use super::LONGEST_SEARCH;
use super::place::{self, Place};
use super::sources::filled;
use crate::search::{Deadline, Found, Parameters, completed};

pub(super) const KEY: &str = "rank";

const KEYWORD: &str = "Keyword";
const DEVICE: &str = "Device";
const DEVICES: [&str; 2] = ["desktop", "mobile"];
const FRESHNESS: &str = "Result freshness";
const FRESH: &str = "request fresh results";
const CHOICES_OF_FRESHNESS: [&str; 2] = ["allow cached results", FRESH];

pub(super) fn offer() -> Offer {
    Offer::new(KEY, "Collect a localized organic results page.")
        .fields(vec![
            Field::text("keyword", KEYWORD).required(),
            Field::select("device", DEVICE, Choices::plain(&DEVICES)),
            Field::select(
                "freshness",
                FRESHNESS,
                Choices::plain(&CHOICES_OF_FRESHNESS),
            ),
            place::field(),
        ])
        .metering(Metering::PerRun)
}

pub(super) fn plan(request: &RunRequest) -> Answer<Plan> {
    if !is_blank(request.input.get("keyword")) {
        Search::read(request)?;
    }
    Ok(Plan::PER_RUN)
}

pub(super) async fn run(host: &HostHandle, request: &RunRequest) -> Answer<RunResult> {
    let search = Search::read(request)?;
    let found = completed(host, &search.parameters(), Deadline::from_now()).await?;
    rank_result(&request.project.domain, search.page(&found))
}

struct Search {
    keyword: String,
    place: Place,
    language: String,
    device: &'static str,
    /// Whether the supplier may not answer from its cache.
    is_fresh: bool,
}

impl Search {
    fn read(request: &RunRequest) -> Answer<Self> {
        let mut check = InputCheck::new(&request.input);
        let search = Self {
            keyword: check.text("keyword", KEYWORD, LONGEST_SEARCH).to_owned(),
            place: Place::read(&mut check, &request.project),
            language: request.project.language.clone(),
            device: check.choice_or_first("device", DEVICE, &DEVICES),
            is_fresh: check.choice_or_first("freshness", FRESHNESS, &CHOICES_OF_FRESHNESS) == FRESH,
        };
        check.end()?;
        project_site(&request.project.domain)?;
        Ok(search)
    }

    fn parameters(&self) -> Parameters {
        let mut parameters = vec![
            ("engine", "google".to_owned()),
            ("q", self.keyword.clone()),
            ("hl", self.language.clone()),
            self.place.parameter(),
            ("device", self.device.to_owned()),
        ];
        if self.is_fresh {
            parameters.push(("no_cache", "true".to_owned()));
        }
        parameters
    }

    fn page(&self, found: &Found) -> RankPage {
        let supplied = found.data.get("organic_results");
        let receipt = found.receipt();
        let freshness = if self.is_fresh {
            "requested fresh"
        } else {
            "cache permitted"
        };
        let details = Details::new()
            .with("market", self.place.market.clone())
            .known("country", self.place.country.clone())
            .with("language", self.language.clone())
            .with("device", self.device)
            .known("supplierSearchId", receipt.search_id)
            .known("observedAt", receipt.observed_at)
            .with("supplierRequests", 1 + receipt.archive_reads)
            .with("searchSubmissions", 1)
            .with("archiveReads", receipt.archive_reads)
            .with("freshness", freshness)
            .known("resultsShownFor", other_spelling(found));
        RankPage {
            keyword: self.keyword.clone(),
            organic: rows(supplied).filter_map(organic).collect(),
            supplied: supplied_rows(&found.data, list(supplied)),
            details,
        }
    }
}

/// The phrase the search engine showed results for in place of the keyword, because it took the keyword for a mistake.
fn other_spelling(found: &Found) -> Option<&str> {
    let search = object(found.data.get("search_information"));
    filled(search.get("showing_results_for"))
}

/// One result, or nothing for a row that leads nowhere.
fn organic(row: &Map<String, Value>) -> Option<Observation> {
    let url = safe_link(row.get("link"))?;
    let details = Details::new().known("snippet", row.get("snippet").cloned());
    Some(Observation {
        value: number(row.get("position")).map(Observed::Number),
        url: Some(url.into()),
        ..observation("organic-result", text(row.get("title")), details)
    })
}
