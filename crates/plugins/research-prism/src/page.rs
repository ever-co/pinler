// SPDX-License-Identifier: Apache-2.0
//! One page of rows for a query: what is asked, and what is told about the page itself.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::manifest::{Metering, Offer};
use ever_pinler_plugin_api::outbound::HttpRequest;
use ever_pinler_plugin_api::plugin::not_offered;
use ever_pinler_plugin_api::settings::Field;
use ever_pinler_research_provider_api::{Observation, Observed, Plan, RunRequest, RunResult};
use ever_pinler_supplier_evidence::values::{is_set, list, number, object};
use ever_pinler_supplier_evidence::{
    Details, InputCheck, TIMEOUT_MS, json_object, observation, project_site,
};
use serde_json::{Map, Value};
use url::Url;

use crate::origin::origin;
use crate::{KEY_FIELD, PrismGateway, rows};

const NEAR: &str = "City or area";
const LIMIT: &str = "Results per request (1–20)";
/// The longest query and the longest name of a place, in characters.
const LONGEST: usize = 500;
const USUAL_LIMIT: u8 = 2;
const HIGHEST_LIMIT: u8 = 20;

const fn query_label(gateway: PrismGateway) -> &'static str {
    match gateway {
        PrismGateway::Places => "Business or category",
        PrismGateway::Forums => "Topic or buyer question",
    }
}

pub(crate) fn offer(gateway: PrismGateway) -> Offer {
    let known = gateway.known();
    let mut fields = vec![Field::text("query", query_label(gateway)).required()];
    if gateway == PrismGateway::Places {
        fields.push(Field::text("near", NEAR).required());
    }
    fields.push(Field::whole("limit", LIMIT).placeholder("2"));
    Offer::new(known.operation, known.description)
        .fields(fields)
        .metering(Metering::PerCall)
}

/// Checks the whole input. Every page is one request.
pub(crate) fn plan(gateway: PrismGateway, request: &RunRequest) -> Answer<Plan> {
    Page::read(gateway, request)?;
    Ok(Plan::per_call(1))
}

pub(crate) async fn run(
    gateway: PrismGateway,
    host: &HostHandle,
    request: &RunRequest,
) -> Answer<RunResult> {
    let known = gateway.known();
    let origin = origin(host, known.origin_variable)?;
    let page = Page::read(gateway, request)?;
    let key = host.secret(KEY_FIELD)?.reveal();
    let asked = HttpRequest::get(page.address(&origin)?).header("x-api-key", key);
    let said = json_object(host.http()?.as_ref(), known.name, asked, TIMEOUT_MS).await?;
    page.result(&said)
}

/// The page that is asked for.
struct Page<'a> {
    gateway: PrismGateway,
    /// The host of the project, which only a business is compared with.
    site: String,
    query: &'a str,
    limit: u8,
    /// The place, where businesses are looked for.
    near: Option<&'a str>,
}

impl<'a> Page<'a> {
    fn read(gateway: PrismGateway, request: &'a RunRequest) -> Answer<Self> {
        if request.operation != gateway.known().operation {
            return Err(not_offered(&request.operation));
        }
        let mut check = InputCheck::new(&request.input);
        let mut page = Self {
            gateway,
            site: String::new(),
            query: check.text("query", query_label(gateway), LONGEST),
            near: (gateway == PrismGateway::Places).then(|| check.text("near", NEAR, LONGEST)),
            limit: limit(&mut check),
        };
        check.end()?;
        if gateway == PrismGateway::Places {
            page.site = project_site(&request.project.domain)?;
        }
        Ok(page)
    }

    fn address(&self, origin: &Url) -> Answer<Url> {
        let url = origin.join(self.gateway.known().path);
        let mut url =
            url.map_err(|error| CallError::permanent("invalid_address", error.to_string()))?;
        let mut parameters = url.query_pairs_mut();
        parameters.append_pair("q", self.query);
        parameters.append_pair("limit", &self.limit.to_string());
        match self.near {
            Some(near) => parameters.append_pair("near", near),
            None => parameters.append_pair("sort", "new"),
        };
        drop(parameters);
        Ok(url)
    }

