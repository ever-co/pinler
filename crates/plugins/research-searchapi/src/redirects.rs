// SPDX-License-Identifier: Apache-2.0
//! The page behind a redirect of the search engine.
//!
//! Some results lead to an address of the search engine that only leads on. Such a row has a token, and for the token
//! the supplier tells the page, 25 at a time, for nothing. It may answer that it is not ready for some of them; those
//! are asked for once more. Whatever stays unknown keeps its redirect, and the receipt says how many there are. The
//! search itself was paid for, so nothing that goes wrong here loses it.

use std::collections::BTreeMap;
use std::time::Duration;

use ever_pinler_supplier_evidence::values::{list, object, rows, text};
use ever_pinler_supplier_evidence::{Details, citation_url, is_search_redirect};
use ever_pinler_text_rules::characters::trim;
use ever_pinler_text_rules::length::utf16_units;
use serde_json::{Map, Value, json};
use tokio::time::sleep;
use url::Url;

use crate::search::Supplier;

const ENGINE: &str = "google_resolve";
const TIMEOUT_MS: u64 = 15_000;
const MOST_TOKENS: usize = 25;
const LONGEST_TOKEN: usize = 5000;
const MOST_REQUESTS: u64 = 2;
/// The longest pause the supplier may ask for, in seconds.
const LONGEST_PAUSE: f64 = 10.0;

/// A list of results whose links lead to their pages, as far as that is known.
pub(crate) struct Links {
    /// The list, or what the supplier sent in its place.
    pub(crate) items: Option<Value>,
    /// How many requests it took.
    pub(crate) requests: u64,
    /// What came of them, when a row had a redirect.
    pub(crate) receipt: Option<Value>,
}

impl Links {
    /// The list as the supplier sent it.
    pub(crate) fn untouched(items: Option<&Value>) -> Self {
        Self {
            items: items.cloned(),
            requests: 0,
            receipt: None,
        }
    }

    /// The list with the pages behind its redirects.
    pub(crate) async fn read(supplier: &Supplier, items: Option<&Value>) -> Self {
        let results = list(items).unwrap_or_default();
        let wrapped = Wrapped::read(results);
        if wrapped.rows == 0 {
            return Self::untouched(items);
        }
        let (pages, requests) = wrapped.ask(supplier).await;
        let page_of = |place: usize| pages.get(wrapped.token_of_row.get(&place)?);
        let resolved = (0..results.len()).filter(|place| page_of(*place).is_some());
        let resolved = resolved.count() as u64;
        let items = results.iter().enumerate().map(|(place, row)| {
            let Some(page) = page_of(place) else {
                return row.clone();
            };
            let mut row = object(Some(row)).clone();
            row.insert("link".to_owned(), page.as_str().into());
            Value::Object(row)
        });
        let receipt = Details::new()
            .with("wrappedRows", wrapped.rows)
            .with("resolvedRows", resolved)
            .with("unresolvedRows", wrapped.rows - resolved)
            .with("attemptedTokens", wrapped.tokens.len())
            .with("freeLookupRequests", requests);
        Self {
            items: Some(items.collect()),
            requests,
            receipt: Some(Value::Object(receipt.into())),
        }
    }
}

struct Token {
    /// What this list calls it.
    id: String,
    token: String,
}

/// The rows with a redirect.
#[derive(Default)]
struct Wrapped {
    rows: u64,
    tokens: Vec<Token>,
    token_of_row: BTreeMap<usize, usize>,
}

impl Wrapped {
    fn read(results: &[Value]) -> Self {
        let mut wrapped = Self::default();
        for (place, row) in results.iter().enumerate() {
            let row = object(Some(row));
            let link = citation_url(text(row.get("link")));
            if link.is_some_and(|link| is_search_redirect(&link)) {
                wrapped.rows += 1;
                wrapped.add(place, text(row.get("link_token")));
            }
        }
        wrapped
    }

    /// Two rows may have one token, which is asked for once.
    fn add(&mut self, place: usize, token: &str) {
        if trim(token).is_empty() || utf16_units(token) > LONGEST_TOKEN {
            return;
        }
        let known = self.tokens.iter().position(|known| known.token == token);
        let number = known.unwrap_or(self.tokens.len());
        if number == MOST_TOKENS {
            return;
        }
        if known.is_none() {
            self.tokens.push(Token {
                id: format!("row-{place}"),
                token: token.to_owned(),
            });
        }
        self.token_of_row.insert(place, number);
    }

    /// The page of each token that has one, and the number of requests.
    async fn ask(&self, supplier: &Supplier) -> (BTreeMap<usize, Url>, u64) {
        let mut pages = BTreeMap::new();
        let mut waiting: Vec<(usize, &Token)> = self.tokens.iter().enumerate().collect();
        let mut requests = 0;
        while !waiting.is_empty() && requests < MOST_REQUESTS {
            requests += 1;
            let asked = waiting.iter();
            let asked = asked.map(|(_, one)| json!({ "id": one.id, "link_token": one.token }));
            let asked = asked.collect::<Vec<Value>>();
            let body = json!({ "engine": ENGINE, "results": asked });
            let parameters = vec![("engine", ENGINE.to_owned())];
            let Ok(answer) = supplier.ask(&parameters, &body, TIMEOUT_MS).await else {
                break;
            };
            let said = by_id(&answer);
            waiting.retain(|(number, one)| match Said::read(&said, one) {
                Said::NotReady => true,
                Said::Page(page) => {
                    pages.insert(*number, page);
                    false
                }
                Said::Nothing => false,
            });
            let Some(pause) = pause(&answer) else { break };
            if !waiting.is_empty() && requests < MOST_REQUESTS {
                sleep(pause).await;
            }
        }
        (pages, requests)
    }
}

/// The rows of an answer by their id. An id that came twice says nothing.
fn by_id(answer: &Map<String, Value>) -> BTreeMap<&str, Option<&Map<String, Value>>> {
    let mut said = BTreeMap::new();
    for row in rows(answer.get("results")) {
        let known = said.entry(text(row.get("id")));
        known.and_modify(|known| *known = None).or_insert(Some(row));
    }
    said
}

/// What the supplier says about one token.
enum Said {
    Page(Url),
    NotReady,
    Nothing,
}

impl Said {
    fn read(said: &BTreeMap<&str, Option<&Map<String, Value>>>, one: &Token) -> Self {
        let row = said.get(one.id.as_str()).copied().flatten();
        let Some(row) = row.filter(|row| !row.contains_key("error")) else {
            return Self::Nothing;
        };
        if let Some(token) = row.get("link_token") {
            let is_same = token.as_str() == Some(one.token.as_str());
            return if is_same {
                Self::NotReady
            } else {
                Self::Nothing
            };
        }
        let page = citation_url(text(row.get("link")));
        page.filter(|page| !is_search_redirect(page))
            .map_or(Self::Nothing, Self::Page)
    }
}

/// How long to wait before the next request. Without a sound time there is none.
fn pause(answer: &Map<String, Value>) -> Option<Duration> {
    let seconds = answer.get("retry_after")?.as_f64()?;
    let is_sound = (0.0..=LONGEST_PAUSE).contains(&seconds);
    is_sound.then(|| Duration::from_secs_f64(seconds))
}
