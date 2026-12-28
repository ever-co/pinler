// SPDX-License-Identifier: Apache-2.0
//! The phrases a search engine suggests while somebody types, asked through a supplier.
//!
//! Two suppliers sell the same search in the same words, so the offer, the check of its form, the parameters and the
//! reading of the answer are here. The plugin only carries the parameters to its supplier.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_plugin_api::manifest::{Metering, Offer};
use ever_pinler_plugin_api::settings::Field;
use ever_pinler_research_provider_api::{Observation, Observed, Plan, RunRequest, RunResult};
use ever_pinler_text_rules::characters::trim;
use serde_json::{Map, Value};

use crate::country::is_country;
use crate::details::{Details, observation};
use crate::input::{InputCheck, is_blank};
use crate::moments::receipt_time;
use crate::outcome::{names_an_error, supplied_rows};
use crate::values::{list, number, object, text};

/// The capability key of the offer.
pub const KEY: &str = "keywords";

const KEYWORD: &str = "Seed keyword";
const COUNTRY: &str = "Country code (defaults to the project country)";
const LONGEST: usize = 100;
/// The search is asked for as this browser asks for it.
const CLIENT: &str = "chrome";

/// The offer: one supplier call per seed keyword.
#[must_use]
pub fn offer() -> Offer {
    let what =
        "Discover the search phrases Google suggests for a seed keyword in a country and language.";
    Offer::new(KEY, what)
        .fields(vec![
            Field::text("keyword", KEYWORD).required(),
            Field::text("country", COUNTRY).says_optional(),
        ])
        .metering(Metering::PerCall)
}

/// One call. An empty seed keyword is left to the check of required fields, which has its own sentence.
///
/// # Errors
///
/// When the keyword is too long or the country is none.
pub fn plan(request: &RunRequest) -> Answer<Plan> {
    if !is_blank(request.input.get("keyword")) {
        Query::read(request)?;
    }
    Ok(Plan::per_call(1))
}

/// A seed keyword in a country and a language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Query {
    keyword: String,
    /// Two large letters.
    country: String,
    language: String,
}

impl Query {
    /// Reads the form.
    ///
    /// # Errors
    ///
    /// When a field is wrong, with the sentence for the person.
    pub fn read(request: &RunRequest) -> Answer<Self> {
        let mut check = InputCheck::new(&request.input);
        let keyword = check.text("keyword", KEYWORD, LONGEST);
        let country = match check.value("country") {
            None => Some(request.project.market.as_str()),
            Some(Value::String(chosen)) if chosen.is_empty() => {
                Some(request.project.market.as_str())
            }
            Some(chosen) => chosen.as_str(),
        };
        let country = country.map(trim);
        match country {
            None => check.refuse(format!("{COUNTRY}: enter a text.")),
            Some(country) if !is_country(country) => {
                check.refuse("Choose a two-letter country for autocomplete.");
            }
            Some(_) => {}
        }
        check.end()?;
        Ok(Self {
            keyword: keyword.to_owned(),
            country: country.unwrap_or_default().to_ascii_uppercase(),
            language: request.project.language.clone(),
        })
    }

    /// The parameters of the search, in their order.
    #[must_use]
    pub fn parameters(&self) -> [(&'static str, String); 5] {
        [
            ("engine", "google_autocomplete".to_owned()),
            ("client", CLIENT.to_owned()),
            ("q", self.keyword.clone()),
            ("gl", self.country.to_ascii_lowercase()),
            ("hl", self.language.clone()),
        ]
    }

    /// Reads the phrases, each with its place in the list, behind an observation that says how many of them could be
    /// read. `archive_reads` is how often the supplier was asked for the finished search.
    ///
    /// # Errors
    ///
    /// When the supplier says that the search failed.
    pub fn result(&self, answer: &Map<String, Value>, archive_reads: u64) -> Answer<RunResult> {
        let receipt = object(answer.get("search_metadata"));
        let succeeded = text(receipt.get("status")).eq_ignore_ascii_case("success");
        if names_an_error(answer) || !succeeded {
            let log = "The search supplier could not complete the autocomplete request. Check the connection and allowance.";
            return Err(CallError::permanent("search_failed", log));
        }
        let made = self.how(receipt);
        let supplied = list(answer.get("suggestions"));
        let phrases = supplied.unwrap_or_default().iter().zip(1_u64..);
        let phrases: Vec<Observation> = phrases
            .filter_map(|(row, order)| phrase(object(Some(row)), order, &made))
            .collect();
        let returned = supplied_rows(answer, supplied);
        let read = phrases.len() as u64;
        let details = made
            .with("returned", returned)
            .with("coverage", coverage(returned, read))
            .with("searchSubmissions", 1)
            .with("archiveReads", archive_reads);
        let found = Observation {
            value: returned.map(|_| Observed::Number(read.into())),
            ..observation("keyword-discovery", self.keyword.clone(), details)
        };
        Ok(RunResult {
            observations: std::iter::once(found).chain(phrases).collect(),
            ..RunResult::default()
        })
    }

    fn how(&self, receipt: &Map<String, Value>) -> Details {
        let id = trim(text(receipt.get("id")));
        Details::new()
            .with("method", "autocomplete")
            .with("country", self.country.clone())
            .with("language", self.language.clone())
            .with("client", CLIENT)
            .known("supplierSearchId", (!id.is_empty()).then_some(id))
            .known("observedAt", receipt_time(receipt))
    }
}

fn coverage(returned: Option<u64>, read: u64) -> &'static str {
    match returned {
        None => "unknown",
        Some(returned) if returned == read => "supplied",
        Some(_) => "partial",
    }
}