    fn result(&self, said: &Map<String, Value>) -> Answer<RunResult> {
        let rows = list(said.get("data")).filter(|_| !is_set(said.get("error")));
        let Some(rows) = rows else {
            let log = "The gateway returned no usable results envelope.";
            return Err(CallError::permanent("unusable_answer", log));
        };
        let page = rows.iter().take(self.limit.into());
        let mut told = Vec::new();
        for (row, place) in page.clone().zip(1_u64..) {
            let row = object(Some(row));
            told.extend(match self.gateway {
                PrismGateway::Places => rows::business(row, place, &self.site),
                PrismGateway::Forums => rows::discussion(row, place),
            });
        }
        let mut observations = vec![self.coverage(said, rows.len(), page.count(), told.len())];
        observations.extend(told);
        Ok(RunResult {
            observations,
            ..RunResult::default()
        })
    }

    /// What is known about the page itself: `returned` rows came, `looked_at` of them were read, and `usable` ones say
    /// something.
    fn coverage(
        &self,
        said: &Map<String, Value>,
        returned: usize,
        looked_at: usize,
        usable: usize,
    ) -> Observation {
        let known = self.gateway.known();
        let meta = object(said.get("meta"));
        let more = match meta.get(known.continuation) {
            Some(Value::Null) => Some(false),
            Some(Value::String(next)) if !next.is_empty() => Some(true),
            _ => None,
        };
        let is_whole = usable == returned;
        let details = Details::new()
            .with("method", known.operation)
            .with("near", self.near)
            .with("requestedLimit", self.limit)
            .with("returned", returned)
            .with("unusable", looked_at - usable)
            .with("reportedCount", number(meta.get("count")))
            .with("moreAvailable", more)
            .with("coverage", if is_whole { "supplied" } else { "partial" })
            .with("supplierRequests", 1);
        Observation {
            value: Some(Observed::Number(usable.into())),
            ..observation("research-page", self.query, details)
        }
    }
}

/// How many rows are asked for, as a number or as its digits.
fn limit(check: &mut InputCheck<'_>) -> u8 {
    let given = match check.value("limit") {
        None => return USUAL_LIMIT,
        Some(Value::String(digits)) => {
            let is_number =
                !digits.is_empty() && digits.bytes().all(|digit| digit.is_ascii_digit());
            is_number.then(|| digits.parse().unwrap_or(f64::MAX).min(f64::MAX))
        }
        Some(given) => number(Some(given)).and_then(|given| given.as_f64()),
    };
    let wrong = match given {
        None => "check this value",
        Some(given) if given.fract() != 0.0 => "enter a whole number",
        Some(given) if given < 1.0 => "enter 1 or more",
        Some(given) if given > f64::from(HIGHEST_LIMIT) => "enter 20 or less",
        Some(given) => {
            let mut limits = (1..=HIGHEST_LIMIT).rev();
            let limit = limits.find(|limit| f64::from(*limit) <= given);
            return limit.unwrap_or(USUAL_LIMIT);
        }
    };
    check.refuse(format!("{LIMIT}: {wrong}."));
    USUAL_LIMIT
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn read(given: Value) -> Result<u8, String> {
        let input = Map::from_iter([("limit".to_owned(), given)]);
        let mut check = InputCheck::new(&input);
        let limit = limit(&mut check);
        let sentence = |error: CallError| error.person.unwrap_or_default();
        check.end().map(|()| limit).map_err(sentence)
    }

    #[test]
    fn a_limit_is_a_whole_number_or_its_digits() {
        for (given, limit) in [(json!(1), 1), (json!(20.0), 20), (json!("05"), 5)] {
            assert_eq!(read(given), Ok(limit));
        }
        let nothing = Map::new();
        let mut check = InputCheck::new(&nothing);
        assert_eq!(limit(&mut check), USUAL_LIMIT);
        let cases = [
            (json!(null), "check this value"),
            (json!(""), "check this value"),
            (json!(true), "check this value"),
            (json!("-1"), "check this value"),
            (json!(2.5), "enter a whole number"),
            (json!(-0.0), "enter 1 or more"),
            (json!("0"), "enter 1 or more"),
            (json!(21), "enter 20 or less"),
            (json!("9".repeat(400)), "enter 20 or less"),
        ];
        for (given, sentence) in cases {
            let expected = format!("Results per request (1–20): {sentence}.");
            assert_eq!(read(given), Err(expected));
        }
    }
}
