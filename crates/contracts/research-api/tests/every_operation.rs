// SPDX-License-Identifier: Apache-2.0
//! A module that works with research needs the three contracts and their fakes only: it starts and records runs, reads
//! what was stored and reserves the calls of the month, without any module crate. This test is such a caller: it asks
//! every operation of `research.runs@1`, `research.data@1` and `usage.month@1` once through the trait, and then checks
//! that each fake was asked each operation its contract has.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::collections::BTreeSet;
use std::sync::Arc;

use ever_pinler_core::contract::{Call, Contract, Nothing};
use ever_pinler_core::span::Span;
use ever_pinler_research_api::testing::FakeResearch;
use ever_pinler_research_api::{
    FiguresAsked, ListAsked, NewestAsked, PreviousAsked, ProjectId, QuestionsAsked, RecordRun,
    Research, RunId, StartRun, TrackAsked,
};
use ever_pinler_research_data_api::testing::FakeResearchData;
use ever_pinler_research_data_api::{
    AnswerScope, AnswersAfterAsked, AuditDays, AuditEvidenceAsked, AuditHeadersAsked,
    AuditPageAsked, CitedPageAsked, CitedPagesAsked, ClassifiedAsked, CompletedRunsAsked,
    RankSpansAsked, ResearchData, RunAsked, RunOrder, SiteReadingsAsked,
};
use ever_pinler_test_utils::{CountedIds, FakeTransaction, call_in, two_workspaces};
use ever_pinler_usage_api::testing::FakeUsage;
use ever_pinler_usage_api::{Reserve, Usage};
use serde_json::{Map, Value, json};
use time::macros::datetime;

const PROJECT: ProjectId = ProjectId(CountedIds::nth(0xD001));
const RANK: RunId = RunId(CountedIds::nth(0xE010));
const AUDIT: RunId = RunId(CountedIds::nth(0xE004));
const ANSWERED: RunId = RunId(CountedIds::nth(0xE001));
const SERIES: &str = "1010101010101010101010101010101010101010101010101010101010101010";

