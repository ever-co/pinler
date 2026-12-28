// SPDX-License-Identifier: Apache-2.0
//! Run now, price first: the price of each engine from its plugin, the ask with the total agreed to, one slot per
//! engine, and the refusals.

use axum::http::{Method, StatusCode};
use ever_pinler_core::id::SystemIds;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_test_utils::{TEST_NOW, operator_of, two_workspaces};
use sea_orm::EntityTrait;
use serde_json::{Value, json};
use time::Duration;
use uuid::Uuid;

use super::sampling::{Answering, choice};
use super::{Server, server, server_with_engine};
use crate::VisibilityModule;
use crate::store::slots::{AskedNow, add_now};
use crate::tables::kinds::{Mode, SlotState};
use crate::tables::setup::prompt;

/// A server whose prompt is asked by three engines of the test that answer, nothing planned yet.
async fn three_engines() -> Server {
    let server = server_with_engine(Answering::new(false)).await;
    let engines = [
        choice("test-model", 3, true),
        choice("test-search", 1, true),
        choice("test-app", 1, true),
    ];
    server.choose(&engines).await;
    server
}

impl Server {
    pub(super) async fn price(&self) -> (StatusCode, Value) {
        let path = format!("/prompts/{}/run", self.setup.prompt);
        self.send(&self.owner, Method::GET, &path, None).await
    }

    pub(super) async fn run(&self, agreed: u64) -> (StatusCode, Value) {
        let path = format!("/prompts/{}/run", self.setup.prompt);
        let body = json!({ "priceMicros": agreed });
        self.send(&self.owner, Method::POST, &path, Some(body))
            .await
    }

    pub(super) async fn listed_slots(&self) -> Vec<Value> {
        let path = format!("/prompts/{}/slots", self.setup.prompt);
        let (status, listed) = self.send(&self.owner, Method::GET, &path, None).await;
        assert_eq!(status, StatusCode::OK, "{listed}");
        listed["slots"].as_array().cloned().unwrap_or_default()
    }
}

fn engines_of(price: &Value) -> Vec<(String, Option<u64>, bool, Option<String>)> {
    let engines = price["engines"].as_array().cloned().unwrap_or_default();
    let read = |one: &Value| {
        (
            one["route"].as_str().unwrap_or_default().to_owned(),
            one["priceMicros"].as_u64(),
            one["defaultPlace"] == true,
            one["leftOut"].as_str().map(str::to_owned),
        )
    };
    engines.iter().map(read).collect()
}

fn priced(
    route: &str,
    price: u64,
    default_place: bool,
) -> (String, Option<u64>, bool, Option<String>) {
    (route.to_owned(), Some(price), default_place, None)
}

fn left_out(route: &str, why: &str) -> (String, Option<u64>, bool, Option<String>) {
    (route.to_owned(), None, false, Some(why.to_owned()))
}

#[tokio::test]
async fn run_now_shows_the_price_asks_and_adds_one_slot_per_engine() {
    let server = three_engines().await;
    let (status, price) = server.price().await;
    assert_eq!(status, StatusCode::OK, "{price}");
    assert_eq!(
        engines_of(&price),
        [
            priced("test-model", 10_000, false),
            priced("test-search", 20_000, false),
            priced("test-app", 30_000, true),
        ],
        "each engine priced by its plugin, asked at once, from the prompt's market"
    );
    assert_eq!(price["judgeMicros"], 1_000);
    assert_eq!(
        price["totalMicros"], 63_000,
        "three answers at their fast price, each read by the judge"
    );
    assert!(
        server
            .listed_slots()
            .await
            .iter()
            .all(|one| one["state"] == "answered"),
        "the price asks nothing"
    );

    let (status, refused) = server.run(62_999).await;
    assert_eq!(
        (status, refused["code"].as_str(), &refused["priceMicros"]),
        (StatusCode::CONFLICT, Some("price_changed"), &json!(63_000))
    );
    assert_eq!(
        refused["message"],
        "Asking now costs 0.063 US dollars, more than the 0.062999 agreed to. Read the price again and ask once more."
    );
    assert!(
        server.queued("sample-answer").is_empty(),
        "a refused run asks nothing"
    );

    let (status, run) = server.run(63_000).await;
    assert_eq!(status, StatusCode::CREATED, "{run}");
    assert_eq!(run["totalMicros"], 63_000);
    let added = run["slots"].as_array().cloned().unwrap_or_default();
    let read: Vec<(&str, &str, &str, &str, u64)> = added
        .iter()
        .map(|one| {
            let text = |name: &str| one[name].as_str().unwrap_or_default();
            let price = one["priceMicros"].as_u64().unwrap_or_default();
            (
                text("route"),
                text("state"),
                text("mode"),
                text("dueAt"),
                price,
            )
        })
        .collect();
    let due = "2026-03-02T09:00:00.000Z";
    assert_eq!(
        read,
        [
            ("test-model", "planned", "fast", due, 10_000),
            ("test-search", "planned", "fast", due, 20_000),
            ("test-app", "planned", "fast", due, 30_000),
        ],
        "one slot per engine, due now, asked at once"
    );
    let ids: Vec<Uuid> = added
        .iter()
        .filter_map(|one| one["id"].as_str()?.parse().ok())
        .collect();
    assert_eq!(
        server.queued("sample-answer"),
        ids,
        "each slot's question is queued"
    );
    let listed = server.listed_slots().await;
    let listed: Vec<&str> = listed.iter().filter_map(|one| one["id"].as_str()).collect();
    for id in &ids {
        assert!(listed.contains(&id.to_string().as_str()), "{listed:?}");
    }

    let (status, again) = server.price().await;
    assert_eq!(status, StatusCode::OK);
    let soon = ["test-model", "test-search", "test-app"].map(|route| left_out(route, "asked_soon"));
    assert_eq!(
        engines_of(&again),
        soon,
        "a second click pays nothing twice"
    );
    assert_eq!(again["totalMicros"], 0);
    let (status, twice) = server.run(63_000).await;
    assert_eq!(
        (status, twice["code"].as_str()),
        (StatusCode::CONFLICT, Some("nothing_to_ask"))
    );
}

