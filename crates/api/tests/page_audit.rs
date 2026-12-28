// SPDX-License-Identifier: Apache-2.0
//! The audit of pages together with the page rules of the build: on every page and every site of the old tests it finds
//! what the old audit found, row by row, with the same numbers in its last row.
//!
//! It lives here because only the composition root names a plugin and the rules it asks.
#![cfg(all(
    feature = "research-page-audit",
    feature = "rule-answer-structure",
    feature = "rule-structured-page"
))]
#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use ever_pinler_core::async_trait;
use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::contract::{
    Answer, AnyContract, Call, CallError, Contract, ContractRef, Failure, Nothing,
};
use ever_pinler_core::name::PartId;
use ever_pinler_page_rule_api::{
    Advice, Finding, Inspected, Inspection, PageRule, PageRuleList, PageRules, RuleFindings,
};
use ever_pinler_plugin_api::host::{Contracts, HostHandle};
use ever_pinler_plugin_api::outbound::{
    BodyReader, HttpRequest, HttpStream, Outbound, OutboundError, Reason,
};
use ever_pinler_plugin_api::plugin::Plugin as _;
use ever_pinler_plugin_research_page_audit::{AUDIT, AuditLimits, ResearchPageAudit, SiteAudit};
use ever_pinler_plugin_rule_answer_structure::AnswerStructure;
use ever_pinler_plugin_rule_structured_page::StructuredPage;
use ever_pinler_research_provider_api::{
    Observation, Observed, Priority, Project, ResearchProvider, RunRequest, RunResult, ServedPage,
    ServedRun,
};
use ever_pinler_test_utils::{TEST_NOW, call_in, two_workspaces};
use serde::Deserialize;
use serde_json::{Map, Value, json};

/// The rules of the build, and the one the old tests loaded beside them.
struct Rules;

impl Contracts for Rules {
    fn find(&self, contract: &ContractRef) -> Answer<AnyContract> {
        let log = format!("{contract} is filled by many");
        Err(CallError::halt("not_offered", log))
    }

    fn every(&self, contract: &ContractRef) -> Answer<Vec<(PartId, Answer<AnyContract>)>> {
        assert_eq!(*contract, <dyn PageRules as Contract>::CONTRACT);
        let rules: [Arc<dyn PageRules>; 3] = [
            Arc::new(AnswerStructure),
            Arc::new(StructuredPage),
            Arc::new(OfAPublisher),
        ];
        let named = |rule| {
            (
                PartId::from_static("example.rules"),
                Ok(AnyContract::new(rule)),
            )
        };
        Ok(rules.map(named).into())
    }
}

/// The rule of an operator in the old tests. A person has to choose it.
struct OfAPublisher;

#[async_trait]
impl PageRules for OfAPublisher {
    async fn rules(&self, _: &Call, _: Nothing) -> Answer<PageRuleList> {
        let rule = PageRule {
            id: "publisher-optional-rule".to_owned(),
            opt_in: true,
        };
        Ok(PageRuleList { rules: vec![rule] })
    }

    async fn inspect(&self, _: &Call, inspection: Inspection) -> Answer<Inspected> {
        let finding = Finding {
            observation: Observation {
                kind: "publisher-optional-rule".to_owned(),
                label: "Publisher".to_owned(),
                value: Some(Observed::Number(1.into())),
                url: None,
                details: None,
            },
            action: None::<Advice>,
        };
        let findings = |rule| RuleFindings {
            rule,
            findings: vec![finding.clone()],
        };
        Ok(Inspected {
            rules: inspection.rules.into_iter().map(findings).collect(),
        })
    }
}

/// The status, the headers and the body of a recorded answer.
type Recorded = (u16, Vec<(String, String)>, String);

/// One answer of a recorded site, and how long the site takes for it.
struct Played {
    url: String,
    answer: Result<Recorded, Reason>,
    /// Before the answer comes.
    silence: Duration,
    /// Between the body and its end.
    tail: Duration,
}

/// A recorded site. It is asked for what it was asked for before, in the same order.
struct Site(Mutex<VecDeque<Played>>);

