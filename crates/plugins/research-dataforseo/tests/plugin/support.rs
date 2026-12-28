// SPDX-License-Identifier: Apache-2.0
//! The plugin beside a supplier that answers from a recording. No call leaves the test.

use std::collections::BTreeMap;
use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::contract::Call;
use ever_pinler_core::secret::Secret;
use ever_pinler_plugin_api::host::{Credentials, HostHandle, HostHandleBuilder};
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_plugin_research_dataforseo::{DataForSeo, LOGIN_FIELD, PASSWORD_FIELD};
use ever_pinler_research_provider_api::ResearchProvider;
use ever_pinler_test_utils::{TEST_NOW, call_in, two_workspaces};
use serde_json::{Value, json};

pub(crate) const LOGIN: &str = "made-up-login";
pub(crate) const PASSWORD: &str = "made-up-password";

pub(crate) fn call() -> Call {
    let [workspace, _] = two_workspaces();
    call_in(&workspace)
}

/// The handle of the whole installation with a complete account.
pub(crate) fn host(supplier: &Arc<Recorded>) -> HostHandleBuilder {
    let account = [(LOGIN_FIELD, LOGIN), (PASSWORD_FIELD, PASSWORD)];
    let account = account.map(|(name, value)| (name.to_owned(), Secret::new(value)));
    HostHandle::builder(DataForSeo.manifest().id, Arc::new(FixedClock::at(TEST_NOW)))
        .credentials(Credentials::new(BTreeMap::from(account)))
        .outbound(Arc::clone(supplier) as _)
}

/// The provider as the host builds it.
pub(crate) fn provider(host: HostHandle) -> Arc<dyn ResearchProvider> {
    DataForSeo.configured(&host).expect("a complete account");
    let mut registrar = Registrar::default();
    DataForSeo.register(&mut registrar);
    let registrations = registrar.into_registrations();
    let built = (registrations[0].factory)(host).expect("the supplier is built");
    let built = built.get::<dyn ResearchProvider>();
    built.expect("a research supplier")
}

/// The header an account is sent in.
pub(crate) fn authorization() -> String {
    format!("Basic {}", STANDARD.encode(format!("{LOGIN}:{PASSWORD}")))
}

/// Every call of the old function `name` in a recording, with the test it stands in.
pub(crate) fn calls_of(recording: &str, name: &str) -> Vec<(String, Value)> {
    let file: Value = serde_json::from_str(recording).expect("a recording");
    let tests = file["tests"].as_array().expect("the tests").iter();
    let calls = tests.flat_map(|test| {
        let calls = test["calls"].as_array().expect("the calls").iter();
        let of_function = calls.filter(|call| call["fn"] == name);
        of_function.map(|call| (test["name"].to_string(), call.clone()))
    });
    calls.collect()
}

/// The exchanges of one recorded call. Each answers once, in its turn, and only to the headers and body it recorded.
pub(crate) fn supplier_of(call: &Value) -> Arc<Recorded> {
    let exchanges = call["exchanges"].as_array().expect("the exchanges").iter();
    let exchanges = exchanges.enumerate().map(|(at, exchange)| {
        let recorded = &exchange["request"];
        let mut headers = recorded["headers"].clone();
        headers["authorization"] = json!(authorization());
        let answer = if exchange.get("failure").is_some() {
            json!({ "reason": "connection_closed" })
        } else {
            exchange["answer"].clone()
        };
        json!({
            "name": format!("request {at}"),
            "request": {
                "method": recorded["method"],
                "url": recorded["url"],
                "headers": headers,
                "body": recorded["body"]["json"],
            },
            "answer": answer,
            "times": 1,
        })
    });
    let file = json!({ "exchanges": exchanges.collect::<Vec<_>>() });
    Arc::new(Recorded::from_files(&[&file.to_string()]))
}

/// Checks that the supplier was asked exactly what the recording holds: the same requests in the same order, each with
/// the whole body and nothing more.
pub(crate) fn assert_asked_as(call: &Value, supplier: &Recorded, test: &str) {
    let recorded = call["exchanges"].as_array().expect("the exchanges").iter();
    let recorded: Vec<Value> = recorded
        .map(|one| one["request"]["body"]["json"].clone())
        .collect();
    let asked = supplier.asked();
    let asked = asked
        .iter()
        .map(|one| serde_json::from_slice(&one.body.0).expect("a JSON body"));
    assert_eq!(asked.collect::<Vec<Value>>(), recorded, "{test}");
}

/// A supplier that gives every request this answer.
pub(crate) fn answering(answer: &Value) -> Arc<Recorded> {
    let request = json!({ "method": "POST", "url": "https://api.dataforseo.com/*" });
    let exchange = json!({ "name": "every request", "request": request, "answer": answer });
    let file = json!({ "exchanges": [exchange] });
    Arc::new(Recorded::from_files(&[&file.to_string()]))
}
