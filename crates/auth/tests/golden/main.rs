// SPDX-License-Identifier: Apache-2.0
//! The whole guard against what the old one answered to the same request (`tests/golden/auth/guard.json`): every kind of
//! caller on every kind of route, with the order of the checks and each sentence.
#![expect(
    clippy::expect_used,
    unreachable_pub,
    reason = "a test stops at the first thing that is not as it set it up"
)]

mod agree;
mod isolation;
mod links;
mod routes;
mod world;

use std::collections::BTreeSet;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{HeaderValue, Request};
use ever_pinler_golden_cases::{Cases, GoldenError, check};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::runtime::Runtime;
use tower::ServiceExt as _;

use crate::world::{SERVERS, World};

const FILE: &str = "auth/guard";
const GUARD: &str = include_str!("../../../../tests/golden/auth/guard.json");

/// The codes the old answers did not have. Old clients read the sentence, so a code beside it changes nothing for them.
const NEW_CODES: [&str; 7] = [
    "credential_required",
    "key_not_allowed",
    "viewer_read_only",
    "owner_required",
    "not_a_member",
    "workspace_malformed",
    "sign_in_unavailable",
];

/// Where the new server answers otherwise on purpose: a store of keys that fails says so, as the one of sessions always
/// did, and nobody reads that the server broke.
const KEY_STORE_FAILS: [&str; 2] = [
    "an integration key while the store fails",
    "a value shaped like an integration key while the store fails",
];

#[derive(Deserialize)]
struct GuardCase {
    name: String,
    server: String,
    route: String,
    method: String,
    headers: Vec<(String, String)>,
}

/// One running server of the golden file and what its requests may name.
struct Server {
    world: World,
    router: Router,
}

struct Servers(Vec<(&'static str, Server)>);

impl Servers {
    fn start() -> Self {
        let start = |name: &'static str| {
            let world = World::of(name);
            let router = routes::behind(&world.guard());
            (name, Server { world, router })
        };
        Self(SERVERS.into_iter().map(start).collect())
    }

    fn named(&self, name: &str) -> &Server {
        let found = self.0.iter().find(|(one, _)| *one == name);
        &found.expect("a server of the file").1
    }
}

impl Server {
    /// The answer in the form the old one was written down in.
    async fn answer(&self, case: &GuardCase) -> Value {
        let mut request = Request::builder()
            .method(case.method.as_str())
            .uri(format!("/{}", case.route));
        for (name, value) in &case.headers {
            let value = HeaderValue::from_bytes(self.world.filled(value).as_bytes());
            request = request.header(name, value.expect("a header"));
        }
        let request = request.body(Body::empty()).expect("a request");
        let answer = self.router.clone().oneshot(request).await;
        let answer = answer.expect("a router always answers");
        let status = answer.status().as_u16();
        let put = answer.extensions().get::<routes::Put>().cloned();
        if let Some(routes::Put(principal)) = put {
            let put = self.world.put(principal.as_ref(), &case.route);
            return json!({ "status": status, "body": null, "put": put });
        }
        let body = to_bytes(answer.into_body(), 4096).await.expect("a body");
        let problem: Value = serde_json::from_slice(&body).expect("a problem");
        json!({ "status": status, "body": old_body(&problem), "put": null })
    }
}

/// The body as the old server wrote it: with the words of the status, and without the codes it did not have.
fn old_body(problem: &Value) -> Value {
    let status = problem["status"].as_u64().expect("a status");
    let code = problem["code"].as_str().expect("a code");
    let message = &problem["message"];
    if !NEW_CODES.contains(&code) {
        return json!({ "code": code, "message": message });
    }
    let words = match status {
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        503 => "Service Unavailable",
        _ => "another status",
    };
    json!({ "message": message, "error": words, "statusCode": status })
}

#[test]
fn every_request_gets_the_answer_of_the_old_guard() -> Result<(), GoldenError> {
    let runtime = Runtime::new().expect("a runtime");
    let servers = Servers::start();
    let cases = Cases {
        file: FILE,
        text: GUARD,
    };
    check(cases, |(case,): (GuardCase,)| {
        let server = servers.named(&case.server);
        let answer = runtime.block_on(server.answer(&case));
        if !KEY_STORE_FAILS.contains(&case.name.as_str()) {
            return answer;
        }
        let failure = json!({
            "message": "The sign-in service is unavailable.",
            "error": "Service Unavailable",
            "statusCode": 503,
        });
        assert_eq!(answer["body"], failure, "{}", case.name);
        json!({
            "status": 500,
            "body": { "statusCode": 500, "message": "Internal server error" },
            "put": null,
        })
    })
}

#[test]
fn the_file_still_holds_every_case_that_changed_and_every_server() {
    let file: Value = serde_json::from_str(GUARD).expect("the file");
    let cases = file["cases"].as_array().expect("cases");
    assert_eq!(cases.len(), 187);
    let texts = |name: &str| {
        let found = cases.iter().map(|case| &case["input"][0][name]);
        let found = found.map(|text| text.as_str().expect("a text"));
        found.collect::<BTreeSet<&str>>()
    };
    let names = texts("name");
    assert!(KEY_STORE_FAILS.iter().all(|name| names.contains(name)));
    assert_eq!(texts("server"), BTreeSet::from(SERVERS));
}
