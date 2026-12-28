// SPDX-License-Identifier: Apache-2.0
//! The ceilings before the call: the money of a month and the attempts of a day of a workspace, and the rest of a route
//! that keeps failing. A sample past a ceiling never reaches its supplier, and its slot says why.

use axum::http::{Method, StatusCode};
use ever_pinler_core::clock::Clock;
use ever_pinler_core::id::SystemIds;
use ever_pinler_core::scope::TenantScope;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::Expr;
use serde_json::{Value, json};
use time::Duration;
use uuid::Uuid;

use super::notices::told;
use super::sampling::{Answering, choice};
use super::{Server, server_with_engine};
use crate::VisibilityModule;
use crate::domain::month::Month;
use crate::events::CeilingReached;
use crate::store::slots::{AskedNow, add_now};
use crate::tables::answers::{answer, slot};
use crate::tables::kinds::{SkipReason, SlotState};
use crate::tables::setup::prompt;

/// One prompt asked once a day by the model of the test: 30 samples a month at 0.011 US dollars with the judge, so
/// 0.33 a month and a ceiling of 0.4125.
const CEILING: u64 = 412_500;
/// The judge's reading of the set-up's answer, in the ledger of this month.
const JUDGED: u64 = 450;

impl Server {
    /// Says the supplier charged this much for the answered sample of the set-up, this month.
    async fn spent(&self, micros: i64) {
        let txn = self
            .database
            .owner()
            .await
            .txn()
            .await
            .expect("a transaction");
        answer::Entity::update_many()
            .col_expr(answer::Column::ReportedCost, Expr::value(micros))
            .filter(answer::Column::EngineId.eq(self.setup.engine))
            .exec(txn.conn())
            .await
            .expect("the sample of the set-up");
        txn.commit().await.expect("committed");
    }

    /// A slot of the engine, waiting and due now, as a planning turn would add it.
    async fn waiting_slot(&self, engine: Uuid) -> Uuid {
        let cx = self.host.context(&VisibilityModule);
        let scope = TenantScope::of(&self.owner);
        let txn = cx.txn(&scope).await.expect("a transaction");
        let found = prompt::Entity::find_by_id(self.setup.prompt)
            .one(txn.conn())
            .await;
        let asked = found.expect("prompts").expect("the prompt");
        let now = self.host.clock().now();
        let wanted = [AskedNow {
            engine,
            price: 10_000,
        }];
        let added = add_now(&txn, &SystemIds, &asked, &wanted, now)
            .await
            .expect("added");
        txn.commit().await.expect("committed");
        added[0].id
    }

    /// Prices a run now and runs it at that price: the slots added.
    async fn run_at_its_price(&self) -> Vec<Uuid> {
        let (status, price) = self.price().await;
        assert_eq!(status, StatusCode::OK, "{price}");
        let total = price["totalMicros"].as_u64().unwrap_or_default();
        let (status, run) = self.run(total).await;
        assert_eq!(status, StatusCode::CREATED, "{run}");
        let added = run["slots"].as_array().cloned().unwrap_or_default();
        added
            .iter()
            .filter_map(|one| one["id"].as_str()?.parse().ok())
            .collect()
    }
}

fn reason_of(slot: &slot::Model) -> (SlotState, Option<SkipReason>) {
    (slot.state, slot.reason)
}

