// SPDX-License-Identifier: Apache-2.0
//! The slow mode: the scheduled samples of a route that has one go through it and are collected later, for up to a
//! day; the first answer of a new pair and every run now go fast.

use axum::http::StatusCode;
use ever_pinler_answer_engine_api::Mode;
use ever_pinler_jobs::JobError;
use time::Duration;
use uuid::Uuid;

use super::sampling::{Answering, choice};
use super::server_with_engine;
use crate::tables::kinds::{Mode as SlotMode, SlotState};

#[tokio::test]
async fn scheduled_slots_go_slow_and_first_answers_and_run_now_go_fast() {
    let engine = Answering::new(false);
    let server = server_with_engine(engine.clone()).await;
    let engines = [
        choice("test-search", 3, true),
        choice("test-model", 3, true),
    ];
    server.choose(&engines).await;
    assert!(
        server.plan_turn().await,
        "the plan comes back for its next turn"
    );
    let search = server.slots_of(server.engine_id("test-search").await).await;
    let model = server.slots_of(server.engine_id("test-model").await).await;
    assert!(search.len() >= 3, "{search:?}");
    assert_eq!(
        search[0].mode,
        SlotMode::Fast,
        "the first answer of a new pair goes fast"
    );
    assert!(
        search[1..].iter().all(|one| one.mode == SlotMode::Slow),
        "the scheduled samples of a route with a slow mode go slow"
    );
    assert!(
        model.iter().all(|one| one.mode == SlotMode::Fast),
        "a route without a slow mode stays fast"
    );

    server.sample(search[0].id).await.expect("asked");
    server.sample(model[0].id).await.expect("asked");
    let scheduled = search[1].id;
    server.sample(scheduled).await.expect("queued");
    let waiting = server.slot(scheduled).await;
    assert_eq!(
        (
            waiting.state,
            waiting.ticket.as_deref(),
            waiting.price_estimate
        ),
        (SlotState::Running, Some("test-search-3"), Some(8_000)),
        "the slow question waits with its ticket, at the slow price"
    );
    assert!(
        server.queued("collect-answer").contains(&scheduled),
        "its answer is collected later"
    );
    let not_yet = server.collect(scheduled).await;
    assert!(
        matches!(not_yet, Err(JobError::NotNow { .. })),
        "{not_yet:?}"
    );
    assert_eq!(server.slot(scheduled).await.state, SlotState::Running);
    server.collect(scheduled).await.expect("collected");
    let answered = server.slot(scheduled).await;
    assert_eq!(
        (
            answered.state,
            answered.price_estimate,
            answered.answer_id.is_some()
        ),
        (SlotState::Answered, Some(8_000), true)
    );

    let (_, price) = server.price().await;
    let total = price["totalMicros"].as_u64().unwrap_or_default();
    let (status, run) = server.run(total).await;
    assert_eq!(status, StatusCode::CREATED, "{run}");
    let added = run["slots"].as_array().cloned().unwrap_or_default();
    assert_eq!(added.len(), 2, "{run}");
    for one in &added {
        assert_eq!(one["mode"], "fast", "a run now goes fast");
        let id: Uuid = one["id"]
            .as_str()
            .and_then(|id| id.parse().ok())
            .expect("a slot");
        server.sample(id).await.expect("asked");
    }

    let questions: Vec<(String, Mode)> = engine
        .asked()
        .into_iter()
        .map(|question| (question.engine, question.mode))
        .collect();
    let first_then_slow = [
        ("test-search".to_owned(), Mode::Fast),
        ("test-model".to_owned(), Mode::Fast),
        ("test-search".to_owned(), Mode::Slow),
    ];
    assert_eq!(questions[..3], first_then_slow, "{questions:?}");
    assert!(
        questions[3..].iter().all(|(_, mode)| *mode == Mode::Fast),
        "the run now asked fast: {questions:?}"
    );
}

#[tokio::test]
async fn a_slow_answer_that_does_not_come_within_a_day_fails() {
    let server = server_with_engine(Answering::new(false)).await;
    server.choose(&[choice("test-search", 3, true)]).await;
    assert!(
        server.plan_turn().await,
        "the plan comes back for its next turn"
    );
    let search = server.slots_of(server.engine_id("test-search").await).await;
    let scheduled = search[1].id;
    server.sample(scheduled).await.expect("queued");
    server.host.clock().advance(Duration::hours(25));
    let late = server.collect(scheduled).await;
    assert!(matches!(late, Err(JobError::Permanent(_))), "{late:?}");
    let failed = server.slot(scheduled).await;
    assert_eq!((failed.state, failed.answer_id), (SlotState::Failed, None));
}
