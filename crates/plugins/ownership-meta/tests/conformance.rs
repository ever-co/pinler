// SPDX-License-Identifier: Apache-2.0
//! The proof by a tag beside made-up sites, and against what the old product answered.
#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::contract::Failure;
use ever_pinler_golden_cases::cases;
use ever_pinler_ownership_proof_api::testing::conformance::{self, Bench, HOST, State, token};
use ever_pinler_ownership_proof_api::{Claim, Marker, OwnershipProof, Proof, ProofToken};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::outbound::Redirects;
use ever_pinler_plugin_api::plugin::{Plugin as _, Registrar, registration_problems};
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_plugin_ownership_meta::OwnershipMeta;
use ever_pinler_test_utils::TEST_NOW;
use serde_json::{Value, json};

const HOME: &str = "https://slotwise.example/";

/// The proof as the host builds it. None: without a way out of the server.
fn built(outbound: Option<Arc<Recorded>>) -> Arc<dyn OwnershipProof> {
    let clock = Arc::new(FixedClock::at(TEST_NOW));
    let mut host = HostHandle::builder(OwnershipMeta.manifest().id, clock);
    if let Some(outbound) = outbound {
        host = host.outbound(outbound);
    }
    let mut registrar = Registrar::default();
    OwnershipMeta.register(&mut registrar);
    let registration = registrar.into_registrations().remove(0);
    let proof = (registration.factory)(host.build()).expect("a proof");
    proof.get::<dyn OwnershipProof>().expect("a proof")
}

/// A site whose pages answer this, by address.
fn site(pages: &[(&str, Value)]) -> Arc<Recorded> {
    let exchange = |(address, answer): &(&str, Value)| json!({ "name": address, "request": { "url": address }, "answer": answer });
    let exchanges: Vec<Value> = pages.iter().map(exchange).collect();
    let file = json!({ "exchanges": exchanges }).to_string();
    Arc::new(Recorded::from_files(&[&file]))
}

fn page_of(marker: &str) -> Value {
    let text = format!("<html><head><title>Slotwise</title>{marker}</head></html>");
    json!({ "text": text })
}

fn tag(token: &ProofToken) -> String {
    format!("<meta name=\"pinler-site-verification\" content=\"{token}\">")
}

/// What the check says is missing.
fn missing(found: Proof) -> String {
    let Proof::Missing { why } = found else {
        panic!("it is not found missing: {found:?}");
    };
    why
}

/// What kept the check from looking.
fn not_looked(found: Proof) -> String {
    let Proof::NotLooked { why } = found else {
        panic!("it was looked at: {found:?}");
    };
    why
}

struct MetaBench;

#[async_trait]
impl Bench for MetaBench {
    async fn proof(&self, state: State) -> Arc<dyn OwnershipProof> {
        let answer = match state {
            State::Silent => json!({ "reason": "timed_out" }),
            State::Bare => page_of(""),
            State::Marked(token) => {
                let asked = built(None).instructions(&conformance::call(), token).await;
                let Marker::Tag { html } = asked.expect("a marker") else {
                    panic!("it asks for something that is no tag");
                };
                page_of(&html)
            }
        };
        built(Some(site(&[(HOME, answer)])))
    }
}

#[tokio::test]
async fn it_keeps_the_rules_of_a_proof() {
    conformance::proof(&MetaBench).await;
}

/// The reason our client gives where the old reader threw this.
fn reason_of(thrown: &Value) -> &'static str {
    let code = thrown["code"]
        .as_str()
        .or_else(|| thrown["cause"]["code"].as_str());
    match (code, thrown["name"].as_str(), thrown["message"].as_str()) {
        (Some("ENOTFOUND" | "EAI_NONAME" | "ENODATA"), ..) => "name_not_found",
        (Some("EAI_AGAIN"), ..) => "name_not_resolved",
        (Some("ECONNREFUSED"), ..) => "connection_refused",
        (Some("ECONNRESET"), ..) => "connection_closed",
        (_, Some("TimeoutError"), _) => "timed_out",
        (.., Some(text)) if text.starts_with("The site must resolve") => "address_not_public",
        (.., Some(text)) if text.starts_with("Page exceeds") => "too_large",
        _ => "other",
    }
}

