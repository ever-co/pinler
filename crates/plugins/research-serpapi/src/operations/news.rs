// SPDX-License-Identifier: Apache-2.0
//! The news stories for a search phrase.

use std::collections::HashSet;
use std::iter::once;

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::manifest::{Metering, Offer};
use ever_pinler_plugin_api::settings::{Choices, Field};
use ever_pinler_research_provider_api::{Observation, Plan, RunRequest, RunResult};
use ever_pinler_supplier_evidence::values::{object, rows, text};
use ever_pinler_supplier_evidence::{
    Details, InputCheck, is_blank, is_moment, observation, safe_link,
};
use serde_json::{Map, Value};

use super::sources::{self, Phrase, QUERY, country_field, filled, is_complete, phrase_field};
use crate::search::{Deadline, Parameters, submit};

pub(super) const KEY: &str = "news";

const ORDER: &str = "Order";
const NEWEST: &str = "newest first";
const ORDERS: [&str; 2] = ["most relevant", NEWEST];
/// The most stories a run keeps.
const MOST_STORIES: usize = 20;

pub(super) fn offer() -> Offer {
    let what = "Find news stories for a search phrase, with their publisher and date.";
    let order = Field::select("order", ORDER, Choices::plain(&ORDERS));
    Offer::new(KEY, what)
        .fields(vec![phrase_field(), order, country_field()])
        .metering(Metering::PerRun)
}

pub(super) fn plan(request: &RunRequest) -> Answer<Plan> {
    if !is_blank(request.input.get(QUERY)) {
        Search::read(request)?;
    }
    Ok(Plan::PER_RUN)
}

pub(super) async fn run(host: &HostHandle, request: &RunRequest) -> Answer<RunResult> {
    let search = Search::read(request)?;
    let found = submit(host, &search.parameters(), Deadline::from_now()).await?;
    if !is_complete(&found) {
        let log = "The search supplier could not complete the news search. Check the connection and allowance.";
        return Err(CallError::permanent("search_failed", log));
    }
    let mut addresses = HashSet::new();
    let stories = rows(found.data.get("news_results"))
        .flat_map(told)
        .filter_map(story)
        .filter(|story| addresses.insert(story.url.clone()))
        .take(MOST_STORIES);
    let receipt = sources::receipt(&found).with("order", search.order);
    Ok(search.phrase.result("news-search", receipt, stories))
}

struct Search {
    phrase: Phrase,
    order: &'static str,
}

impl Search {
    fn read(request: &RunRequest) -> Answer<Self> {
        let mut check = InputCheck::new(&request.input);
        let order = check.choice_or_first("order", ORDER, &ORDERS);
        let phrase = Phrase::read(check, request)?;
        Ok(Self { phrase, order })
    }

    fn parameters(&self) -> Parameters {
        let mut parameters = self.phrase.parameters("google_news", "q");
        if self.order == NEWEST {
            parameters.push(("so", "1".to_owned()));
        }
        parameters
    }
}

/// The stories of a row. It is one story, or several about the same event with one of them in front.
fn told(row: &Map<String, Value>) -> impl Iterator<Item = &Map<String, Value>> {
    let in_front = object(row.get("highlight"));
    once(row)
        .chain(once(in_front))
        .chain(rows(row.get("stories")))
}

/// A story, or nothing for a row that leads nowhere or has no title.
fn story(row: &Map<String, Value>) -> Option<Observation> {
    let link = safe_link(row.get("link"))?;
    let title = filled(row.get("title"))?;
    let published = text(row.get("iso_date"));
    let details = Details::new()
        .with("publisher", filled(object(row.get("source")).get("name")))
        .with("publishedAt", is_moment(published).then_some(published));
    Some(Observation {
        url: Some(link.into()),
        ..observation("news", title, details)
    })
}
