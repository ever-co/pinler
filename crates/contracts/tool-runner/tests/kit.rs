// SPDX-License-Identifier: Apache-2.0
//! The suite passes a sound runner and fails each runner that breaks one of its rules.
#![allow(clippy::unwrap_used, reason = "a test stops at a file it cannot read")]

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use ever_pinler_catalog_api::{Cost, Place, Rates, read_provider, read_tool};
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_tool_runner_api::testing::conformance::{self, Bench, Case, Expected};
use ever_pinler_tool_runner_api::{
    BUSY, Found, KEY_REFUSED, Keys, Outcome, PollRequest, Priced, RunAnswer, RunRequest, ToolRunner,
};
use serde_json::{Map, Value, json};

const KEY: &str = "made-up-key-4321";

/// The one rule a runner breaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fault {
    None,
    PriceChanges,
    RetriesARun,
    ShowsTheKey,
    KeepsRawUnasked,
    RefusedKeyIsPermanent,
    AsksAgainAtOnce,
    OwnCode,
    WrongResult,
}

struct Sample {
    fault: Fault,
    prices: AtomicU64,
}

fn domain(request: &RunRequest) -> &str {
    request
        .input
        .get("domain")
        .and_then(Value::as_str)
        .unwrap_or_default()
}

fn found(job: Value, raw: Option<Value>) -> RunAnswer {
    RunAnswer {
        outcome: Outcome::Found(Found {
            job: Some(job),
            rows: None,
            total: None,
            next: None,
            raw,
        }),
        cost: Cost::free(),
        calls: 1,
    }
}

#[async_trait]
impl ToolRunner for Sample {
    async fn price(&self, _: &Call, _: RunRequest) -> Answer<Priced> {
        let priced = self.prices.fetch_add(1, Ordering::SeqCst);
        let waits = self.fault == Fault::PriceChanges && priced % 2 == 1;
        Ok(Priced {
            most: Cost::free(),
            waits,
            longest_seconds: 30,
        })
    }

    async fn run(&self, _: &Call, request: RunRequest) -> Answer<RunAnswer> {
        let raw = (request.keep_raw || self.fault == Fault::KeepsRawUnasked)
            .then(|| json!({ "data": { "email": "jane.roe@example.com" } }));
        match domain(&request) {
            "example.com" if self.fault == Fault::WrongResult => {
                Ok(found(json!({ "email": "john.doe@example.com" }), raw))
            }
            "example.com" => Ok(found(json!({ "email": "jane.roe@example.com" }), raw)),
            "slow.example.com" => Ok(RunAnswer {
                outcome: Outcome::Working {
                    work: "work 1".to_owned(),
                    pause_seconds: u64::from(self.fault != Fault::AsksAgainAtOnce) * 5,
                },
                cost: Cost::free(),
                calls: 1,
            }),
            "refused.example.com" => {
                let log = if self.fault == Fault::ShowsTheKey {
                    format!("the service refused the key {KEY}")
                } else {
                    "the service refused the key".to_owned()
                };
                if self.fault == Fault::RefusedKeyIsPermanent {
                    return Err(CallError::permanent("key_refused", log));
                }
                let code = if self.fault == Fault::OwnCode {
                    "wrong_key"
                } else {
                    "key_refused"
                };
                Err(CallError::halt(code, log))
            }
            "busy.example.com" if self.fault == Fault::RetriesARun => {
                Err(CallError::retry("busy", "the service said 503"))
            }
            "busy.example.com" => Err(CallError::permanent("busy", "the service said 503")),
            _ => Ok(RunAnswer {
                outcome: Outcome::Nothing,
                cost: Cost::free(),
                calls: 1,
            }),
        }
    }

    async fn poll(&self, _: &Call, request: PollRequest) -> Answer<RunAnswer> {
        let is_known = request.work == "work 1";
        let answer = json!({ "email": "jane.roe@example.com" });
        Ok(if is_known {
            found(answer, None)
        } else {
            found(json!({}), None)
        })
    }
}

struct SampleBench(Fault);

fn request(domain: &str) -> RunRequest {
    let provider = include_str!("../../catalog/tests/files/made-up/providers/alpha/provider.yaml");
    let tool =
        include_str!("../../catalog/tests/files/made-up/providers/alpha/tools/email-find.yaml");
    let mut input = Map::new();
    input.insert("domain".to_owned(), domain.into());
    input.insert("fullName".to_owned(), "Jane Roe".into());
    RunRequest {
        provider: read_provider("providers/alpha/provider.yaml", provider).unwrap(),
        tool: read_tool("providers/alpha/tools/email-find.yaml", tool).unwrap(),
        job: None,
        input,
        open: Map::new(),
        keys: Keys::default(),
        place: Place::First,
        keep_raw: false,
        rates: Rates::default(),
    }
}

#[async_trait]
impl Bench for SampleBench {
    fn runner(&self) -> Arc<dyn ToolRunner> {
        Arc::new(Sample {
            fault: self.0,
            prices: AtomicU64::new(0),
        })
    }

    fn cases(&self) -> Vec<Case> {
        let jane = json!({ "email": "jane.roe@example.com" });
        let mut with_raw = request("example.com");
        with_raw.keep_raw = true;
        vec![
            Case::new(
                "found",
                request("example.com"),
                Expected::Found(Some(jane.clone())),
            ),
            Case::new(
                "found, raw kept",
                with_raw,
                Expected::Found(Some(jane.clone())),
            ),
            Case::new("nobody", request("nobody.example.com"), Expected::Nothing),
            Case::new(
                "key refused",
                request("refused.example.com"),
                Expected::Fails(KEY_REFUSED),
            ),
            Case::new("busy", request("busy.example.com"), Expected::Fails(BUSY)),
            Case::new("long work", request("slow.example.com"), Expected::Working)
                .then(Expected::Found(Some(jane))),
        ]
    }

    fn secrets(&self) -> Vec<String> {
        vec![KEY.to_owned()]
    }
}

async fn passes(fault: Fault) -> bool {
    let checked = tokio::spawn(async move { conformance::runner(&SampleBench(fault)).await });
    checked.await.is_ok()
}

#[tokio::test]
async fn a_sound_runner_passes() {
    assert!(passes(Fault::None).await);
}

#[tokio::test]
async fn each_broken_rule_fails_the_suite() {
    let faults = [
        Fault::PriceChanges,
        Fault::RetriesARun,
        Fault::ShowsTheKey,
        Fault::KeepsRawUnasked,
        Fault::RefusedKeyIsPermanent,
        Fault::AsksAgainAtOnce,
        Fault::OwnCode,
        Fault::WrongResult,
    ];
    for fault in faults {
        assert!(!passes(fault).await, "{fault:?} passed");
    }
}
