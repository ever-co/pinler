// SPDX-License-Identifier: Apache-2.0
//! What an attempt without an answer counts in the month: nothing where nobody worked on the question, and its
//! whole price where nobody can say that it was not charged.

use std::sync::Arc;

use ever_pinler_answer_engine_api::AnswerEngine;
use ever_pinler_core::contract::Failure;
use ever_pinler_jobs::JobError;
use time::Duration;
use uuid::Uuid;

use super::deletion::Slowly;
use super::sampling::{Answering, choice};
use super::{Server, server_with_engine};
use crate::tables::kinds::SlotState;

/// What a question to `test-model` costs, in millionths of a US dollar.
const PRICE: u64 = 10_000;

/// A server with one engine, and its slots of the next day.
async fn planned(engine: Arc<dyn AnswerEngine>, samples: u32) -> (Server, Vec<Uuid>) {
    let server = server_with_engine(engine).await;
    server.choose(&[choice("test-model", samples, true)]).await;
    assert!(server.plan_turn().await, "the plan comes back");
    let slots = server.slots_of(server.engine_id("test-model").await).await;
    (server, slots.iter().map(|one| one.id).collect())
}

/// Asks a slot whose question gets no answer, and gives how long it waits for its next attempt; none once it failed.
async fn attempt(server: &Server, slot: Uuid) -> Option<Duration> {
    match server.sample(slot).await {
        Err(JobError::NotNow { wait, .. }) => Duration::try_from(wait).ok(),
        Err(JobError::Permanent(_)) => None,
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn a_question_that_was_turned_away_counts_nothing_until_it_is_answered() {
    let engine = Answering::new(true);
    let (server, slots) = planned(engine.clone(), 1).await;
    let (before, _) = server.counted().await;
    for _ in 0..2 {
        let wait = attempt(&server, slots[0]).await.expect("asked again");
        assert_eq!(server.counted().await.0, before, "while it waits");
        server.host.clock().advance(wait);
    }
    engine.fail_with(None);
    server.sample(slots[0]).await.expect("answered");
    assert_eq!(
        server.counted().await.0,
        before + PRICE,
        "three attempts, and only the last one cost something"
    );
}

#[tokio::test]
async fn a_slot_that_ends_with_every_question_turned_away_cost_nothing() {
    let (server, slots) = planned(Answering::new(true), 1).await;
    let (before, _) = server.counted().await;
    while let Some(wait) = attempt(&server, slots[0]).await {
        server.host.clock().advance(wait);
    }
    let ended = server.slot(slots[0]).await;
    assert_eq!(
        (ended.state, ended.price_estimate),
        (SlotState::Failed, Some(0))
    );
    assert_eq!(server.counted().await.0, before);

    let (server, slots) = planned(Answering::new(true), 1).await;
    let (before, _) = server.counted().await;
    attempt(&server, slots[0]).await.expect("asked again");
    server.host.clock().advance(Duration::hours(26));
    assert!(server.plan_turn().await, "the plan comes back");
    let ended = server.slot(slots[0]).await;
    assert_eq!(
        (ended.state, ended.price_estimate),
        (SlotState::Failed, Some(0)),
        "its cycle passed while it waited"
    );
    assert_eq!(server.counted().await.0, before);
}

#[tokio::test]
async fn a_question_that_failed_counts_its_price_unless_nobody_worked_on_it() {
    let engine = Answering::new(false);
    let (server, slots) = planned(engine.clone(), 3).await;
    for (slot, failure, cost, why) in [
        (
            slots[0],
            Failure::Permanent,
            PRICE,
            "nobody can say that it was not charged",
        ),
        (
            slots[1],
            Failure::Halt,
            0,
            "a key that is not valid makes no answer",
        ),
    ] {
        let (before, _) = server.counted().await;
        engine.fail_with(Some(failure));
        assert_eq!(attempt(&server, slot).await, None, "{why}");
        let ended = server.slot(slot).await;
        assert_eq!(ended.state, SlotState::Failed, "{why}");
        assert_eq!(server.counted().await.0, before + cost, "{why}");
    }
}

#[tokio::test]
async fn a_question_counts_from_the_moment_it_goes_out_also_when_its_worker_stops() {
    let engine = Slowly::new(Answering::new(false));
    let (server, slots) = planned(engine.clone(), 1).await;
    let (before, _) = server.counted().await;
    tokio::select! {
        ended = server.sample(slots[0]) => panic!("no answer comes: {ended:?}"),
        () = engine.asked.notified() => {}
    }
    assert_eq!(
        server.slot(slots[0]).await.state,
        SlotState::Running,
        "the worker stopped and left it so"
    );
    assert_eq!(server.counted().await.0, before + PRICE, "while it is out");

    server.host.clock().advance(Duration::minutes(11));
    assert!(server.plan_turn().await, "the plan comes back");
    assert_eq!(server.slot(slots[0]).await.state, SlotState::Failed);
    assert_eq!(
        server.counted().await.0,
        before + PRICE,
        "it is not asked twice, and it may have been charged"
    );
}
