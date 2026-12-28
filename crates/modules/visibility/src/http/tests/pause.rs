// SPDX-License-Identifier: Apache-2.0
//! The pause of a project: it keeps what it has and calls no supplier, whatever asks for one; when it resumes, what
//! waited goes on.

use axum::http::{Method, StatusCode};
use ever_pinler_core::id::SystemIds;
use ever_pinler_core::moment;
use ever_pinler_jobs::{JobError, JobHandler as _};
use ever_pinler_test_utils::{TEST_NOW, operator_of, two_workspaces};
use sea_orm::entity::prelude::*;
use serde_json::{Value, json};
use time::Duration;

use super::imports::StoredDays;
use super::sampling::{Answering, choice, job};
use super::{Server, server, server_with_engine, server_with_history, the_brand};
use crate::VisibilityModule;
use crate::importing::{IMPORT, ImportAnswers};
use crate::labelling::LabelPrompts;
use crate::reading::{READ, ReadAnswers};
use crate::research::SetupResearch;
use crate::store::pauses;
use crate::tables::kinds::{SkipReason, SlotState};
use crate::tables::setup::brand;

impl Server {
    /// Sends `pause` or `resume`, and gives since when the project is paused then.
    pub(super) async fn turn(&self, to: &str) -> Value {
        let path = format!("/{to}");
        let (status, view) = self.send(&self.owner, Method::POST, &path, None).await;
        assert_eq!(status, StatusCode::OK, "{view}");
        view["pausedAt"].clone()
    }

    pub(super) async fn read_status(&self) -> Value {
        let (status, read) = self.send(&self.owner, Method::GET, "/status", None).await;
        assert_eq!(status, StatusCode::OK, "{read}");
        read
    }

    /// One turn of the import, as its job runs it. True: the job waits for its next turn.
    pub(super) async fn import_goes_on(&self, import: Uuid) -> bool {
        let cx = self.host.context(&VisibilityModule);
        match ImportAnswers.run(&cx, &job(IMPORT, import)).await {
            Ok(()) => false,
            Err(JobError::NotNow { .. }) => true,
            Err(error) => panic!("a turn of the import failed: {error}"),
        }
    }
}

#[tokio::test]
async fn a_paused_project_calls_no_supplier() {
    let engine = Answering::new(false);
    let server = server_with_engine(engine.clone()).await;
    server.brand_company(the_brand()).await;
    server.judged_by_its_model().await;
    server.drafted_by("made-up-model-1").await;
    let engines = [
        choice("test-model", 3, true),
        choice("test-search", 3, true),
    ];
    server.choose(&engines).await;
    assert!(
        server.plan_turn().await,
        "the plan comes back for its next turn"
    );
    let model = server.engine_id("test-model").await;
    let ahead = server.slots_of(model).await;
    assert!(ahead.len() >= 3, "{ahead:?}");

    let since = json!(moment::text(TEST_NOW).unwrap_or_default());
    assert_eq!(server.turn("pause").await, since);
    assert_eq!(server.read_status().await["pausedAt"], since);
    assert!(
        server.slots_of(model).await.is_empty(),
        "the samples ahead are taken back"
    );
    for slot in &ahead {
        let asked = server.sample(slot.id).await;
        asked.expect("a job that comes anyway finds nothing to ask");
    }
    server.choose(&engines).await;
    assert!(
        !server.plan_turn().await,
        "a paused project is not planned, also when its engines are saved again"
    );
    assert!(
        server.slots_of(model).await.is_empty(),
        "nothing is planned"
    );

    let run = format!("/prompts/{}/run", server.setup.prompt);
    let translations = format!("/prompts/{}/translations", server.setup.prompt);
    let refused = [
        (Method::GET, run.as_str(), None),
        (
            Method::POST,
            run.as_str(),
            Some(json!({ "priceMicros": 1_000_000 })),
        ),
        (
            Method::POST,
            "/setup",
            Some(json!({ "model": "ever.model.fake" })),
        ),
        (
            Method::POST,
            "/prompts/suggestions",
            Some(json!({ "from": "site" })),
        ),
        (
            Method::POST,
            translations.as_str(),
            Some(json!({ "languages": ["de"] })),
        ),
    ];
    for (method, path, body) in refused {
        let (status, answer) = server.send(&server.owner, method.clone(), path, body).await;
        assert_eq!(
            (status, answer["code"].as_str()),
            (StatusCode::CONFLICT, Some("project_paused")),
            "{method} {path}: {answer}"
        );
    }

    let lines = json!({ "lines": "Which salon apps take deposits?" });
    let (status, pasted) = server
        .send(&server.owner, Method::POST, "/prompts/paste", Some(lines))
        .await;
    assert_eq!(status, StatusCode::OK, "prompts are still saved: {pasted}");
    let waiting = server.rebuilds().await.len();
    assert!(waiting > 0, "the stored answer waits for its reading");
    let cx = server.host.context(&VisibilityModule);
    let reading = ReadAnswers.run(&cx, &job(READ, server.project)).await;
    reading.expect("the reading rests");
    let labels = job(
        ever_pinler_core::name::JobKind::from_static("label-prompts"),
        server.project,
    );
    let labelling = LabelPrompts.run(&cx, &labels).await;
    labelling.expect("the labelling rests");
    assert_eq!(server.rebuilds().await.len(), waiting, "its answers wait");

    assert!(engine.asked().is_empty(), "no engine was asked");
    assert!(server.model.asked().is_empty(), "no model was asked");
}

