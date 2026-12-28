// SPDX-License-Identifier: Apache-2.0
//! What the searches for the sources of an article share: a video, a news story, or what a video says.

use ever_pinler_core::contract::Answer;
use ever_pinler_plugin_api::settings::Field;
use ever_pinler_research_provider_api::{Observation, Observed, RunRequest, RunResult};
use ever_pinler_supplier_evidence::values::text;
use ever_pinler_supplier_evidence::{Details, InputCheck, is_country, names_an_error, observation};
use ever_pinler_text_rules::characters::trim;
use serde_json::Value;

use crate::search::{Found, Parameters};

/// The field of the phrase.
pub(super) const QUERY: &str = "query";

const PHRASE: &str = "Search phrase";
const COUNTRY: &str = "Country code (defaults to the project country)";
const LONGEST_PHRASE: usize = 200;

pub(super) fn phrase_field() -> Field {
    Field::text(QUERY, PHRASE).required()
}

pub(super) fn country_field() -> Field {
    Field::text("country", COUNTRY).says_optional()
}

/// A phrase, searched for in a country and a language.
pub(super) struct Phrase {
    text: String,
    /// Two small letters, or nothing for a market that names no country.
    country: Option<String>,
    language: String,
}

impl Phrase {
    /// Reads the fields, and ends the check.
    pub(super) fn read(mut check: InputCheck<'_>, request: &RunRequest) -> Answer<Self> {
        let text = check.text(QUERY, PHRASE, LONGEST_PHRASE).to_owned();
        let chosen = check.country("country", COUNTRY);
        check.end()?;
        let market = &request.project.market;
        let of_market = || is_country(market).then(|| market.to_ascii_lowercase());
        Ok(Self {
            text,
            country: chosen.or_else(of_market),
            language: request.project.language.clone(),
        })
    }

    /// The parameters of a search. `query` is the name the engine has for the phrase.
    pub(super) fn parameters(&self, engine: &str, query: &'static str) -> Parameters {
        let mut parameters = vec![
            ("engine", engine.to_owned()),
            (query, self.text.clone()),
            ("hl", self.language.clone()),
        ];
        parameters.extend(self.country.clone().map(|country| ("gl", country)));
        parameters
    }

    /// Numbers the findings, behind an observation of this kind that counts them and says how they were searched for.
    pub(super) fn result(
        &self,
        kind: &str,
        receipt: Details,
        found: impl Iterator<Item = Observation>,
    ) -> RunResult {
        let numbered = found.zip(1_u64..).map(|(one, order)| Observation {
            value: Some(Observed::Number(order.into())),
            ..one
        });
        let found: Vec<Observation> = numbered.collect();
        let details = receipt
            .with("country", self.country.clone())
            .with("language", self.language.clone());
        let search = Observation {
            value: Some(Observed::Number(found.len().into())),
            ..observation(kind, self.text.clone(), details)
        };
        RunResult {
            observations: std::iter::once(search).chain(found).collect(),
            ..RunResult::default()
        }
    }
}

/// Whether the supplier says that the search was made.
pub(super) fn has_succeeded(found: &Found) -> bool {
    text(found.metadata().get("status")).eq_ignore_ascii_case("success")
}

/// Whether the search was made and named nothing that went wrong. It may have found nothing.
pub(super) fn is_complete(found: &Found) -> bool {
    has_succeeded(found) && !names_an_error(&found.data)
}

pub(super) fn receipt(found: &Found) -> Details {
    let receipt = found.receipt();
    Details::new()
        .known("supplierSearchId", filled(found.metadata().get("id")))
        .known("observedAt", receipt.observed_at)
        .with("searchSubmissions", 1)
        .with("archiveReads", receipt.archive_reads)
}

/// A text without the spaces around it, or nothing.
pub(super) fn filled(value: Option<&Value>) -> Option<&str> {
    Some(trim(text(value))).filter(|text| !text.is_empty())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn read(country: &Value, market: &str) -> Answer<Phrase> {
        let request = json!({
            "operation": "videos",
            "input": { "query": "salon", "country": country },
            "project": { "domain": "example.com", "market": market, "language": "en" },
        });
        let request: RunRequest = serde_json::from_value(request).expect("a request");
        Phrase::read(InputCheck::new(&request.input), &request)
    }

    #[test]
    fn the_country_filled_in_comes_before_the_market() {
        let of_market = [json!(null), json!("")].map(|empty| (empty, "GB", Some("gb")));
        let others = [
            (json!(" ES "), "GB", Some("es")),
            (json!("ES"), "Madrid", Some("es")),
            (json!(null), "Madrid", None),
        ];
        for (filled_in, market, country) in of_market.into_iter().chain(others) {
            let phrase = read(&filled_in, market).expect("a phrase");
            assert_eq!(phrase.country.as_deref(), country, "{filled_in} {market}");
            let sent = phrase.parameters("youtube", "search_query");
            let sent = sent.iter().find(|(name, _)| *name == "gl");
            assert_eq!(
                sent.map(|(_, code)| code.as_str()),
                country,
                "{filled_in} {market}"
            );
        }
        for wrong in [json!("Spain"), json!("é"), json!(7)] {
            assert!(read(&wrong, "GB").is_err(), "{wrong}");
        }
    }
}