/// A phrase with its place in the supplier's list, or nothing for a row without one.
fn phrase(row: &Map<String, Value>, order: u64, made: &Details) -> Option<Observation> {
    let phrase = trim(text(row.get("value")));
    let kind = row
        .get("type")
        .filter(|kind| kind.is_string() || kind.is_number());
    let details = made
        .clone()
        .with("resultOrder", order)
        .with("supplierRelevance", number(row.get("relevance")))
        .with("suggestionType", kind.cloned());
    (!phrase.is_empty()).then(|| observation("keyword-suggestion", phrase, details))
}

#[cfg(test)]
mod tests {
    use ever_pinler_research_provider_api::Project;
    use serde_json::json;

    use super::*;

    fn asked(input: &Value, market: &str) -> RunRequest {
        RunRequest {
            operation: KEY.to_owned(),
            input: input.as_object().cloned().expect("an object"),
            project: Project {
                domain: "example.org".to_owned(),
                market: market.to_owned(),
                language: "en".to_owned(),
            },
        }
    }

    fn sentence(input: &Value, market: &str) -> Option<String> {
        plan(&asked(input, market))
            .err()
            .and_then(|error| error.person)
    }

    #[test]
    fn one_call_is_planned_and_a_wrong_form_is_refused_before_it() {
        let country = "Choose a two-letter country for autocomplete.";
        assert_eq!(
            plan(&asked(&json!({ "keyword": "bicycle" }), "IE")),
            Ok(Plan::per_call(1))
        );
        assert_eq!(plan(&asked(&json!({}), "IE")), Ok(Plan::per_call(1)));
        assert_eq!(
            plan(&asked(&json!({ "keyword": " " }), "Madrid")),
            Ok(Plan::per_call(1))
        );
        let long = json!({ "keyword": "x".repeat(101) });
        assert_eq!(
            sentence(&long, "IE").as_deref(),
            Some("Seed keyword: use at most 100 characters.")
        );
        assert_eq!(
            sentence(&json!({ "keyword": "bicycle" }), "Madrid").as_deref(),
            Some(country)
        );
        assert_eq!(
            sentence(&json!({ "keyword": "bicycle", "country": "ESP" }), "IE").as_deref(),
            Some(country)
        );
        let odd = sentence(&json!({ "keyword": 7, "country": null }), "IE");
        let both = "Seed keyword: enter a text. Country code (defaults to the project country): enter a text.";
        assert_eq!(odd.as_deref(), Some(both));
    }

    #[test]
    fn the_country_filled_in_is_asked_for_in_small_letters_and_reported_in_large_ones() {
        let request = asked(
            &json!({ "keyword": " bicycle ", "country": " es " }),
            "Madrid",
        );
        let query = Query::read(&request).expect("a query");
        let sent = query
            .parameters()
            .map(|(name, value)| format!("{name}={value}"))
            .join("&");
        assert_eq!(
            sent,
            "engine=google_autocomplete&client=chrome&q=bicycle&gl=es&hl=en"
        );
        let answer = json!({ "search_metadata": { "status": "Success" } });
        let result = query
            .result(answer.as_object().expect("an object"), 0)
            .expect("a result");
        let details = result.observations[0].details.as_ref().expect("details");
        assert_eq!(details.get("country"), Some(&json!("ES")));
        assert!(!details.contains_key("supplierSearchId"));
        assert!(!details.contains_key("observedAt"));
    }

    #[test]
    fn a_keyword_nobody_types_has_no_phrases() {
        let query = Query::read(&asked(&json!({ "keyword": "bicycle" }), "IE")).expect("a query");
        let nothing = "Google Autocomplete hasn't returned any results for this query.";
        let answer = json!({ "search_metadata": { "status": "Success" }, "error": nothing });
        let result = query.result(answer.as_object().expect("an object"), 0);
        let told = json!(result.expect("a result").observations);
        let found = told.as_array().expect("a list");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0]["value"], 0);
        assert_eq!(found[0]["details"]["returned"], 0);
        assert_eq!(found[0]["details"]["coverage"], "supplied");
    }

    #[test]
    fn a_list_that_is_missing_is_not_an_empty_one() {
        let query = Query::read(&asked(&json!({ "keyword": "bicycle" }), "IE")).expect("a query");
        for (suggestions, value, coverage) in [
            (json!([]), json!(0), "supplied"),
            (json!(null), json!(null), "unknown"),
            (json!({}), json!(null), "unknown"),
            (json!([{}]), json!(0), "partial"),
            (
                json!([{ "value": "bicycle repair" }, 7]),
                json!(1),
                "partial",
            ),
        ] {
            let answer =
                json!({ "search_metadata": { "status": "success" }, "suggestions": suggestions });
            let result = query
                .result(answer.as_object().expect("an object"), 2)
                .expect("a result");
            let found = serde_json::to_value(&result.observations[0]).expect("JSON");
            assert_eq!(found["value"], value, "{suggestions}");
            assert_eq!(
                found["details"]["coverage"],
                json!(coverage),
                "{suggestions}"
            );
            assert_eq!(found["details"]["archiveReads"], json!(2));
        }
    }

    #[test]
    fn a_search_that_failed_is_no_empty_list() {
        let query = Query::read(&asked(&json!({ "keyword": "bicycle" }), "IE")).expect("a query");
        for answer in [
            json!({}),
            json!({ "search_metadata": { "status": "Error" }, "suggestions": [] }),
            json!({ "search_metadata": { "status": "Success" }, "error": "No allowance left", "suggestions": [] }),
        ] {
            let error = query
                .result(answer.as_object().expect("an object"), 0)
                .expect_err("a failure");
            assert_eq!(error.person, None);
            assert!(
                error
                    .log
                    .starts_with("The search supplier could not complete"),
                "{}",
                error.log
            );
        }
    }
}
