// SPDX-License-Identifier: Apache-2.0
//! A run of a described tool, call by call: the call, the credentials, the answer, the next page, the waiting and the cost.
#![allow(clippy::unwrap_used, reason = "a test stops at a file it cannot read")]

mod common;

use std::collections::BTreeMap;

use ever_pinler_catalog_api::{Amount, Catalog, Cost, Currency, FailureKind, Money, Place, Rates};
use ever_pinler_tool_template::{
    Body, CallError, Credentials, Failure, Outcome, Payload, PreparedTool, Received, Work,
};
use serde_json::{Map, Value, json};

use common::catalog;

fn prepared(catalog: &Catalog, id: &str) -> PreparedTool {
    let tool = &catalog.tools[id];
    let provider = catalog.provider_of(tool).unwrap();
    PreparedTool::read(provider, tool, catalog.job_of(tool).as_deref()).unwrap()
}

fn map(value: Value) -> Map<String, Value> {
    let Value::Object(members) = value else {
        return Map::new();
    };
    members
}

fn answer(status: u16, body: &Value) -> Received {
    Received {
        status,
        headers: Vec::new(),
        body: Payload::Text(body.to_string()),
    }
}

fn credits(amount: f64, usd: f64) -> Cost {
    Cost {
        usd: Some(usd),
        amounts: vec![Amount {
            amount,
            unit: "credit".to_owned(),
        }],
        own: Vec::new(),
    }
}

fn email_find() -> (PreparedTool, Value) {
    let tool = prepared(&catalog("made-up"), "alpha.email-find");
    let scope = tool.scope(
        &map(json!({ "domain": "example.com", "fullName": "Jane Roe" })),
        &Map::new(),
    );
    (tool, scope)
}

#[test]
fn the_key_goes_where_the_service_wants_it_and_nowhere_else() {
    let (tool, scope) = email_find();
    let mut call = tool.call(&scope, &Place::First).unwrap();
    let key = "made-up-key-4321";
    tool.sign(&mut call, &Credentials::default().with("key", key))
        .unwrap();
    assert!(
        call.headers
            .contains(&("X-Api-Key".to_owned(), key.to_owned()))
    );
    assert!(!call.url.as_str().contains(key));
    assert!(!format!("{call:?}").contains(key));
    let credentials = Credentials::default().with("key", key);
    assert!(!format!("{credentials:?}").contains(key));
}

#[test]
fn a_login_goes_as_basic_access() {
    let catalog = catalog("made-up");
    let tool = prepared(&catalog, "beta.company-search");
    let open = map(json!({ "region": "eu", "login": "jane" }));
    let scope = tool.scope(&map(json!({ "trade": "bakery" })), &open);
    let mut call = tool.call(&scope, &Place::First).unwrap();
    let credentials = Credentials::default()
        .with("login", "jane")
        .with("password", "made-up");
    tool.sign(&mut call, &credentials).unwrap();
    let basic = (
        "Authorization".to_owned(),
        "Basic amFuZTptYWRlLXVw".to_owned(),
    );
    assert!(call.headers.contains(&basic), "{:?}", call.headers);
}

#[test]
fn an_open_field_cannot_move_the_call_to_another_host() {
    let catalog = catalog("made-up");
    let tool = prepared(&catalog, "beta.company-search");
    for region in ["evil.test/x", "evil.test#", "eu.evil.test?"] {
        let scope = tool.scope(&Map::new(), &map(json!({ "region": region })));
        let refused = tool.call(&scope, &Place::First);
        assert!(
            matches!(
                refused,
                Err(CallError::Outside(_) | CallError::NotAddress(_))
            ),
            "{region}: {refused:?}"
        );
    }
    let scope = tool.scope(&Map::new(), &map(json!({ "region": "us" })));
    assert_eq!(
        tool.call(&scope, &Place::First).unwrap().url.as_str(),
        "https://us.beta.test/api/companies/search"
    );
}

#[test]
fn a_value_in_a_path_stays_one_segment() {
    let tool = prepared(&catalog("made-up"), "alpha.email-find");
    let scope = tool.scope(&map(json!({ "domain": "../../admin?x=1" })), &Map::new());
    let call = tool.call(&scope, &Place::First).unwrap();
    assert_eq!(
        call.url.as_str(),
        "https://api.alpha.test/v2/email/..%2F..%2Fadmin%3Fx%3D1"
    );
    let scope = tool.scope(&map(json!({ "domain": ".." })), &Map::new());
    assert!(tool.call(&scope, &Place::First).is_err());
}

#[test]
fn an_answer_with_a_result_gives_the_normal_answer_and_its_price() {
    let (tool, scope) = email_find();
    let received = answer(
        200,
        &json!({ "data": { "email": "jane.roe@example.com", "score": 87 } }),
    );
    let reading = tool.reading(&scope, &Place::First, &received);
    let Outcome::Found(found) = reading.outcome else {
        panic!("{:?}", reading.outcome);
    };
    assert_eq!(
        found.job,
        Some(json!({ "email": "jane.roe@example.com", "confidence": 0.87 }))
    );
    assert_eq!(reading.cost, credits(1.0, 0.02));
    assert_eq!(tool.most(&scope), credits(1.0, 0.02));
}