fn answer_of(old: &Value) -> Value {
    let thrown = &old["throws"];
    if thrown.is_object() {
        return json!({ "reason": reason_of(thrown) });
    }
    let mut answer =
        json!({ "status": old["status"], "text": old["body"].as_str().unwrap_or_default() });
    if let Some(location) = old.get("location") {
        answer["headers"] = json!({ "location": location });
    }
    answer
}

#[tokio::test]
async fn a_page_proves_what_it_proved_before() {
    let recorded = cases!("projects/ownership-proof");
    let recorded: Value = serde_json::from_str(recorded.text).expect("recorded cases");
    let recorded = recorded["cases"].as_array().expect("cases");
    // Where a record had proved the site, no page was read.
    let read = recorded
        .iter()
        .filter(|case| case["output"]["answer"]["method"] != "dns");
    let mut compared = 0;
    for case in read {
        let pages = case["input"][2]["pages"].as_object().expect("pages");
        // The recording read whatever address it was led to. The product behind it refused another site, and so do we:
        // `a_page_of_another_site_proves_nothing`.
        if pages.keys().any(|address| !address.contains(HOST)) {
            continue;
        }
        let pages: Vec<(&str, Value)> = pages
            .iter()
            .map(|(address, old)| (address.as_str(), answer_of(old)))
            .collect();
        let site = site(&pages);
        let token = case["input"][1].as_str().expect("a token");
        let token = ProofToken::new(token).expect("a token");
        let found = conformance::check(&built(Some(site.clone())), token).await;
        let old = &case["output"]["answer"];
        if old["method"] == "meta" {
            assert_eq!(found, Proof::Proven, "{case}");
        } else {
            let problem = old["problems"][1].as_str().expect("a sentence");
            // The old product did not tell the two apart.
            let (Proof::Missing { why } | Proof::NotLooked { why }) = found else {
                panic!("proven, and it was not before: {case}");
            };
            assert_eq!(why, problem, "{case}");
        }
        let asked: Vec<String> = site.asked().iter().map(|one| one.url.to_string()).collect();
        let before = case["output"]["asked"].as_array().expect("addresses");
        let before = before.iter().filter_map(|one| one["page"].as_str());
        assert_eq!(asked, before.collect::<Vec<_>>());
        compared += 1;
    }
    assert!(compared > 35, "{compared}");
}

#[tokio::test]
async fn a_page_of_another_site_proves_nothing() {
    for elsewhere in [
        "https://elsewhere.example/",
        "https://notslotwise.example/",
        "https://slotwise.example.elsewhere.test/",
        "https://slotwise.example:8443/",
    ] {
        let leads = json!({ "status": 302, "headers": { "location": elsewhere } });
        // The page is there and holds the tag, and nobody reads it.
        let site = site(&[(HOME, leads), (elsewhere, page_of(&tag(&token(1))))]);
        let found = conformance::check(&built(Some(site.clone())), token(1)).await;
        assert_eq!(
            missing(found),
            "The crawl is limited to public pages on the project domain.",
            "{elsewhere}"
        );
        assert_eq!(site.asked().len(), 1, "{elsewhere}");
    }
}

#[tokio::test]
async fn an_address_with_a_name_or_without_an_end_is_not_read() {
    let long = format!("/{}", "a".repeat(2048));
    for (location, said) in [
        (
            "https://me:made-up@slotwise.example/",
            "Only HTTP and HTTPS URLs without credentials are supported.",
        ),
        (
            "ftp://slotwise.example/",
            "Only HTTP and HTTPS URLs without credentials are supported.",
        ),
        (
            long.as_str(),
            "The URL exceeds the 2048-character collection limit.",
        ),
    ] {
        let leads = json!({ "status": 301, "headers": { "location": location } });
        let found = conformance::check(&built(Some(site(&[(HOME, leads)]))), token(1)).await;
        assert_eq!(missing(found), said);
    }
}