#[tokio::test]
async fn two_runs_at_once_add_one_slot_per_engine() {
    let server = three_engines().await;
    let (first, second) = tokio::join!(server.run(63_000), server.run(63_000));
    let mut statuses = [first.0, second.0];
    statuses.sort();
    assert_eq!(
        statuses,
        [StatusCode::CREATED, StatusCode::CONFLICT],
        "{} {}",
        first.1,
        second.1
    );
    let refused = if first.0 == StatusCode::CONFLICT {
        &first.1
    } else {
        &second.1
    };
    assert_eq!(refused["code"], "nothing_to_ask");
    let planned = server.listed_slots().await;
    let mut planned: Vec<&str> = planned
        .iter()
        .filter(|one| one["state"] == "planned")
        .filter_map(|one| one["route"].as_str())
        .collect();
    planned.sort_unstable();
    assert_eq!(planned, ["test-app", "test-model", "test-search"]);
    assert_eq!(server.queued("sample-answer").len(), 3, "one job per slot");

    let cx = server.host.context(&VisibilityModule);
    let txn = cx
        .txn(&TenantScope::of(&server.owner))
        .await
        .expect("a transaction");
    let asked = prompt::Entity::find_by_id(server.setup.prompt)
        .one(txn.conn())
        .await
        .expect("prompts")
        .expect("the prompt");
    let engine = server.engine_id("test-model").await;
    let again = [AskedNow {
        engine,
        price: 10_000,
    }];
    let added = add_now(&txn, &SystemIds, &asked, &again, TEST_NOW)
        .await
        .expect("passed over");
    let added: Vec<Uuid> = added.into_iter().map(|one| one.id).collect();
    assert_eq!(
        added,
        Vec::<Uuid>::new(),
        "the database keeps one waiting run per engine"
    );
}

#[tokio::test]
async fn the_slots_of_a_run_are_asked_and_the_plan_keeps_its_distance() {
    let engine = Answering::new(false);
    let server = server_with_engine(engine.clone()).await;
    server.choose(&[choice("test-model", 3, true)]).await;
    let (_, run) = server.run(11_000).await;
    let slot: Uuid = run["slots"][0]["id"]
        .as_str()
        .and_then(|id| id.parse().ok())
        .expect("a slot");

    server.host.clock().advance(Duration::minutes(1));
    server.plan_turn().await;
    let model = server.slots_of(server.engine_id("test-model").await).await;
    let soon: Vec<Uuid> = model
        .iter()
        .filter(|one| one.due_at - TEST_NOW < Duration::hours(6))
        .map(|one| one.id)
        .collect();
    assert_eq!(
        soon,
        [slot],
        "the plan asks no first answer beside the run, nor a sample within the cycle"
    );

    server.sample(slot).await.expect("asked");
    let asked = server.slot(slot).await;
    assert_eq!(
        (asked.state, asked.mode, asked.price_estimate),
        (SlotState::Answered, Mode::Fast, Some(10_000))
    );
    let questions = engine.asked();
    assert_eq!(questions.len(), 1, "one question");
    assert_eq!(questions[0].prompt, "Best salon booking app");

    server.host.clock().advance(Duration::minutes(20));
    let (_, later) = server.price().await;
    assert_eq!(
        engines_of(&later),
        [priced("test-model", 10_000, false)],
        "once answered, the engine can be asked again"
    );
}

#[tokio::test]
async fn run_now_is_refused_for_a_prompt_that_is_off_or_not_there() {
    let server = three_engines().await;
    let path = format!("/prompts/{}", server.setup.prompt);
    let off = json!({ "enabled": false });
    let (status, _) = server
        .send(&server.owner, Method::PATCH, &path, Some(off))
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, refused) = server.price().await;
    assert_eq!(
        (status, refused["code"].as_str()),
        (StatusCode::CONFLICT, Some("prompt_off"))
    );
    let (status, refused) = server.run(1_000_000).await;
    assert_eq!(
        (status, refused["code"].as_str()),
        (StatusCode::CONFLICT, Some("prompt_off"))
    );

    let nowhere = format!("/prompts/{}/run", Uuid::nil());
    let (status, _) = server
        .send(&server.owner, Method::GET, &nowhere, None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let stranger = operator_of(&two_workspaces()[1]);
    let theirs = format!("/prompts/{}/run", server.setup.prompt);
    let body = json!({ "priceMicros": 1_000_000 });
    let (status, _) = server
        .send(&stranger, Method::POST, &theirs, Some(body))
        .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "another workspace sees no project"
    );
    assert_eq!(
        server.queued("sample-answer"),
        Vec::<Uuid>::new(),
        "nothing is asked"
    );
}

#[tokio::test]
async fn an_engine_its_plugin_cannot_price_is_left_out() {
    let server = server().await;
    server.choose(&[choice("test-model", 3, true)]).await;
    let (status, price) = server.price().await;
    assert_eq!(status, StatusCode::OK, "{price}");
    assert_eq!(engines_of(&price), [left_out("test-model", "not_priced")]);
    assert_eq!(price["totalMicros"], 0);
    let (status, refused) = server.run(1_000_000).await;
    assert_eq!(
        (status, refused["code"].as_str()),
        (StatusCode::CONFLICT, Some("nothing_to_ask"))
    );
}