#[test]
fn nothing_found_costs_nothing_and_is_no_failure() {
    let (tool, scope) = email_find();
    let reading = tool.reading(
        &scope,
        &Place::First,
        &answer(200, &json!({ "data": { "email": null } })),
    );
    assert_eq!(reading.outcome, Outcome::Nothing);
    assert_eq!(reading.cost, credits(0.0, 0.0));
}

#[test]
fn the_usual_statuses_say_what_went_wrong() {
    let (tool, scope) = email_find();
    let cases = [
        (401, FailureKind::KeyRefused),
        (403, FailureKind::KeyRefused),
        (402, FailureKind::OutOfCredit),
        (429, FailureKind::TooManyRequests),
        (422, FailureKind::InputRefused),
        (404, FailureKind::InputRefused),
        (425, FailureKind::TooManyRequests),
        (503, FailureKind::Busy),
        (529, FailureKind::Busy),
        (500, FailureKind::Failed),
    ];
    for (status, kind) in cases {
        let reading = tool.reading(
            &scope,
            &Place::First,
            &answer(status, &json!({ "message": "No." })),
        );
        let expected = Outcome::Failed(Failure {
            kind,
            status,
            message: Some("No.".to_owned()),
            wait: None,
        });
        assert_eq!(reading.outcome, expected, "{status}");
        assert_eq!(reading.cost, credits(0.0, 0.0), "{status}");
    }
}

#[test]
fn too_many_requests_says_how_long_to_wait() {
    let (tool, scope) = email_find();
    let mut received = answer(429, &json!({}));
    received
        .headers
        .push(("Retry-After".to_owned(), "7".to_owned()));
    let Outcome::Failed(failure) = tool.reading(&scope, &Place::First, &received).outcome else {
        panic!("no failure");
    };
    assert_eq!(
        (failure.kind, failure.wait),
        (FailureKind::TooManyRequests, Some(7))
    );
}

#[test]
fn a_rule_of_the_service_reads_a_failure_behind_a_good_status() {
    let (tool, scope) = email_find();
    let body = json!({ "status": "error", "code": "no_credits", "message": "Your  plan\nhas no credits left." });
    let Outcome::Failed(failure) = tool
        .reading(&scope, &Place::First, &answer(200, &body))
        .outcome
    else {
        panic!("no failure");
    };
    assert_eq!(failure.kind, FailureKind::OutOfCredit);
    assert_eq!(
        failure.message.as_deref(),
        Some("Your plan has no credits left.")
    );
}

#[test]
fn an_answer_that_is_no_json_is_broken() {
    let (tool, scope) = email_find();
    let received = Received {
        status: 200,
        headers: Vec::new(),
        body: Payload::Text("<html>Sign in</html>".to_owned()),
    };
    let outcome = tool.reading(&scope, &Place::First, &received).outcome;
    assert!(matches!(outcome, Outcome::Broken(_)), "{outcome:?}");
}

#[test]
fn pages_follow_each_other_until_the_service_has_no_more() {
    let catalog = catalog("made-up");
    let tool = prepared(&catalog, "beta.company-search");
    let scope = tool.scope(
        &map(json!({ "trade": "bakery", "limit": 2 })),
        &map(json!({ "region": "eu" })),
    );
    let first = tool.call(&scope, &Place::First).unwrap();
    assert_eq!(
        first.body,
        Body::Json(json!({ "filter": { "industry": "bakery" }, "size": 2 }))
    );
    let rows = json!([{ "legal_name": "Roe Bakery" }, { "legal_name": "Doe Bakery" }]);
    let more = answer(
        200,
        &json!({ "meta": { "total": 3, "more": true }, "results": rows }),
    );
    let reading = tool.reading(&scope, &Place::First, &more);
    let Outcome::Found(found) = reading.outcome else {
        panic!("{:?}", reading.outcome);
    };
    assert_eq!(found.next, Some(Place::Number(2)));
    assert_eq!(found.total, Some(json!(3)));
    assert_eq!(reading.cost, credits(1.0, 0.002));
    let second = tool.call(&scope, &Place::Number(2)).unwrap();
    assert_eq!(
        second.body,
        Body::Json(json!({ "filter": { "industry": "bakery" }, "size": 2, "page": 2 }))
    );
    let last = answer(
        200,
        &json!({ "meta": { "total": 3, "more": false }, "results": [{ "legal_name": "Example GmbH" }] }),
    );
    let Outcome::Found(found) = tool.reading(&scope, &Place::Number(2), &last).outcome else {
        panic!("no result");
    };
    assert_eq!(found.next, None);
    let empty = answer(
        200,
        &json!({ "meta": { "total": 0, "more": true }, "results": [] }),
    );
    assert_eq!(
        tool.reading(&scope, &Place::First, &empty).outcome,
        Outcome::Nothing
    );
}

