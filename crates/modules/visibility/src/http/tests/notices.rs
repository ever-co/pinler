// SPDX-License-Identifier: Apache-2.0
//! What the module tells: an engine that stopped answering past its grace is late, told once, and on time again with its
//! next answer. The status shows since when.

use axum::http::{Method, StatusCode};
use ever_pinler_core::clock::Clock;
use ever_pinler_core::moment;
use ever_pinler_events::Event;
use serde_json::Value;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use super::sampling::{Answering, choice};
use super::{Server, server_with_engine};
use crate::events::EngineLate;
use crate::tables::kinds::SlotState;

/// The events of this type the module told so far, the oldest first.
pub(super) fn told<E: Event>(server: &Server) -> Vec<E> {
    let events = server.host.events();
    events
        .iter()
        .filter_map(|envelope| envelope.read::<E>().ok().flatten())
        .collect()
}

impl Server {
    pub(super) async fn route_of(&self, route: &str) -> Value {
        let (status, read) = self.send(&self.owner, Method::GET, "/status", None).await;
        assert_eq!(status, StatusCode::OK, "{read}");
        let routes = read["routes"].as_array().cloned().unwrap_or_default();
        let found = routes.into_iter().find(|one| one["route"] == route);
        found.expect("the route")
    }

    /// Asks every slot of the engine that is due and waiting.
    async fn ask_what_is_due(&self, engine: Uuid) {
        let now = self.host.clock().now();
        for slot in self.slots_of(engine).await {
            if slot.state == SlotState::Planned && slot.due_at <= now {
                let _ = self.sample(slot.id).await;
            }
        }
    }
}

#[tokio::test]
async fn a_late_engine_is_told_once_and_is_on_time_with_its_next_answer() {
    let engine = Answering::new(true);
    let server = server_with_engine(engine.clone()).await;
    server.choose(&[choice("test-model", 3, true)]).await;
    assert!(server.plan_turn().await, "the plan comes back");
    let model = server.engine_id("test-model").await;
    let first = server.slots_of(model).await[0].clone();
    assert!(
        server.sample(first.id).await.is_err(),
        "the supplier is down"
    );
    assert_eq!(told::<EngineLate>(&server).len(), 0);

    server.host.clock().advance(Duration::minutes(115));
    assert!(server.plan_turn().await, "the plan comes back");
    assert_eq!(
        told::<EngineLate>(&server).len(),
        0,
        "within its grace of two hours"
    );
    server.host.clock().advance(Duration::minutes(10));
    assert!(server.plan_turn().await, "the plan comes back");
    let late = told::<EngineLate>(&server);
    let seen: Vec<(Uuid, Uuid, &str, OffsetDateTime)> = late
        .iter()
        .map(|one| (one.project, one.engine, one.route.as_str(), one.since))
        .collect();
    assert_eq!(seen, [(server.project, model, "test-model", first.due_at)]);
    let route = server.route_of("test-model").await;
    let since = moment::text(first.due_at).expect("a time");
    assert_eq!(
        (&route["state"], &route["lateSince"]),
        (&Value::from("failing"), &Value::from(since)),
        "it failed, and it is late"
    );

    server.host.clock().advance(Duration::minutes(5));
    assert!(server.plan_turn().await, "the plan comes back");
    assert_eq!(told::<EngineLate>(&server).len(), 1, "told once");

    engine.set_failing(false);
    server.ask_what_is_due(model).await;
    assert_eq!(server.slot(first.id).await.state, SlotState::Answered);
    server.host.clock().advance(Duration::minutes(5));
    assert!(server.plan_turn().await, "the plan comes back");
    let route = server.route_of("test-model").await;
    assert_eq!(
        (&route["state"], &route["lateSince"]),
        (&Value::from("ok"), &Value::Null),
        "on time with its next answer"
    );
    assert_eq!(told::<EngineLate>(&server).len(), 1);
}

#[tokio::test]
async fn an_engine_switched_off_is_on_time_at_once() {
    let server = server_with_engine(Answering::new(true)).await;
    server.choose(&[choice("test-model", 3, true)]).await;
    assert!(server.plan_turn().await, "the plan comes back");
    let model = server.engine_id("test-model").await;
    let first = server.slots_of(model).await[0].clone();
    assert!(
        server.sample(first.id).await.is_err(),
        "the supplier is down"
    );
    server.host.clock().advance(Duration::minutes(125));
    assert!(server.plan_turn().await, "the plan comes back");
    let route = server.route_of("test-model").await;
    assert!(route["lateSince"].is_string(), "late: {route}");

    server.choose(&[choice("test-model", 3, false)]).await;
    let route = server.route_of("test-model").await;
    assert_eq!(route["lateSince"], Value::Null, "switched off");
    server.host.clock().advance(Duration::minutes(5));
    server.plan_turn().await;
    let route = server.route_of("test-model").await;
    assert_eq!(route["lateSince"], Value::Null, "and stays so");
    assert_eq!(told::<EngineLate>(&server).len(), 1);
}