fn object(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

/// The names a fake was asked, from the first word of each line it kept.
fn names(asked: &[String]) -> BTreeSet<String> {
    let first = asked.iter().filter_map(|line| line.split(' ').next());
    first.map(str::to_owned).collect()
}

/// The names of the operations of a contract.
fn operations<C: Contract + ?Sized>() -> BTreeSet<String> {
    let all = C::operations().into_iter();
    all.map(|one| one.name.as_str().to_owned()).collect()
}

/// Content reserves the calls of a run, starts it, and the alert reads it once it is recorded.
async fn runs(research: &dyn Research, usage: &dyn Usage) {
    let [acme, _] = two_workspaces();
    let call = call_in(&acme);
    let month = usage.month(&call, Nothing {}).await.expect("a month");
    assert_eq!(month.remaining, Some(3));
    let transaction = FakeTransaction::begin();
    let reserved = usage
        .reserve(&call, &transaction, Reserve { units: 1 })
        .await;
    assert!(reserved.expect("an answer"));
    let start = StartRun {
        project: PROJECT,
        provider: "made-up-serp".to_owned(),
        capability: "rank".to_owned(),
        input: object(json!({ "keyword": "salon booking app" })),
        key: Some("content-17".to_owned()),
    };
    let started = research.start(&call, start).await.expect("an answer");
    assert!(started.is_ok());
    let record = RecordRun {
        id: RunId(CountedIds::nth(0xF200)),
        project: PROJECT,
        capability: "outreach-reply".to_owned(),
        series_key: "thread:9".to_owned(),
        input: Map::new(),
        observations: Vec::new(),
        recommendations: Vec::new(),
        at: datetime!(2026-03-02 08:45 UTC),
        trigger: None,
    };
    let recorded = research.record(&call, &transaction, record).await;
    assert!(recorded.expect("an answer").is_ok());
    transaction.keep();

    let headers = research.runs(&call, vec![RANK]).await.expect("headers");
    assert_eq!(headers.len(), 1);
    let evidence = research.rank_evidence(&call, RANK).await;
    assert_eq!(evidence.expect("an answer").expect("evidence").ranks, 1);
    let previous = PreviousAsked {
        project: PROJECT,
        series: SERIES.to_owned(),
        before: headers[0].completed_at.expect("completed"),
    };
    let before = research.previous_completed(&call, previous).await;
    assert!(before.expect("an answer").expect("a project").is_some());
    let newest = NewestAsked {
        project: PROJECT,
        capability: "outreach-reply".to_owned(),
    };
    let newest = research.newest(&call, newest).await.expect("an answer");
    let newest = newest.expect("a project").expect("the record");
    assert_eq!(newest.id, RunId(CountedIds::nth(0xF200)));
}

/// Mentions read the routes of questions, pause the removed ones and track the others; the chat reads its lists.
async fn questions(research: &dyn Research) {
    let [acme, _] = two_workspaces();
    let call = call_in(&acme);
    let asked = QuestionsAsked {
        project: PROJECT,
        questions: vec!["best salon booking app".to_owned()],
    };
    let routes = research.question_routes(&call, asked.clone()).await;
    assert_eq!(routes.expect("an answer").expect("routes").len(), 1);
    let transaction = FakeTransaction::begin();
    let paused = research.pause(&call, &transaction, asked).await;
    assert_eq!(paused.expect("an answer"), Ok(1));
    let request =
        json!({ "prompt": "salon app with reminders", "brand": "Acme", "engine": "engine-a" });
    let track = TrackAsked {
        project: PROJECT,
        provider: "made-up-answers".to_owned(),
        requests: vec![object(request)],
        interval_minutes: 10080,
    };
    let plan = research.plan(&call, track.clone()).await;
    assert_eq!(plan.expect("an answer").expect("a plan").steps.len(), 1);
    let tracked = research.track(&call, &transaction, track).await;
    let tracked = tracked.expect("an answer").expect("an outcome");
    assert_eq!(tracked.tracked.len(), 1);
    transaction.keep();

    let figures = FiguresAsked {
        project: PROJECT,
        days: 30,
    };
    let figures = research.figures(&call, figures).await;
    assert!(figures.expect("an answer").is_ok());
    let list = ListAsked {
        project: PROJECT,
        limit: 5,
    };
    let runs = research.recent_runs(&call, list).await.expect("an answer");
    assert_ne!(runs.expect("runs").len(), 0);
    let actions = research.actions(&call, list).await.expect("an answer");
    assert_ne!(actions.expect("actions").len(), 0);
    let watches = research.watchlist(&call, list).await.expect("an answer");
    assert_ne!(watches.expect("watches").len(), 0);
    let briefs = research.briefs(&call, list).await.expect("an answer");
    assert_ne!(briefs.expect("briefs").len(), 0);
}

/// Mentions reads the pages behind the answers.
async fn cited_pages(data: &dyn ResearchData, call: &Call) {
    let pages = CitedPagesAsked {
        project: PROJECT,
        days: 90,
        owner: None,
        competitor_sites: Vec::new(),
        limit: 10,
        offset: 0,
        page_id: None,
    };
    let pages = data.cited_pages(call, pages).await.expect("an answer");
    let page_id = pages.expect("pages").pages[0].page_id.clone();
    let page = CitedPageAsked {
        project: PROJECT,
        page_id,
    };
    let page = data.cited_page(call, page).await.expect("an answer");
    assert!(page.expect("a project").is_some());
}

/// Reports, submissions and visibility read what was stored.
async fn stored(data: &dyn ResearchData) {
    let [acme, _] = two_workspaces();
    let call = call_in(&acme);
    let sites = data.cited_sites(&call, PROJECT).await.expect("an answer");
    assert_ne!(sites.expect("sites").len(), 0);
    let readings = SiteReadingsAsked {
        project: PROJECT,
        sites: vec!["partner.example.org".to_owned()],
        until: None,
        own_site: None,
    };
    let readings = data
        .site_readings(&call, readings)
        .await
        .expect("an answer");
    assert!(readings.is_ok());
    let scope = AnswerScope {
        project: PROJECT,
        domain: "acme.example.com".to_owned(),
    };
    let classified = ClassifiedAsked {
        scopes: vec![scope.clone()],
        buckets: None,
    };
    let classified = data.classified_answers(&call, classified).await;
    assert_ne!(classified.expect("answers").len(), 0);
    let counts = data.bucket_counts(&call, vec![scope]).await;
    assert_ne!(counts.expect("counts").len(), 0);
    cited_pages(data, &call).await;
    let completed = CompletedRunsAsked {
        project: PROJECT,
        capabilities: vec!["answers".to_owned()],
        order: RunOrder::Completion,
        limit: 10,
    };
    let completed = data.completed_runs(&call, completed).await;
    assert_ne!(completed.expect("an answer").expect("runs").len(), 0);
    let run = RunAsked {
        project: PROJECT,
        run: ANSWERED,
    };
    assert!(data.run(&call, run).await.expect("an answer").is_ok());
    let headers = AuditHeadersAsked {
        project: PROJECT,
        series: None,
        days: AuditDays::default(),
    };
    let headers = data.audit_headers(&call, headers).await;
    assert_ne!(headers.expect("an answer").expect("audits").len(), 0);
    let page = AuditPageAsked {
        project: PROJECT,
        days: AuditDays::default(),
        limit: 50,
        offset: 0,
    };
    assert!(
        data.audit_page(&call, page)
            .await
            .expect("an answer")
            .is_ok()
    );
    let evidence = AuditEvidenceAsked {
        project: PROJECT,
        runs: vec![AUDIT],
    };
    let evidence = data.audit_evidence(&call, evidence).await;
    assert_eq!(evidence.expect("an answer").expect("audits").len(), 1);
    let after = AnswersAfterAsked {
        project: PROJECT,
        cursor: None,
        limit: 200,
    };
    let after = data.answers_after(&call, after).await.expect("an answer");
    assert_ne!(after.expect("answers").answers.len(), 0);
    let (from, until) = (
        datetime!(2026-02-23 00:00 UTC),
        datetime!(2026-02-27 00:00 UTC),
    );
    let ranks = RankSpansAsked {
        projects: vec![PROJECT],
        spans: vec![Span::new(from, until)],
    };
    let ranks = data.rank_spans(&call, ranks).await;
    assert_ne!(ranks.expect("an answer").len(), 0);
}

#[tokio::test]
async fn a_caller_uses_every_operation_of_the_three_contracts() {
    let research = FakeResearch::sample();
    let data = FakeResearchData::sample();
    let usage = FakeUsage::sample().expect("the sample");
    let research_contract: Arc<dyn Research> = Arc::new(research.clone());
    let data_contract: Arc<dyn ResearchData> = Arc::new(data.clone());
    let usage_contract: Arc<dyn Usage> = Arc::new(usage.clone());

    runs(research_contract.as_ref(), usage_contract.as_ref()).await;
    questions(research_contract.as_ref()).await;
    stored(data_contract.as_ref()).await;

    assert_eq!(names(&research.asked()), operations::<dyn Research>());
    assert_eq!(names(&data.asked()), operations::<dyn ResearchData>());
    assert_eq!(names(&usage.asked()), operations::<dyn Usage>());
    assert_eq!(research.finished().len(), 1, "the record sent its event");
}