#[tokio::test]
async fn a_page_nobody_could_read_is_not_a_page_without_the_tag() {
    let look = async |status: u16| {
        let page = json!({ "status": status, "text": tag(&token(1)) });
        let plugin = built(Some(site(&[(HOME, page)])));
        conformance::check(&plugin, token(1)).await
    };
    for status in [404, 410] {
        let why = missing(look(status).await);
        assert_eq!(why, format!("{HOME} answered {status}."));
    }
    for status in [201, 304, 401, 403, 429, 500, 503] {
        let why = not_looked(look(status).await);
        assert_eq!(why, format!("{HOME} answered {status}."));
    }
    let gone = site(&[(HOME, json!({ "reason": "name_not_found" }))]);
    let gone = conformance::check(&built(Some(gone)), token(1)).await;
    assert_eq!(missing(gone), format!("{HOME} has no address in DNS yet."));
    for reason in [
        "name_not_resolved",
        "connection_refused",
        "connection_closed",
        "timed_out",
        "certificate_expired",
        "address_not_public",
        "too_large",
    ] {
        let silent = site(&[(HOME, json!({ "reason": reason }))]);
        let found = conformance::check(&built(Some(silent)), token(1)).await;
        assert!(not_looked(found).ends_with('.'), "{reason}");
    }
    let in_circles = json!({ "status": 302, "headers": { "location": HOME } });
    let found = conformance::check(&built(Some(site(&[(HOME, in_circles)]))), token(1)).await;
    assert_eq!(
        not_looked(found),
        format!("{HOME} redirects more than 3 times.")
    );
}

#[tokio::test]
async fn the_page_is_asked_for_within_its_limits() {
    let site = site(&[(HOME, page_of(&tag(&token(1))))]);
    let proof = built(Some(site.clone()));
    assert_eq!(conformance::check(&proof, token(1)).await, Proof::Proven);
    // Four seconds are left of the caller's patience.
    let mut call = conformance::call();
    call.deadline = TEST_NOW + time::Duration::seconds(4);
    let host = HOST.to_owned();
    let token = token(1);
    let found = proof.check(&call, Claim { host, token }).await;
    assert_eq!(found, Ok(Proof::Proven));
    let asked = site.asked();
    let limits: Vec<_> = asked.iter().map(|one| one.options.timeout_ms).collect();
    assert_eq!(limits, [12_000, 4_000]);
    for request in asked {
        assert_eq!(request.options.max_bytes, 2_000_000);
        assert_eq!(request.options.redirects, Redirects::Return);
        assert!(request.options.web_ports_only);
        let accept = ("accept".to_owned(), "text/html".to_owned());
        assert_eq!(request.headers, [accept]);
    }
}

#[tokio::test]
async fn without_the_grant_it_stops_and_says_what_is_missing() {
    let claim = Claim {
        host: HOST.to_owned(),
        token: token(1),
    };
    let refused = built(None).check(&conformance::call(), claim).await;
    let refused = refused.expect_err("it was granted nothing");
    assert_eq!(refused.kind, Failure::Halt);
    assert!(refused.log.contains("net.http"), "{}", refused.log);
}

#[test]
fn the_manifest_is_sound_and_no_workspace_switches_it_off() {
    let manifest = OwnershipMeta.manifest();
    let problems = manifest.problems(&Version::new(0, 1, 0));
    assert_eq!(problems, Vec::<String>::new());
    assert_eq!(registration_problems(&OwnershipMeta), Vec::<String>::new());
    assert!(manifest.always_on);
}