#[tokio::test]
async fn at_the_ceiling_no_supplier_is_called_and_the_slot_reads_skipped_ceiling() {
    let engine = Answering::new(false);
    let server = server_with_engine(engine.clone()).await;
    server.choose(&[choice("test-model", 1, true)]).await;
    server.spent(0).await;
    let (_, price) = server.price().await;
    assert_eq!(
        (&price["leftMicros"], &price["totalMicros"]),
        (&json!(CEILING - JUDGED), &json!(11_000)),
        "125 percent of the projection, less the judge's reading of this month"
    );

    server.spent(405_000).await;
    let (_, price) = server.price().await;
    assert_eq!(price["leftMicros"], 7_050, "the month spent the rest");
    let (status, refused) = server.run(11_000).await;
    assert_eq!(
        (status, refused["code"].as_str(), &refused["leftMicros"]),
        (StatusCode::CONFLICT, Some("over_ceiling"), &json!(7_050))
    );
    assert_eq!(
        refused["message"],
        "Asking now costs 0.011 US dollars, and only 0.00705 are left under this month's ceiling of 0.4125."
    );

    assert!(
        server.plan_turn().await,
        "the plan comes back for its next turn"
    );
    server.host.clock().advance(Duration::minutes(2));
    let model = server.engine_id("test-model").await;
    let first = server.slots_of(model).await;
    assert_eq!(
        first[0].state,
        SlotState::Planned,
        "a new pair is asked at once"
    );
    server
        .sample(first[0].id)
        .await
        .expect("skipped, not failed");
    assert_eq!(
        reason_of(&server.slot(first[0].id).await),
        (SlotState::Skipped, Some(SkipReason::Ceiling))
    );
    assert_eq!(engine.asked(), Vec::new(), "no supplier is called");
    let listed: Vec<Value> = server.listed_slots().await;
    let skipped = listed.iter().find(|one| one["id"] == json!(first[0].id));
    let skipped = skipped.expect("the slot in the list");
    assert_eq!(
        (&skipped["state"], &skipped["reason"]),
        (&json!("skipped"), &json!("ceiling"))
    );
    let month = Month::of(server.host.clock().now()).written();
    let reached = CeilingReached {
        project: server.project,
        month: month.clone(),
        ceiling_micros: CEILING,
        spent_micros: CEILING - 7_050,
    };
    assert_eq!(
        told::<CeilingReached>(&server),
        std::slice::from_ref(&reached)
    );
    let (_, status) = server
        .send(&server.owner, Method::GET, "/status", None)
        .await;
    assert_eq!(
        status["ceiling"],
        json!({ "month": month, "ceilingMicros": CEILING, "spentMicros": CEILING - 7_050 }),
        "the checks of the project read paused at the ceiling"
    );
    let again = server.waiting_slot(model).await;
    server.sample(again).await.expect("skipped, not failed");
    assert_eq!(
        told::<CeilingReached>(&server),
        [reached],
        "told once a month"
    );
    server.choose(&[choice("test-model", 2, true)]).await;
    let (_, status) = server
        .send(&server.owner, Method::GET, "/status", None)
        .await;
    assert_eq!(
        status["ceiling"],
        Value::Null,
        "twice a day raises the ceiling, so the checks go on"
    );
    server.choose(&[choice("test-model", 1, true)]).await;

    server.host.clock().advance(Duration::days(30));
    let (_, price) = server.price().await;
    assert_eq!(
        price["leftMicros"], CEILING,
        "a new month starts from nothing"
    );
}

#[tokio::test]
async fn a_day_allows_half_again_its_planned_samples() {
    let engine = Answering::new(false);
    let server = server_with_engine(engine.clone()).await;
    server.choose(&[choice("test-model", 1, true)]).await;
    // One sample a day is planned, so two may be asked; the set-up's sample was asked today.
    let asked = server.run_at_its_price().await;
    server.sample(asked[0]).await.expect("asked");
    assert_eq!(server.slot(asked[0]).await.state, SlotState::Answered);

    server.host.clock().advance(Duration::minutes(20));
    let again = server.run_at_its_price().await;
    server.sample(again[0]).await.expect("skipped, not failed");
    assert_eq!(
        reason_of(&server.slot(again[0]).await),
        (SlotState::Skipped, Some(SkipReason::Ceiling)),
        "the third attempt of the day"
    );
    assert_eq!(engine.asked().len(), 1);
    assert_eq!(
        told::<CeilingReached>(&server).len(),
        0,
        "the attempts of a day pause nothing for the month"
    );

    server.host.clock().advance(Duration::days(1));
    let next_day = server.run_at_its_price().await;
    server.sample(next_day[0]).await.expect("asked");
    assert_eq!(engine.asked().len(), 2, "a new day, new attempts");
}

#[tokio::test]
async fn a_route_that_failed_five_times_rests_for_an_hour() {
    let engine = Answering::new(true);
    let server = server_with_engine(engine.clone()).await;
    server.choose(&[choice("test-model", 7, true)]).await;
    let first = server.run_at_its_price().await[0];
    for wait in [15, 30, 60] {
        assert!(server.sample(first).await.is_err(), "the supplier is down");
        server.host.clock().advance(Duration::minutes(wait));
    }
    assert!(server.sample(first).await.is_err(), "down a fourth time");
    assert_eq!(
        server.slot(first).await.state,
        SlotState::Failed,
        "a wait of two hours would pass its cycle"
    );
    let second = server.run_at_its_price().await[0];
    assert!(
        server.sample(second).await.is_err(),
        "the fifth failure in a row"
    );
    assert_eq!(engine.asked().len(), 5);
    let (_, price) = server.price().await;
    assert_eq!(price["engines"][0]["leftOut"], "route_paused");
    let (status, refused) = server.run(11_000).await;
    assert_eq!(
        (status, refused["code"].as_str()),
        (StatusCode::CONFLICT, Some("nothing_to_ask"))
    );

    server.sample(second).await.expect("skipped, not failed");
    assert_eq!(
        reason_of(&server.slot(second).await),
        (SlotState::Skipped, Some(SkipReason::RoutePaused))
    );
    assert_eq!(engine.asked().len(), 5, "a resting route calls no supplier");

    server.host.clock().advance(Duration::hours(1));
    let model = server.engine_id("test-model").await;
    let rested = server.waiting_slot(model).await;
    assert!(
        server.sample(rested).await.is_err(),
        "asked again after its rest"
    );
    assert_eq!(engine.asked().len(), 6);
}
