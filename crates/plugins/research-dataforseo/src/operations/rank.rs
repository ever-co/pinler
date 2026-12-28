// SPDX-License-Identifier: Apache-2.0
//! Where the project stands among the ordinary results of a search.

use ever_pinler_core::contract::Answer;
use ever_pinler_research_provider_api::{Observation, Observed, RunRequest, RunResult};
use ever_pinler_supplier_evidence::values::{list, number, object, rows, text};
use ever_pinler_supplier_evidence::{Details, RankPage, observation, rank_result, safe_link};
use ever_pinler_text_rules::characters::trim;
use serde_json::Value;

use crate::wire::{Row, SOME_PAGES, code_of};

const ORGANIC: &str = "organic";

/// Reads the results of the search `asked`.
pub(super) fn findings(request: &RunRequest, asked: &Row, task: &Row) -> Answer<RunResult> {
    let page = rows(task.get("result")).next();
    let page = page.unwrap_or_else(|| object(None));
    let search = Details::new()
        .known("taskId", task.get("id").cloned())
        .known("datetime", page.get("datetime").cloned())
        .known("location", page.get("location_code").cloned())
        .with("language", request.project.language.as_str())
        .known("device", asked.get("device").cloned());
    let organic = rows(page.get("items")).filter_map(|item| result(item, &search));
    let supplied = list(page.get("items")).map(|items| {
        let organic = items.iter().filter(|item| may_be_organic(item));
        organic.count() as u64
    });
    // Pages are missing, so a site that is not among these results may still stand in the others.
    let supplied = supplied.filter(|_| code_of(task.get("status_code")) != Some(SOME_PAGES));
    let found = RankPage {
        keyword: text(asked.get("keyword")).to_owned(),
        organic: organic.collect(),
        supplied,
        details: search.known("requestedDepth", asked.get("depth").cloned()),
    };
    rank_result(&request.project.domain, found)
}

/// An ordinary result a person can open.
fn result(item: &Row, search: &Details) -> Option<Observation> {
    if text(item.get("type")) != ORGANIC {
        return None;
    }
    let url = safe_link(item.get("url"))?;
    let title = Some(text(item.get("title"))).filter(|title| !title.is_empty());
    let label = title.unwrap_or_else(|| text(item.get("domain")));
    let place = item.get("rank_absolute").cloned();
    let details = search.clone().known("absolutePosition", place);
    Some(Observation {
        value: number(item.get("rank_group")).map(Observed::Number),
        url: Some(url.into()),
        ..observation("organic-result", label, details)
    })
}

/// Whether an entry counts as a result that was sent. One that does not say what it is might have been one.
fn may_be_organic(item: &Value) -> bool {
    let kind = text(object(Some(item)).get("type"));
    trim(kind).is_empty() || kind == ORGANIC
}
