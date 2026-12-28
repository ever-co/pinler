// SPDX-License-Identifier: Apache-2.0
//! The plugins with a made-up account, beside answers in the form of Google.

use std::collections::BTreeMap;
use std::sync::Arc;

use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_plugin_research_google::Google;
use ever_pinler_research_provider_api::{Project, ResearchProvider, RunRequest, RunResult};
use ever_pinler_supplier_evidence::testing::{OldCall, old_calls, provider_with};
use ever_pinler_test_utils::{call_in, two_workspaces};
use serde_json::{Map, Value, json};

/// Where the old app kept the accounts of the operator, and the workspace they are for in the recordings.
const OPERATORS_ACCOUNTS: &str = "PINLER_GOOGLE_CONNECTIONS";
const TEAM: &str = "sample";

const OLD: [&str; 4] = [
    include_str!("../../../../../tests/golden/extensions/fixture-google-transport.json"),
    include_str!("../../../../../tests/golden/extensions/missing-answers.json"),
    include_str!("../../../../../tests/golden/extensions/old-google-properties.json"),
    include_str!("../../../../../tests/golden/extensions/old-suppliers.json"),
];

/// The runs of the old app. An account of the operator is given as the host gives it: the fields of the workspace.
pub(crate) fn old_runs(google: Google) -> Vec<OldCall> {
    let calls = old_calls(&OLD, google.stored_id()).into_iter();
    calls.map(with_its_account).collect()
}

fn with_its_account(mut old: OldCall) -> OldCall {
    if old.credentials.is_none() {
        let accounts = old.settings[OPERATORS_ACCOUNTS].as_str();
        let accounts = accounts.expect("the accounts of the operator");
        let mut accounts: BTreeMap<String, Map<String, Value>> =
            serde_json::from_str(accounts).expect("an account for each workspace");
        old.credentials = accounts.remove(TEAM);
    }
    old
}

pub(crate) type Fields = BTreeMap<String, String>;

pub(crate) fn fields(values: &Value) -> Fields {
    serde_json::from_value(values.clone()).expect("the fields of an account")
}

/// An account with a sign-in that lasts, for `example.com`.
pub(crate) fn account(google: Google) -> Fields {
    let property = match google {
        Google::SearchConsole => ("siteUrl", "sc-domain:example.com"),
        Google::Analytics => ("propertyId", "4242"),
    };
    let mut account = fields(&json!({
        "domain": "example.com",
        "clientId": "made-up-client",
        "clientSecret": "made-up-secret",
        "refreshToken": "made-up-refresh",
    }));
    account.insert(property.0.to_owned(), property.1.to_owned());
    account
}

/// The same with a token for the next hour alone.
pub(crate) fn short_account(google: Google) -> Fields {
    let mut account = account(google);
    for field in ["clientId", "clientSecret", "refreshToken"] {
        account.remove(field);
    }
    account.insert("accessToken".to_owned(), "made-up-token".to_owned());
    account
}

pub(crate) fn provider(
    google: Google,
    account: &Fields,
    supplier: &Arc<Recorded>,
) -> Arc<dyn ResearchProvider> {
    let built = provider_with(&google, account, &Map::new(), Arc::clone(supplier) as _);
    built.expect("the supplier is built")
}

pub(crate) fn call() -> Call {
    let [workspace, _] = two_workspaces();
    call_in(&workspace)
}

pub(crate) const fn operation(google: Google) -> &'static str {
    match google {
        Google::SearchConsole => "performance",
        Google::Analytics => "traffic",
    }
}

pub(crate) fn request(google: Google, input: &Value) -> RunRequest {
    RunRequest {
        operation: operation(google).to_owned(),
        input: input.as_object().expect("the values of a form").clone(),
        project: Project {
            domain: "example.com".to_owned(),
            market: "GB".to_owned(),
            language: "en".to_owned(),
        },
    }
}

pub(crate) fn week() -> Value {
    json!({ "startDate": "2026-01-01", "endDate": "2026-01-07" })
}

/// Runs a week of a supplier with an account beside these answers.
pub(crate) async fn run(
    google: Google,
    account: &Fields,
    supplier: &Arc<Recorded>,
) -> Answer<RunResult> {
    let provider = provider(google, account, supplier);
    provider.run(&call(), request(google, &week())).await
}

/// Gives these answers one after the other. Google is asked with a body, except where it is [`without_body`].
pub(crate) fn answers(answers: &[Value]) -> Arc<Recorded> {
    let exchanges = answers.iter().enumerate().map(|(at, answer)| {
        let mut answer = answer.clone();
        let method = answer
            .as_object_mut()
            .and_then(|answer| answer.remove("method"));
        json!({
            "name": format!("answer {at}"),
            "request": { "method": method.unwrap_or_else(|| json!("POST")), "url": "https://*" },
            "answer": answer,
            "times": 1,
        })
    });
    let file = json!({ "exchanges": exchanges.collect::<Vec<_>>() });
    Arc::new(Recorded::from_files(&[&file.to_string()]))
}

/// The answer to a question for a list, which has no body.
pub(crate) fn without_body(mut answer: Value) -> Value {
    answer["method"] = json!("GET");
    answer
}

/// The answer that gives a token.
pub(crate) fn token() -> Value {
    json!({ "status": 200, "json": { "access_token": "made-up-token" } })
}

/// `count` rows of a report, the first one with this number.
pub(crate) fn rows(google: Google, first: u64, count: u64) -> Vec<Value> {
    let numbers = first..first + count;
    let row = |number: u64| match google {
        Google::SearchConsole => json!({
            "keys": [format!("question {number}"), format!("https://example.com/page-{number}")],
            "clicks": number,
        }),
        Google::Analytics => json!({
            "dimensionValues": [{ "value": format!("/page-{number}") }],
            "metricValues": [{ "value": number.to_string() }, { "value": "1" }],
        }),
    };
    numbers.map(row).collect()
}

/// An answer with these rows.
pub(crate) fn page(rows: &[Value]) -> Value {
    json!({ "status": 200, "json": { "rows": rows } })
}