struct Body {
    whole: Option<Vec<u8>>,
    tail: Duration,
}

#[async_trait]
impl BodyReader for Body {
    async fn next(&mut self) -> Result<Option<Vec<u8>>, OutboundError> {
        let piece = self.whole.take();
        if piece.is_none() {
            tokio::time::sleep(self.tail).await;
        }
        Ok(piece)
    }
}

#[async_trait]
impl Outbound for Site {
    async fn open(&self, request: HttpRequest) -> Result<HttpStream, OutboundError> {
        let next = self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front();
        let next = next.unwrap_or_else(|| panic!("nobody asked for {} before", request.url));
        assert_eq!(request.url.as_str(), next.url);
        tokio::time::sleep(next.silence).await;
        let refused = |reason| OutboundError::new(reason, "recorded");
        let (status, headers, body) = next.answer.map_err(refused)?;
        Ok(HttpStream {
            status,
            url: request.url,
            headers,
            body: Box::new(Body {
                whole: Some(body.into_bytes()),
                tail: next.tail,
            }),
        })
    }

    async fn text_records(&self, _: &str) -> Result<Vec<String>, OutboundError> {
        Ok(Vec::new())
    }
}

#[derive(Deserialize)]
struct OldTests {
    tests: Vec<OldTest>,
}

#[derive(Deserialize)]
struct OldTest {
    name: Value,
    calls: Vec<OldCall>,
}