#[test]
fn the_most_a_list_can_cost_is_known_before_the_run() {
    let catalog = catalog("made-up");
    let tool = prepared(&catalog, "beta.company-search");
    let scope = tool.scope(
        &map(json!({ "trade": "bakery" })),
        &map(json!({ "region": "eu" })),
    );
    assert_eq!(tool.most(&scope), credits(25.0, 0.05));
}

#[test]
fn a_price_by_the_row_is_unknown_while_nothing_says_how_many_rows_there_can_be() {
    let catalog = catalog("made-up");
    let mut tool = catalog.tools["beta.company-search"].clone();
    let provider = catalog.provider_of(&tool).unwrap();
    let job = catalog.job_of(&catalog.tools["beta.company-search"]);
    for most in [None, Some("input.pages".to_owned())] {
        tool.price.0[0].most = most;
        let prepared = PreparedTool::read(provider, &tool, job.as_deref()).unwrap();
        let input = map(json!({ "trade": "bakery" }));
        let scope = prepared.scope(&input, &map(json!({ "region": "eu" })));
        assert_eq!(prepared.most(&scope).usd, None, "one row would be a guess");
    }
}

#[test]
fn a_price_in_euros_is_in_dollars_only_at_the_rate_of_the_day() {
    let catalog = catalog("made-up");
    let mut tool = catalog.tools["beta.company-search"].clone();
    tool.price.0[0].usd = None;
    tool.price.0[0].eur = Some(0.5);
    let provider = catalog.provider_of(&tool).unwrap();
    let prepared = PreparedTool::read(provider, &tool, catalog.job_of(&tool).as_deref()).unwrap();
    let scope = prepared.scope(
        &map(json!({ "trade": "bakery" })),
        &map(json!({ "region": "eu" })),
    );
    let euros = vec![Money {
        amount: 25.0,
        currency: Currency::Eur,
    }];
    let unknown = prepared.most(&scope);
    assert_eq!(
        (unknown.usd, &unknown.own),
        (None, &euros),
        "no rate, no dollars"
    );
    let rates = Rates {
        day: None,
        usd: BTreeMap::from([(Currency::Eur, 1.25)]),
    };
    let known = prepared.at_rates(rates).most(&scope);
    assert_eq!((known.usd, &known.own), (Some(31.25), &euros));
}

#[test]
fn long_work_is_started_asked_about_and_fetched() {
    let catalog = catalog("made-up");
    let tool = prepared(&catalog, "gamma.list-build");
    assert!(tool.waits());
    let scope = tool.scope(&map(json!({ "trade": "bakery" })), &Map::new());
    let id = tool
        .started(&answer(202, &json!({ "list": { "id": "list 1" } })))
        .unwrap();
    assert_eq!(id, "list 1");
    let poll = tool.poll(&scope, &id).unwrap();
    assert_eq!(poll.url.as_str(), "https://gamma.test/lists/list%201");
    assert_eq!(
        tool.progress(&answer(200, &json!({ "state": "running" }))),
        Ok(Work::Going)
    );
    assert_eq!(
        tool.progress(&answer(200, &json!({ "state": "failed" }))),
        Ok(Work::Failed)
    );
    assert_eq!(
        tool.progress(&answer(200, &json!({ "state": "ready" }))),
        Ok(Work::Done)
    );
    let result = tool.result(&scope, &id).unwrap().unwrap();
    assert_eq!(
        result.url.as_str(),
        "https://gamma.test/lists/list%201/rows.csv"
    );
    let table = Received {
        status: 200,
        headers: Vec::new(),
        body: Payload::Text("Name;Domain\nRoe Bakery;roe.example.com\n".to_owned()),
    };
    let Outcome::Found(found) = tool.reading(&scope, &Place::First, &table).outcome else {
        panic!("no result");
    };
    assert_eq!(
        found.job,
        Some(json!([{ "name": "Roe Bakery", "domain": "roe.example.com" }]))
    );
    let refused = tool.started(&answer(401, &json!({ "message": "Who are you?" })));
    assert!(matches!(
        refused.map_err(|outcome| *outcome),
        Err(Outcome::Failed(_))
    ));
}

#[test]
fn a_tool_that_does_a_job_answers_only_with_what_the_job_needs() {
    let catalog = catalog("made-up");
    let tool = prepared(&catalog, "beta.company-search");
    let scope = tool.scope(&Map::new(), &map(json!({ "region": "eu" })));
    let rows =
        json!({ "meta": { "more": false }, "results": [{ "website": "no-name.example.com" }] });
    assert_eq!(
        tool.reading(&scope, &Place::First, &answer(200, &rows))
            .outcome,
        Outcome::Nothing
    );
}