#[tokio::test]
async fn a_slot_a_worker_holds_already_ends_skipped_as_paused() {
    let engine = Answering::new(true);
    let server = server_with_engine(engine.clone()).await;
    server
        .choose(&[
            choice("test-model", 3, true),
            choice("test-search", 3, true),
        ])
        .await;
    assert!(server.plan_turn().await, "the plan comes back");
    let tried = server
        .slots_of(server.engine_id("test-model").await)
        .await
        .remove(0);
    let held = server
        .slots_of(server.engine_id("test-search").await)
        .await
        .remove(0);
    let attempt = server.sample(tried.id).await;
    assert!(
        matches!(attempt, Err(JobError::NotNow { .. })),
        "the supplier is down, so the slot waits for its next attempt: {attempt:?}"
    );

    let txn = server.txn().await;
    pauses::pause(&txn, &SystemIds, server.project, TEST_NOW)
        .await
        .expect("paused under the worker");
    txn.commit().await.expect("committed");
    server.sample(held.id).await.expect("skipped");
    let skipped = (SlotState::Skipped, Some(SkipReason::Paused));
    let slot = server.slot(held.id).await;
    assert_eq!((slot.state, slot.reason), skipped);

    server.turn("pause").await;
    let slot = server.slot(tried.id).await;
    assert_eq!(
        (slot.state, slot.reason),
        skipped,
        "a slot between two attempts is not asked again"
    );
    assert_eq!(
        engine.asked().len(),
        1,
        "only the question before the pause"
    );
}

#[tokio::test]
async fn a_slow_answer_waits_through_the_pause_and_is_collected_after_it() {
    let engine = Answering::new(false);
    let server = server_with_engine(engine.clone()).await;
    server.choose(&[choice("test-search", 3, true)]).await;
    assert!(server.plan_turn().await, "the plan comes back");
    let slow = server
        .slots_of(server.engine_id("test-search").await)
        .await
        .remove(1)
        .id;
    server.sample(slow).await.expect("queued with the supplier");
    server.turn("pause").await;
    server.host.clock().advance(Duration::hours(2));
    for _ in 0..3 {
        server.collect(slow).await.expect("nothing is collected");
    }
    assert_eq!(server.slot(slow).await.state, SlotState::Running);

    assert_eq!(server.turn("resume").await, Value::Null);
    assert!(server.plan_turn().await, "the plan is back");
    assert_eq!(
        server.slot(slow).await.state,
        SlotState::Running,
        "a slow question within its day is not lost"
    );
    let not_yet = server.collect(slow).await;
    assert!(
        matches!(not_yet, Err(JobError::NotNow { .. })),
        "the supplier is asked for the first time now: {not_yet:?}"
    );
    server.collect(slow).await.expect("collected");
    assert_eq!(server.slot(slow).await.state, SlotState::Answered);
}

#[tokio::test]
async fn an_import_and_a_research_wait_for_the_project_to_resume() {
    let server = server_with_history(StoredDays::new()).await;
    let import = server.start_import().await;
    let body = json!({ "model": "ever.model.fake" });
    let (status, queued) = server
        .send(&server.owner, Method::POST, "/setup", Some(body))
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{queued}");
    server.turn("pause").await;

    assert!(
        !server.import_goes_on(import).await,
        "the source is not read"
    );
    let (_, listed) = server
        .send(&server.owner, Method::GET, "/imports", None)
        .await;
    let row = &listed["imports"][0];
    assert_eq!(
        (&row["imported"], &row["readAt"], &row["failure"]),
        (&json!(0), &Value::Null, &Value::Null)
    );
    let cx = server.host.context(&VisibilityModule);
    let jobs = server.host.jobs();
    let research = jobs
        .iter()
        .find(|job| job.kind.as_str() == "setup-research");
    let ended = SetupResearch
        .run(&cx, research.expect("the queued research"))
        .await;
    ended.expect("the research ended");
    let (_, run) = server
        .send(&server.owner, Method::GET, "/setup", None)
        .await;
    assert_eq!(run["state"], "failed", "{run}");
    assert!(server.model.asked().is_empty(), "no model was asked");

    server.turn("resume").await;
    for kind in [
        "plan-samples",
        "read-answers",
        "label-prompts",
        "import-answers",
    ] {
        assert!(!server.queued(kind).is_empty(), "{kind} goes on");
    }
    assert!(server.import_goes_on(import).await, "the source is read");
    let (_, listed) = server
        .send(&server.owner, Method::GET, "/imports", None)
        .await;
    assert!(
        listed["imports"][0]["imported"].as_i64() > Some(0),
        "{listed}"
    );
}

#[tokio::test]
async fn a_project_is_paused_once_without_a_brand_and_only_by_its_workspace() {
    let server = server().await;
    let txn = server.txn().await;
    let gone = brand::Entity::delete_many().exec(txn.conn()).await;
    gone.expect("no brand");
    txn.commit().await.expect("committed");

    let first = server.turn("pause").await;
    server.host.clock().advance(Duration::hours(1));
    assert_eq!(
        server.turn("pause").await,
        first,
        "a second pause keeps the time of the first"
    );
    server.brand_company(the_brand()).await;
    let (_, brand) = server
        .send(&server.owner, Method::GET, "/brand", None)
        .await;
    assert_eq!(brand["paused"], true);

    let stranger = operator_of(&two_workspaces()[1]);
    for path in ["/pause", "/resume"] {
        let (status, _) = server.send(&stranger, Method::POST, path, None).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
    }
    assert_eq!(server.turn("resume").await, Value::Null);
    assert_eq!(server.turn("resume").await, Value::Null, "resumed already");
    assert_eq!(server.read_status().await["pausedAt"], Value::Null);
}
