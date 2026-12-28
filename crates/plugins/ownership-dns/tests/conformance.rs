// SPDX-License-Identifier: Apache-2.0
//! The proof by a record beside made-up name servers, and against what the old product answered.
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
use ever_pinler_plugin_api::plugin::{Plugin as _, Registrar, registration_problems};
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_plugin_ownership_dns::OwnershipDns;
use ever_pinler_test_utils::TEST_NOW;
use serde_json::{Value, json};

/// The proof as the host builds it. None: without a way out of the server.
fn built(outbound: Option<Recorded>) -> Arc<dyn OwnershipProof> {
    let clock = Arc::new(FixedClock::at(TEST_NOW));
    let mut host = HostHandle::builder(OwnershipDns.manifest().id, clock);
    if let Some(outbound) = outbound {
        host = host.outbound(Arc::new(outbound));
    }
    let mut registrar = Registrar::default();
    OwnershipDns.register(&mut registrar);
    let registration = registrar.into_registrations().remove(0);
    let proof = (registration.factory)(host.build()).expect("a proof");
    proof.get::<dyn OwnershipProof>().expect("a proof")
}

/// The proof beside name servers that say this about [`HOST`].
fn beside(records: &Value) -> Arc<dyn OwnershipProof> {
    let file = json!({ "dns": { HOST: records } }).to_string();
    built(Some(Recorded::from_files(&[&file])))
}

struct DnsBench;

#[async_trait]
impl Bench for DnsBench {
    async fn proof(&self, state: State) -> Arc<dyn OwnershipProof> {
        let State::Marked(token) = state else {
            let records = if state == State::Silent {
                json!({ "reason": "name_not_resolved" })
            } else {
                json!(["v=spf1 -all"])
            };
            return beside(&records);
        };
        let marker = beside(&json!([]))
            .instructions(&conformance::call(), token)
            .await;
        let Marker::Record { value } = marker.expect("a marker") else {
            panic!("it asks for something that is no record");
        };
        beside(&json!(["v=spf1 -all", value]))
    }
}

#[tokio::test]
async fn it_keeps_the_rules_of_a_proof() {
    conformance::proof(&DnsBench).await;
}

/// What the old name servers of a recorded case said, in the words of ours.
fn records_of(old: &Value) -> Value {
    if let Some(records) = old.as_array() {
        let whole = |parts: &Value| {
            let parts = parts.as_array().expect("parts").iter();
            parts.filter_map(Value::as_str).collect::<String>()
        };
        return records.iter().map(whole).collect();
    }
    let reason = match old["throws"]["code"].as_str() {
        Some("ENODATA" | "ENOTFOUND") => "name_not_found",
        _ => "name_not_resolved",
    };
    json!({ "reason": reason })
}

#[tokio::test]
async fn the_records_prove_what_they_proved_before() {
    let recorded = cases!("projects/ownership-proof");
    let recorded: Value = serde_json::from_str(recorded.text).expect("recorded cases");
    let recorded = recorded["cases"].as_array().expect("cases");
    assert!(recorded.len() > 40, "{}", recorded.len());
    for case in recorded {
        let [host, token] = [&case["input"][0], &case["input"][1]].map(|text| {
            let text = text.as_str();
            text.expect("a text").to_owned()
        });
        assert_eq!(host, HOST);
        let proof = beside(&records_of(&case["input"][2]["txt"]));
        let token = ProofToken::new(token).expect("a token");
        let found = conformance::check(&proof, token).await;
        let old = &case["output"]["answer"];
        if old["method"] == "dns" {
            assert_eq!(found, Proof::Proven, "{case}");
            continue;
        }
        // The old product had one sentence for a record that is not there and for name servers that did not answer.
        let was_silent = records_of(&case["input"][2]["txt"])["reason"] == "name_not_resolved";
        let why = match found {
            Proof::Missing { why } if !was_silent => why,
            Proof::NotLooked { why } if was_silent => why,
            other => panic!("{other:?} for {case}"),
        };
        // It kept no sentence of the record once the page proved it.
        if let Some(sentence) = old["problems"][0].as_str() {
            assert_eq!(why, sentence);
        }
    }
}

#[tokio::test]
async fn the_record_of_another_name_proves_nothing() {
    let own = format!("pinler-site-verification={}", token(1));
    let file = json!({ "dns": {
        "example": [own],
        "www.slotwise.example": [own],
        HOST: [format!("{own} and more"), format!(" {own}")],
    } });
    let proof = built(Some(Recorded::from_files(&[&file.to_string()])));
    let found = conformance::check(&proof, token(1)).await;
    assert!(matches!(found, Proof::Missing { .. }), "{found:?}");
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
    let manifest = OwnershipDns.manifest();
    let problems = manifest.problems(&Version::new(0, 1, 0));
    assert_eq!(problems, Vec::<String>::new());
    assert_eq!(registration_problems(&OwnershipDns), Vec::<String>::new());
    assert!(manifest.always_on);
}
