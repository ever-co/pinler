// SPDX-License-Identifier: Apache-2.0
//! A schedule that heals itself: a job that was lost is queued again, a slot whose worker stopped is not left running,
//! a slot that never started within its grace is late, and a failing route backs off and reads red at once.

use axum::http::{Method, StatusCode};
use ever_pinler_core::clock::Clock;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_jobs::JobError;
use serde_json::Value;
use time::Duration;
use uuid::Uuid;

use super::sampling::{Answering, choice};
use super::{Server, server_with_engine};
use crate::VisibilityModule;
use crate::sampling::withdraw;
use crate::store::slots;
use crate::tables::kinds::SlotState;

impl Server {
    /// Loses the job of a slot, as a queue that dropped it would.
    async fn lose_job(&self, slot: Uuid) {
        let cx = self.host.context(&VisibilityModule);
        let txn = cx.txn(&TenantScope::of(&self.owner)).await;
        let txn = txn.expect("a transaction");
        withdraw(&cx, &txn, slot).await.expect("withdrawn");
        txn.commit().await.expect("committed");
    }

    /// Starts a slot, as a worker that stops right after would.
    async fn start_and_stop(&self, slot: Uuid) {
        let cx = self.host.context(&VisibilityModule);
        let txn = cx.txn(&TenantScope::of(&self.owner)).await;
        let txn = txn.expect("a transaction");
        let now = self.host.clock().now();
        assert!(slots::start(&txn, slot, None, now).await.expect("started"));
        txn.commit().await.expect("committed");
    }

    /// Starts a slot and puts it back to wait for another attempt, as a failed attempt does.
    async fn failed_once(&self, slot: Uuid) {
        self.start_and_stop(slot).await;
        let cx = self.host.context(&VisibilityModule);
        let txn = cx.txn(&TenantScope::of(&self.owner)).await;
        let txn = txn.expect("a transaction");
        let now = self.host.clock().now();
        slots::back_off(&txn, slot, now).await.expect("put back");
        txn.commit().await.expect("committed");
    }

    async fn status(&self) -> Value {
        let (status, read) = self.send(&self.owner, Method::GET, "/status", None).await;
        assert_eq!(status, StatusCode::OK, "{read}");
        read
    }

    async fn route_status(&self, route: &str) -> Value {
        let status = self.status().await;
        let routes = status["routes"].as_array().cloned().unwrap_or_default();
        let found = routes.into_iter().find(|one| one["route"] == route);
        found.expect("the route")
    }
}

#[tokio::test]
async fn a_killed_worker_loses_no_slot() {
    let server = server_with_engine(Answering::new(false)).await;
    server.choose(&[choice("test-model", 7, true)]).await;
    assert!(
        server.plan_turn().await,
        "the plan comes back for its next turn"
    );
    let planned = server.slots_of(server.engine_id("test-model").await).await;
    let (dropped, stopped, retried) = (planned[0].id, planned[1].id, planned[2].id);
    server.lose_job(dropped).await;
    server.start_and_stop(stopped).await;
    let status = server.status().await;
    assert_eq!(
        (&status["queue"]["due"], &status["queue"]["running"]),
        (&Value::from(1), &Value::from(1))
    );

    server.host.clock().advance(Duration::minutes(11));
    assert!(
        server.plan_turn().await,
        "the plan comes back for its next turn"
    );
    assert!(
        server.queued("sample-answer").contains(&dropped),
        "the lost job is queued again"
    );
    assert_eq!(
        server.slot(stopped).await.state,
        SlotState::Failed,
        "a question that may have gone out is not asked twice"
    );
    server.sample(dropped).await.expect("asked");
    assert_eq!(server.slot(dropped).await.state, SlotState::Answered);

    server.failed_once(retried).await;
    server.host.clock().advance(Duration::hours(26));
    assert!(
        server.plan_turn().await,
        "the plan comes back for its next turn"
    );
    assert_eq!(
        server.slot(retried).await.state,
        SlotState::Failed,
        "a slot waiting for another attempt past its cycle fails"
    );
    let never: Vec<SlotState> = {
        let mut seen = Vec::new();
        for one in &planned[3..] {
            seen.push(server.slot(one.id).await.state);
        }
        seen
    };
    assert!(
        !never.is_empty() && never.iter().all(|state| *state == SlotState::Late),
        "{never:?}"
    );
    let status = server.status().await;
    let late = status["late"].as_array().cloned().unwrap_or_default();
    assert!(!late.is_empty(), "{status}");
    assert_eq!(server.route_status("test-model").await["state"], "late");
}

#[tokio::test]
async fn a_failing_route_reads_red_at_once_and_backs_off_within_its_cycle() {
    let engine = Answering::new(true);
    let server = server_with_engine(engine.clone()).await;
    server.choose(&[choice("test-model", 3, true)]).await;
    assert!(
        server.plan_turn().await,
        "the plan comes back for its next turn"
    );
    let first = server.slots_of(server.engine_id("test-model").await).await[0].id;

    let failed = server.sample(first).await;
    let Err(JobError::NotNow { wait, .. }) = failed else {
        panic!("{failed:?}");
    };
    assert_eq!(wait, std::time::Duration::from_mins(15));
    let red = server.route_status("test-model").await;
    assert_eq!(
        (&red["state"], &red["failuresInARow"]),
        (&Value::from("failing"), &Value::from(1)),
        "red at the first failure: {red}"
    );
    assert_eq!(server.status().await["queue"]["backingOff"], 1);

    let mut waits = Vec::new();
    server.host.clock().advance(Duration::minutes(15));
    for _ in 0..5 {
        let failed = server.sample(first).await;
        let Err(JobError::NotNow { wait, .. }) = failed else {
            panic!("{failed:?}");
        };
        waits.push(wait.as_secs() / 60);
        if waits.len() == 4 {
            let paused = server.route_status("test-model").await;
            assert_eq!(paused["state"], "paused", "five in a row: {paused}");
        }
        server
            .host
            .clock()
            .advance(Duration::try_from(wait).unwrap_or_default());
    }
    assert_eq!(waits, [30, 60, 120, 120, 120]);
    let failed = server.sample(first).await;
    assert!(matches!(failed, Err(JobError::Permanent(_))), "{failed:?}");
    let ended = server.slot(first).await;
    assert_eq!(
        (ended.state, ended.attempt),
        (SlotState::Failed, 7),
        "the next wait would pass the next slot of the pair"
    );
    assert_eq!(engine.asked().len(), 7);
}