#[derive(Deserialize)]
struct OldCall {
    #[serde(rename = "fn")]
    function: String,
    input: Vec<Value>,
    exchanges: Vec<Value>,
    output: Option<Value>,
    error: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OldLimits {
    duration_ms: u64,
    requests: u32,
    transfer_bytes: u64,
    evidence_bytes: usize,
    observations: usize,
    recommendations: usize,
}

impl From<OldLimits> for AuditLimits {
    fn from(old: OldLimits) -> Self {
        Self {
            time: Duration::from_millis(old.duration_ms),
            requests: old.requests,
            transfer_bytes: old.transfer_bytes,
            evidence_bytes: old.evidence_bytes,
            observations: old.observations,
            recommendations: old.recommendations,
            ..Self::default()
        }
    }
}

/// What the recorder kept of an answer. It kept no headers of pages a test served by itself, and they were all HTML.
fn played(exchange: &Value) -> Played {
    let url = exchange["request"]["url"].as_str().expect("an address");
    let answer = &exchange["answer"];
    let answer = match exchange["failure"].as_str() {
        Some("Sitemap exceeds the XML byte limit.") => Err(Reason::TooLarge),
        // The recorder kept no body of it. The old audit counted ten bytes.
        Some("The total transfer limit was reached.") => Ok((200, Vec::new(), "x".repeat(10))),
        Some(other) => panic!("a failure nobody knows: {other}"),
        None => {
            let headers: Map<String, Value> =
                serde_json::from_value(answer["headers"].clone()).expect("the headers");
            let written = |(name, value): (String, Value)| {
                (name, value.as_str().expect("a header").to_owned())
            };
            let status = answer["status"].as_u64().expect("a status");
            let status = u16::try_from(status).expect("a status");
            let text = answer["text"].as_str().expect("a body");
            Ok((
                status,
                headers.into_iter().map(written).collect(),
                text.to_owned(),
            ))
        }
    };
    Played {
        url: url.to_owned(),
        answer,
        silence: Duration::ZERO,
        tail: Duration::ZERO,
    }
}

fn audit_over(site: Vec<Played>, limits: AuditLimits) -> SiteAudit {
    let clock = Arc::new(FixedClock::at(TEST_NOW));
    let host = HostHandle::builder(ResearchPageAudit.manifest().id, clock)
        .outbound(Arc::new(Site(Mutex::new(site.into()))))
        .contracts(Arc::new(Rules))
        .build();
    SiteAudit::new(host).limits(limits)
}

fn call() -> Call {
    let [workspace, _] = two_workspaces();
    call_in(&workspace)
}

fn request(input: &Value, project: &Value) -> RunRequest {
    RunRequest {
        operation: AUDIT.to_owned(),
        input: serde_json::from_value(input.clone()).expect("the values of a form"),
        project: serde_json::from_value::<Project>(project.clone()).expect("a project"),
    }
}

/// A result as the old files keep one: how long it took is left open.
fn told(result: &RunResult) -> Value {
    let mut told = serde_json::to_value(result).expect("a result");
    let rows = told["observations"].as_array_mut().expect("the rows");
    for row in rows {
        if let Some(elapsed) = row.pointer_mut("/details/usage/elapsedMs") {
            assert!(elapsed.is_u64(), "{elapsed}");
            *elapsed = json!("<elapsedMs>");
        }
    }
    told
}

/// Plans and runs one recorded call, and holds it to what was recorded.
async fn check(name: &str, old: &OldCall, slow: impl Fn(&mut Vec<Played>)) {
    let [input, project] = match old.function.as_str() {
        "runProvider" => [&old.input[2], &old.input[3]],
        "pageAudit.run" => [&old.input[1], &old.input[2]],
        other => panic!("a call nobody knows: {other}"),
    };
    let limits = old.input.get(4).filter(|limits| limits.is_object());
    let limits = limits.map_or_else(AuditLimits::default, |limits| {
        let limits: OldLimits = serde_json::from_value(limits.clone()).expect("the limits");
        limits.into()
    });
    // Below some requests stands the one the old test sent on to a server of its own.
    let is_of_the_site = |exchange: &&Value| {
        let url = exchange["request"]["url"].as_str();
        url.is_some_and(|url| !url.starts_with("<origin:"))
    };
    let exchanges = old.exchanges.iter().filter(is_of_the_site);
    let mut site: Vec<Played> = exchanges.map(played).collect();
    slow(&mut site);
    let audit = audit_over(site, limits);
    let request = request(input, project);
    let planned = audit.plan(&call(), request.clone()).await;
    let ran = audit.run(&call(), request).await;
    match (&old.output, &old.error) {
        (Some(output), None) => {
            planned.unwrap_or_else(|error| panic!("{name}: {error:?}"));
            let result = ran.unwrap_or_else(|error| panic!("{name}: {error:?}"));
            assert_eq!(told(&result), *output, "{name}");
        }
        (None, Some(sentence)) => {
            let refused = planned.expect_err("a refusal");
            let person = refused.person.expect("a sentence for a person");
            assert!(sentence.contains(&person), "{name}: {person}");
            let failed = ran.expect_err("a refusal");
            assert_eq!([refused.kind, failed.kind], [Failure::Permanent; 2]);
            assert_eq!(failed.person, None, "{name}");
        }
        _ => panic!("{name}: neither an answer nor an error"),
    }
}

fn audits_of(file: &str) -> Vec<(String, OldCall)> {
    let old: OldTests = serde_json::from_str(file).expect("the old tests");
    let calls = old.tests.into_iter().flat_map(|test| {
        let name = test.name.to_string();
        test.calls.into_iter().map(move |call| (name.clone(), call))
    });
    let of_an_audit = |(_, call): &(String, OldCall)| {
        call.function == "pageAudit.run"
            || call.function == "runProvider" && call.input[0] == "page-audit"
    };
    calls.filter(of_an_audit).collect()
}

#[tokio::test]
async fn the_sites_of_the_old_tests_are_judged_as_before() {
    let files = [
        (
            include_str!("../../../tests/golden/extensions/old-sitemaps.json"),
            20,
        ),
        (
            include_str!("../../../tests/golden/extensions/old-structured-page.json"),
            11,
        ),
    ];
    for (file, least) in files {
        let audits = audits_of(file);
        assert!(audits.len() >= least, "{} audits", audits.len());
        for (name, old) in audits {
            check(&name, &old, |_| {}).await;
        }
    }
}

#[tokio::test(start_paused = true)]
async fn every_limit_ends_an_audit_where_it_ended_before() {
    let bounds = include_str!("../../../tests/golden/extensions/old-audit-bounds.json");
    let missing = include_str!("../../../tests/golden/extensions/missing-audit-limits.json");
    let audits: Vec<_> = audits_of(bounds)
        .into_iter()
        .chain(audits_of(missing))
        .collect();
    assert_eq!(audits.len(), 9);
    for (name, old) in audits {
        let limit = old
            .input
            .get(4)
            .and_then(|limits| limits["durationMs"].as_u64());
        let is_short = limit.is_some_and(|limit| limit < 1000);
        let runs_out = name.contains("duration limit");
        check(&name, &old, |site| {
            // The old test let its third page wait too long. The recording of the other one ran on a clock that was
            // over once the fifth answer had come.
            if is_short {
                site[2].silence = Duration::from_millis(1100);
            }
            if runs_out {
                site[4].tail = Duration::from_secs(91);
            }
        })
        .await;
    }
}

#[tokio::test]
async fn a_pasted_page_a_foreign_address_and_a_private_one_end_as_before() {
    let file = include_str!("../../../tests/golden/extensions/old-providers.json");
    let mut audits = audits_of(file);
    assert_eq!(audits.len(), 3);
    let (_, private) = audits.pop().expect("the private address");
    for (name, old) in audits {
        check(&name, &old, |_| {}).await;
    }

    let refused = Played {
        url: "https://127.0.0.1/robots.txt".to_owned(),
        answer: Err(Reason::AddressNotPublic),
        silence: Duration::ZERO,
        tail: Duration::ZERO,
    };
    let audit = audit_over(vec![refused], AuditLimits::default());
    let request = request(&private.input[2], &private.input[3]);
    let failed = audit.run(&call(), request).await.expect_err("no page");
    assert_eq!(Some(&failed.log), private.error.as_ref());
    assert_eq!(failed.kind, Failure::Permanent);
    let told = "The site could not be audited. The site must resolve exclusively to public internet addresses.";
    assert_eq!(failed.person.as_deref(), Some(told));
}

#[tokio::test]
async fn pages_a_caller_serves_are_judged_without_asking_anybody() {
    let file = include_str!("../../../tests/golden/extensions/old-served-pages.json");
    let old: OldTests = serde_json::from_str(file).expect("the old tests");
    let old = &old.tests[0].calls[0];
    let pages = old.exchanges.iter().map(|exchange| ServedPage {
        url: exchange["request"]["url"]
            .as_str()
            .expect("an address")
            .to_owned(),
        status: serde_json::from_value(exchange["answer"]["status"].clone()).expect("a status"),
        content_type: "text/html".to_owned(),
        body: exchange["answer"]["text"]
            .as_str()
            .expect("a body")
            .to_owned(),
    });
    let mut pages: Vec<ServedPage> = pages.collect();
    let audit = audit_over(Vec::new(), AuditLimits::default());
    let run = request(&old.input[0], &old.input[1]);
    // The page that is not found needs no page of its own.
    let missing = pages.pop().expect("three pages");
    assert_eq!((missing.status, missing.body.as_str()), (404, ""));
    let served = audit.run_served(&call(), ServedRun { run, pages }).await;
    let served = served.expect("the findings");
    assert_eq!(Some(&told(&served)), old.output.as_ref());
    let first = &served.recommendations[0];
    assert_eq!(first.priority, Some(Priority::Medium));
}

#[derive(Deserialize)]
struct Page {
    what: String,
    html: String,
    output: Value,
}

#[tokio::test]
async fn every_collected_page_is_judged_as_before() {
    let file = include_str!("../../../tests/golden/extensions/corpus-pages.json");
    let mut file: Value = serde_json::from_str(file).expect("the pages");
    let pages: Vec<Page> = serde_json::from_value(file["cases"].take()).expect("the pages");
    assert!(pages.len() >= 20, "{} pages", pages.len());
    let audit = audit_over(Vec::new(), AuditLimits::default());
    let project = json!({ "domain": "shop.example.test", "market": "US", "language": "en" });
    for page in pages {
        let input = json!({ "url": "https://shop.example.test/page", "html": page.html });
        let result = audit.run(&call(), request(&input, &project)).await;
        let result = result.unwrap_or_else(|error| panic!("{}: {error:?}", page.what));
        assert_eq!(told(&result), page.output, "{}", page.what);
    }
}
