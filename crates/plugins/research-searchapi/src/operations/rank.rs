// SPDX-License-Identifier: Apache-2.0
//! Where a project stands in the organic results of a search.

use ever_pinler_core::contract::Answer;
use ever_pinler_plugin_api::manifest::{Metering, Offer};
use ever_pinler_plugin_api::settings::{Choices, Field};
use ever_pinler_research_provider_api::{
    Observation, Observed, Plan, Project, RunRequest, RunResult,
};
use ever_pinler_supplier_evidence::values::{list, number, rows, text};
use ever_pinler_supplier_evidence::{
    Details, InputCheck, RankPage, is_blank, observation, project_site, rank_result, safe_link,
    supplied_rows,
};
use serde_json::{Map, Value};

use super::{LONGEST_SEARCH, place};
use crate::redirects::Links;
use crate::search::{Found, Parameters, Supplier, not_finished};

pub(super) const KEY: &str = "rank";

const KEYWORD: &str = "Keyword";
const DEVICE: &str = "Device";
const DEVICES: [&str; 3] = ["desktop", "mobile", "tablet"];
const RESULTS: &str = "organic_results";

pub(super) fn offer() -> Offer {
    let what = "Measure the project domain’s position on one organic results page.";
    Offer::new(KEY, what)
        .fields(vec![
            Field::text("keyword", KEYWORD).required(),
            Field::select("device", DEVICE, Choices::plain(&DEVICES)),
        ])
        .metering(Metering::PerRun)
}

pub(super) fn plan(request: &RunRequest) -> Answer<Plan> {
    if !is_blank(request.input.get("keyword")) {
        Search::read(request)?;
    }
    Ok(Plan::PER_RUN)
}

pub(super) async fn run(supplier: &Supplier, request: &RunRequest) -> Answer<RunResult> {
    let search = Search::read(request)?;
    let found = supplier.search(&search.parameters()).await?;
    if !found.is_complete() {
        return Err(not_finished());
    }
    let links = Links::read(supplier, found.get(RESULTS)).await;
    rank_result(&request.project.domain, search.page(&found, links))
}

struct Search<'a> {
    keyword: &'a str,
    device: &'static str,
    project: &'a Project,
}

impl<'a> Search<'a> {
    fn read(request: &'a RunRequest) -> Answer<Self> {
        let mut check = InputCheck::new(&request.input);
        let search = Self {
            keyword: check.text("keyword", KEYWORD, LONGEST_SEARCH),
            device: check.choice_or_first("device", DEVICE, &DEVICES),
            project: &request.project,
        };
        check.end()?;
        project_site(&request.project.domain)?;
        Ok(search)
    }

    fn parameters(&self) -> Parameters {
        vec![
            ("engine", "google".to_owned()),
            ("q", self.keyword.to_owned()),
            ("hl", self.project.language.clone()),
            place(&self.project.market),
            ("device", self.device.to_owned()),
        ]
    }

    fn page(&self, found: &Found, links: Links) -> RankPage {
        let details = Details::new()
            .with("market", self.project.market.as_str())
            .with("language", self.project.language.as_str())
            .with("device", self.device)
            .known("supplierSearchId", found.search_id())
            .known("observedAt", found.observed_at())
            .with("supplierRequests", 1 + links.requests)
            .with("searchSubmissions", 1)
            .known("linkResolution", links.receipt);
        RankPage {
            keyword: self.keyword.to_owned(),
            organic: rows(links.items.as_ref()).filter_map(organic).collect(),
            supplied: supplied_rows(&found.0, list(found.get(RESULTS))),
            details,
        }
    }
}

/// One result, or nothing for a row that leads nowhere.
fn organic(row: &Map<String, Value>) -> Option<Observation> {
    let url = safe_link(row.get("link"))?;
    let details = Details::new().with("snippet", text(row.get("snippet")));
    Some(Observation {
        value: number(row.get("position")).map(Observed::Number),
        url: Some(url.into()),
        ..observation("organic-result", text(row.get("title")), details)
    })
}
