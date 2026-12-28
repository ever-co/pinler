// SPDX-License-Identifier: Apache-2.0
//! Difficulty, volume and competition of a few keywords, from one call.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_research_provider_api::{KeywordFigures, KeywordOverview, KeywordOverviewRequest};
use ever_pinler_supplier_evidence::values::{number, object, rows, text};
use ever_pinler_text_rules::characters::trim;
use serde_json::json;

use crate::place::{NO_LANGUAGE, NO_PLACE, place_of};
use crate::wire::{NO_ROWS, Question, Row, members};

/// A visitor waits for the answer.
const ANSWER_MS: u64 = 30_000;

/// The figures of each keyword in the order asked. A keyword the supplier does not have keeps empty figures.
pub(crate) async fn keyword_overview(
    host: &HostHandle,
    request: KeywordOverviewRequest,
) -> Answer<KeywordOverview> {
    let request = request.checked()?;
    if host.workspace().is_some() {
        let log = "an overview of keywords works with the account of the operator only";
        return Err(CallError::permanent("operators_account_only", log));
    }
    let place = place_of(&request.market);
    let place = place.ok_or_else(|| CallError::permanent("invalid_input", NO_PLACE))?;
    if trim(&request.language).is_empty() {
        return Err(CallError::permanent("invalid_input", NO_LANGUAGE));
    }
    let body = members([
        ("keywords", json!(request.keywords)),
        ("location_name", json!(place)),
        ("language_code", json!(request.language)),
    ]);
    let question = Question {
        path: "dataforseo_labs/google/keyword_overview/live".to_owned(),
        body,
        timeout_ms: ANSWER_MS,
        also: Some(NO_ROWS),
    };
    let task = question.ask(host).await?.task;
    let result = rows(task.get("result")).next();
    let items: Vec<&Row> = rows(result.and_then(|result| result.get("items"))).collect();
    let keywords = request.keywords.into_iter();
    Ok(KeywordOverview {
        keywords: keywords
            .map(|keyword| figures_of(keyword, &items))
            .collect(),
        cost: number(task.get("cost")),
    })
}

/// The supplier gives a keyword back in small letters.
fn figures_of(keyword: String, items: &[&Row]) -> KeywordFigures {
    let wanted = keyword.to_lowercase();
    let is_wanted = |item: &&&Row| text(item.get("keyword")).to_lowercase() == wanted;
    let item = items.iter().find(is_wanted);
    let read = |group: &str, name: &str| object(item?.get(group)).get(name);
    let level = text(read("keyword_info", "competition_level"));
    KeywordFigures {
        keyword,
        difficulty: number(read("keyword_properties", "keyword_difficulty")),
        search_volume: number(read("keyword_info", "search_volume")),
        competition: number(read("keyword_info", "competition")),
        competition_level: (!level.is_empty()).then(|| level.to_owned()),
        cpc: number(read("keyword_info", "cpc")),
    }
}
