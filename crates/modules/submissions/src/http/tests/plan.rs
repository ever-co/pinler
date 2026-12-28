// SPDX-License-Identifier: Apache-2.0
//! The plan of a destination a person picks for an entry: kept with its price of the day, one of the destination's own,
//! and with a paid one no badge is asked for that belongs to the free route.

use axum::http::{Method, Request, StatusCode};
use ever_pinler_core::principal::{Role, Workspace};
use ever_pinler_test_utils::{operator_of, two_workspaces};
use serde_json::{Value, json};

use super::check::Sent;
use super::link_back::{BADGES, badge_directory};
use super::links::person_of;
use super::{Server, Setup, built};
use crate::catalogue::DESTINATION_FILES;
use crate::http::plan::ENDED;
use crate::link_back::NOT_ON_THIS_PLAN;
use crate::tables::kinds::State as EntryState;

const PAID: &str = "Review in a day";

async fn server() -> Server {
    built(Setup {
        settings: vec![(DESTINATION_FILES, badge_directory())],
        ..Setup::default()
    })
    .await
}

fn entry(state: EntryState) -> Sent<'static> {
    Sent {
        destination: BADGES,
        state,
        change: json!({ "form": { "url": "https://badges.example.net/submit" } }),
        receipt: (
            "listing",
            "https://badges.example.net/tools/pg-bridge",
            None,
        ),
    }
}

impl Server {
    async fn pick(&self, workspace: &Workspace, path: &str, plan: Value) -> (StatusCode, Value) {
        let caller = operator_of(workspace);
        let body = json!({ "plan": plan });
        let path = format!("{path}/plan");
        self.send(&caller, Method::PUT, &path, Some(body)).await
    }
}

#[tokio::test]
async fn the_plan_a_person_picks_stays_with_its_price_of_the_day() {
    let [acme, birch] = two_workspaces();
    let server = server().await;
    let project = server.project(&acme);
    let id = server.sent(&acme, project, entry(EntryState::Sent)).await;
    let path = format!("/v1/projects/{}/submissions/{id}", project.uuid());
    let caller = operator_of(&acme);
    let (_, before) = server.send(&caller, Method::GET, &path, None).await;
    assert_eq!(before["plan"], Value::Null);

    let (status, picked) = server.pick(&acme, &path, json!(PAID)).await;
    assert_eq!(status, StatusCode::OK, "{picked}");
    assert_eq!(picked["plan"], PAID);
    for name in ["state", "contentHash", "approvedHash", "change"] {
        assert_eq!(picked[name], before[name], "{name} stays as it was");
    }
    let (_, handoff) = server
        .send(&caller, Method::GET, &format!("{path}/handoff"), None)
        .await;
    assert_eq!(handoff["plan"]["price"], 19.0);

    // The same choice once more is no new step, and null takes it back.
    server.pick(&acme, &path, json!(PAID)).await;
    let (status, none) = server.pick(&acme, &path, Value::Null).await;
    assert_eq!((status, &none["plan"]), (StatusCode::OK, &Value::Null));
    let (_, after) = server.send(&caller, Method::GET, &path, None).await;
    let events = after["events"].as_array().expect("events").iter();
    let steps = events.filter(|event| event["kind"] == "plan");
    let steps: Vec<_> = steps.map(|event| event["detail"].clone()).collect();
    let paid = json!({ "plan": PAID, "price": 19.0, "currency": "USD", "period": "once" });
    assert_eq!(steps, [json!({ "plan": null }), paid]);

    let (status, _) = server.pick(&birch, &path, json!(PAID)).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "another workspace");
}

#[tokio::test]
async fn only_a_plan_of_the_destination_is_kept_and_only_while_the_entry_is_open() {
    let [acme, _] = two_workspaces();
    let server = server().await;
    let project = server.project(&acme);
    let place = format!("/v1/projects/{}/submissions", project.uuid());
    let open = server.sent(&acme, project, entry(EntryState::Sent)).await;
    let path = format!("{place}/{open}");
    let (status, refused) = server.pick(&acme, &path, json!("Lifetime deal")).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(
        refused["message"],
        "Badge Directory has no plan of this name."
    );
    let (status, _) = server.pick(&acme, &path, json!("")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "an empty name is none");

    let viewer = person_of(&acme, Role::Viewer);
    let request = Request::put(format!("{path}/plan"));
    let body = Some(json!({ "plan": PAID }));
    let (status, _) = server.send_built(&viewer, request, body, true).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "a viewer changes nothing");
}

#[tokio::test]
async fn a_closed_entry_takes_no_plan() {
    let [acme, _] = two_workspaces();
    let server = server().await;
    let project = server.project(&acme);
    let closed = server
        .sent(&acme, project, entry(EntryState::Declined))
        .await;
    let path = format!("/v1/projects/{}/submissions/{closed}", project.uuid());
    let (status, refused) = server.pick(&acme, &path, json!(PAID)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(refused["message"], ENDED);
}

#[tokio::test]
async fn a_paid_plan_needs_no_badge_of_the_free_route() {
    let [acme, _] = two_workspaces();
    let server = server().await;
    let project = server.project(&acme);
    let id = server.sent(&acme, project, entry(EntryState::Listed)).await;
    let path = format!("/v1/projects/{}/submissions/{id}", project.uuid());
    server.pick(&acme, &path, json!(PAID)).await;
    let caller = operator_of(&acme);
    let badge = format!("{path}/link-back");
    let (status, refused) = server
        .send(&caller, Method::POST, &badge, Some(json!({})))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(refused["message"], NOT_ON_THIS_PLAN);
}
