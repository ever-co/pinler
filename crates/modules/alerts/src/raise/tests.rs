// SPDX-License-Identifier: Apache-2.0
//! An event leaves one alert for each enabled rule of its kind, and nothing for a paused rule, another kind, another
//! workspace or the same event again. A rank change compares the run with the one before it in its series.

use std::sync::Arc;

use axum::http::{Method, StatusCode};
use ever_pinler_core::id::{EventId, PersonId, WorkspaceId};
use ever_pinler_core::name::{AlertKind, EventType, ModuleId};
use ever_pinler_core::principal::{Caller, Person, Principal, Role};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_events::{Audience, Event, EventEnvelope, EventHandler as _};
use ever_pinler_jobs::JobError;
use ever_pinler_module_api::{AlertDecl, AlertKinds, DeclaredKind, Module as _, Occasion};
use ever_pinler_research_api::Research;
use ever_pinler_research_api::testing::{FakeResearch, SAMPLE};
use ever_pinler_test_utils::{TEST_NOW, operator_of, two_workspaces};
use schemars::JsonSchema;
use sea_orm::EntityTrait as _;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use time::OffsetDateTime;
use time::macros::datetime;
use uuid::Uuid;

use super::Raise;
use crate::http::tests::{Server, server_with};
use crate::rules;
use crate::tables::{Delivery, entry};

/// A run that ended, as a module of research would send it.
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Ended {
    pub(crate) run_id: Uuid,
    pub(crate) project_id: Uuid,
    #[serde(with = "ever_pinler_core::moment")]
    #[schemars(with = "String")]
    pub(crate) completed_at: OffsetDateTime,
    pub(crate) failed: bool,
    pub(crate) trigger: Option<String>,
}

impl Event for Ended {
    const TYPE: EventType = EventType::from_static("testing.run.ended.v1");
    const DESCRIPTION: &'static str = "A made-up run came to its end.";
    const AUDIENCES: &'static [Audience] = &[Audience::Parts];

    fn record(&self) -> Option<Uuid> {
        Some(self.run_id)
    }
}

/// Clicks that fell, as a module of site data would send it.
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub(crate) struct Fell {
    pub(crate) project: Uuid,
}

impl Event for Fell {
    const TYPE: EventType = EventType::from_static("testing.clicks.fell.v1");
    const DESCRIPTION: &'static str = "Made-up clicks fell.";
    const AUDIENCES: &'static [Audience] = &[Audience::Parts];

    fn record(&self) -> Option<Uuid> {
        None
    }
}

fn declared(module: &'static str, decl: AlertDecl) -> DeclaredKind {
    DeclaredKind {
        module: ModuleId::from_static(module),
        decl,
    }
}

fn of_run(run: &Ended) -> Occasion {
    Occasion::of_run(run.project_id, run.run_id, run.completed_at)
}

/// Four kinds of three made-up modules: two on the end of a run, one a run names, one without a run.
pub(crate) fn kinds_of_the_build() -> AlertKinds {
    let kind = AlertKind::from_static;
    AlertKinds::new(vec![
        declared(
            "research",
            AlertDecl::on::<Ended>(kind("run-failed"), "Failed check", |run| {
                run.failed.then(|| of_run(run))
            }),
        ),
        declared(
            "research",
            AlertDecl::on::<Ended>(kind("rank-changed"), "Organic rank change", |run| {
                (!run.failed).then(|| of_run(run))
            }),
        ),
        declared(
            "submissions",
            AlertDecl::on::<Ended>(kind("listing-removed"), "Listing removed", |run| {
                (run.trigger.as_deref() == Some("listing-removed")).then(|| of_run(run))
            }),
        ),
        declared(
            "site-data",
            AlertDecl::on::<Fell>(kind("clicks-fell"), "Clicks fell", |fell| {
                let lines = vec!["41 clicks, 96 the week before.".to_owned()];
                Some(Occasion::of_project(fell.project).saying(lines))
            }),
        ),
    ])
}

pub(crate) const PROJECT: Uuid = Uuid::from_u128(0xA1E7);

pub(crate) fn envelope<E: Event>(
    id: u128,
    workspace: Option<WorkspaceId>,
    event: &E,
) -> EventEnvelope {
    EventEnvelope::wrap(EventId(Uuid::from_u128(id)), TEST_NOW, workspace, event)
        .expect("an envelope")
}

pub(crate) fn acme() -> WorkspaceId {
    two_workspaces()[0].id
}

pub(crate) fn failed(run: u128) -> Ended {
    Ended {
        run_id: Uuid::from_u128(run),
        project_id: PROJECT,
        completed_at: datetime!(2026-03-01 08:00 UTC),
        failed: true,
        trigger: None,
    }
}

impl Server {
    pub(crate) async fn raise(&self, envelope: &EventEnvelope) -> Result<(), JobError> {
        let consumers = self.module.consumers();
        let cx = self.host.context(&self.module);
        let consumer = consumers
            .iter()
            .find(|one| one.event == envelope.event_type);
        consumer
            .expect("a consumer of the event")
            .handler
            .handle(&cx, envelope)
            .await
    }

    pub(crate) async fn alerts(&self) -> Vec<entry::Model> {
        let scope = TenantScope::for_workspace(two_workspaces()[0].id);
        let txn = self
            .database
            .app()
            .await
            .tenant_txn(&scope)
            .await
            .expect("a transaction");
        let found = entry::Entity::find().all(txn.conn()).await;
        let mut found = found.expect("the alerts");
        found.sort_by_key(|alert| (alert.created_at, alert.kind.clone()));
        found
    }

    async fn rule(&self, kind: &str, enabled: bool) {
        let body = json!({ "trigger": kind, "sinkId": "inbox" });
        let path = format!("/v1/projects/{PROJECT}/alert-rules");
        let (_, made) = self.send(Method::POST, &path, Some(body)).await;
        if !enabled {
            let state = format!("{path}/{}/state", made["id"].as_str().unwrap_or_default());
            self.send(Method::POST, &state, Some(json!({ "enabled": false })))
                .await;
        }
    }
}

#[test]
fn one_consumer_takes_each_event_the_kinds_wait_for() {
    let module = crate::AlertsModule::new(kinds_of_the_build());
    let consumers: Vec<(String, String)> = module
        .consumers()
        .iter()
        .map(|one| (one.name.to_string(), one.event.to_string()))
        .collect();
    let expected = [
        ("raise-on-testing-run-ended-v1", "testing.run.ended.v1"),
        ("raise-on-testing-clicks-fell-v1", "testing.clicks.fell.v1"),
    ];
    let expected: Vec<(String, String)> = expected
        .iter()
        .map(|(name, event)| ((*name).to_owned(), (*event).to_owned()))
        .collect();
    assert_eq!(consumers, expected);
    assert!(
        crate::AlertsModule::new(AlertKinds::default())
            .consumers()
            .is_empty()
    );
}

#[tokio::test]
async fn a_failed_run_leaves_one_alert_in_the_inbox_of_each_enabled_rule() {
    let server = server_with(|host| host).await;
    server.rule("run-failed", true).await;
    server.rule("listing-removed", true).await;
    let event = envelope(1, Some(acme()), &failed(0xE1));
    server.raise(&event).await.expect("raised");
    server.raise(&event).await.expect("the same event again");
    let alerts = server.alerts().await;
    assert_eq!(alerts.len(), 1, "{alerts:?}");
    let alert = &alerts[0];
    assert_eq!(alert.kind, "run-failed");
    assert_eq!(alert.channel, "inbox");
    assert_eq!(alert.run_id, Some(Uuid::from_u128(0xE1)));
    assert_eq!(alert.event_id, Uuid::from_u128(1));
    assert_eq!(alert.observed_at, datetime!(2026-03-01 08:00 UTC));
    assert_eq!(alert.delivery, Delivery::Delivered);
    assert_eq!(alert.delivered_at, Some(TEST_NOW));
    assert_eq!(alert.attempts, 0);
    let again = envelope(2, Some(acme()), &failed(0xE1));
    server
        .raise(&again)
        .await
        .expect("another event of the same run");
    assert_eq!(
        server.alerts().await.len(),
        1,
        "one alert for a rule and a run"
    );
}

#[tokio::test]
async fn a_paused_rule_another_kind_and_another_workspace_get_nothing() {
    let server = server_with(|host| host).await;
    server.rule("run-failed", false).await;
    server.rule("listing-removed", true).await;
    server
        .raise(&envelope(1, Some(acme()), &failed(0xE1)))
        .await
        .expect("raised");
    let birch = Some(two_workspaces()[1].id);
    server
        .raise(&envelope(2, birch, &failed(0xE2)))
        .await
        .expect("raised elsewhere");
    server
        .raise(&envelope(3, None, &failed(0xE3)))
        .await
        .expect("no workspace");
    assert_eq!(server.alerts().await.len(), 0);
}

#[tokio::test]
async fn a_kind_without_a_run_is_observed_when_its_event_was_sent() {
    let server = server_with(|host| host).await;
    server.rule("clicks-fell", true).await;
    server
        .raise(&envelope(1, Some(acme()), &Fell { project: PROJECT }))
        .await
        .expect("raised");
    let alerts = server.alerts().await;
    let found: Vec<_> = alerts
        .iter()
        .map(|alert| (alert.kind.as_str(), alert.run_id, alert.observed_at))
        .collect();
    assert_eq!(found, [("clicks-fell", None, TEST_NOW)]);
    let said = ["41 clicks, 96 the week before."];
    assert_eq!(alerts[0].details.as_deref().unwrap_or_default(), said);
    let inbox = format!("/v1/projects/{PROJECT}/alerts");
    let (_, listed) = server.send(Method::GET, &inbox, None).await;
    assert_eq!(listed[0]["details"], json!(said), "{listed}");
}

#[tokio::test]
async fn what_is_for_one_person_stays_in_the_inbox_and_only_they_see_it() {
    let server = server_with(|host| host).await;
    let [asked, other] = [1, 2].map(Uuid::from_u128);
    let asks = AlertDecl::on::<Fell>(
        AlertKind::from_static("clicks-fell"),
        "Clicks fell",
        move |fell| Some(Occasion::for_person(fell.project, asked)),
    );
    server.rule("clicks-fell", true).await;
    let scope = TenantScope::for_workspace(acme());
    let txn = server.database.app().await.tenant_txn(&scope).await;
    let txn = txn.expect("a transaction");
    let outside = rules::Wanted {
        id: Uuid::from_u128(0x0175),
        project: PROJECT,
        kind: "clicks-fell",
        channel: "webhook",
        now: TEST_NOW,
    };
    rules::create(&txn, outside).await.expect("a second rule");
    txn.commit().await.expect("committed");
    let kinds = AlertKinds::new(vec![declared("site-data", asks.without_a_rule())]);
    let raise = Raise {
        kinds: Arc::new(kinds),
        event: Fell::TYPE,
    };
    let cx = server.host.context(&server.module);
    let fell = envelope(1, Some(acme()), &Fell { project: PROJECT });
    raise.handle(&cx, &fell).await.expect("raised");
    let alerts = server.alerts().await;
    let found: Vec<_> = alerts
        .iter()
        .map(|alert| (alert.channel.as_str(), alert.person_id))
        .collect();
    assert_eq!(found, [("inbox", Some(asked))], "never sent outside");
    let inbox = format!("/v1/projects/{PROJECT}/alerts");
    let read = format!("{inbox}/{}/read", alerts[0].id);
    let a_key = operator_of(&two_workspaces()[0]);
    let nobody = StatusCode::NOT_FOUND;
    for (caller, seen, answer) in [
        (a_key, 0, nobody),
        (a_member(other), 0, nobody),
        (a_member(asked), 1, StatusCode::OK),
    ] {
        let (_, listed) = server.send_as(&caller, Method::GET, &inbox, None).await;
        assert_eq!(listed.as_array().map(Vec::len), Some(seen), "{listed}");
        let (status, _) = server.send_as(&caller, Method::POST, &read, None).await;
        assert_eq!(status, answer, "{:?}", caller.kind());
    }
}

/// Somebody signed in who works in the first workspace.
fn a_member(person: Uuid) -> Principal {
    let [workspace, _] = two_workspaces();
    Principal {
        caller: Caller::Account(Person {
            id: PersonId(person),
            own_workspace: workspace.id,
            role: Role::Editor,
        }),
        workspace,
    }
}

#[tokio::test]
async fn a_kind_that_needs_no_rule_reaches_the_inbox_until_a_person_pauses_it() {
    let server = server_with(|host| host).await;
    let leaves = AlertDecl::on::<Fell>(
        AlertKind::from_static("data-leaves"),
        "Data leaves",
        |fell| Some(Occasion::of_project(fell.project)),
    );
    let kinds = AlertKinds::new(vec![declared("site-data", leaves.without_a_rule())]);
    let raise = Raise {
        kinds: Arc::new(kinds),
        event: Fell::TYPE,
    };
    let cx = server.host.context(&server.module);
    let fell = |id| envelope(id, Some(acme()), &Fell { project: PROJECT });
    raise.handle(&cx, &fell(1)).await.expect("raised");
    raise.handle(&cx, &fell(2)).await.expect("raised again");
    let alerts = server.alerts().await;
    let found: Vec<_> = alerts
        .iter()
        .map(|alert| (alert.kind.as_str(), alert.channel.as_str()))
        .collect();
    assert_eq!(found, [("data-leaves", "inbox"); 2]);

    let scope = TenantScope::for_workspace(acme());
    let txn = server.database.app().await.tenant_txn(&scope).await;
    let txn = txn.expect("a transaction");
    let made = rules::of_project(&txn, PROJECT).await.expect("the rules");
    assert_eq!(made.len(), 1, "one rule, which the page of alerts lists");
    for rule in made {
        let paused = rules::set_enabled(&txn, rule, false, TEST_NOW).await;
        paused.expect("paused");
    }
    txn.commit().await.expect("committed");
    raise.handle(&cx, &fell(3)).await.expect("raised once more");
    assert_eq!(server.alerts().await.len(), 2, "a person paused it");
}

#[tokio::test]
async fn an_event_that_is_not_what_its_type_says_is_refused_for_good() {
    let server = server_with(|host| host).await;
    server.rule("run-failed", true).await;
    let mut broken = envelope(1, Some(acme()), &failed(0xE1));
    broken.data = json!({ "runId": "not an id" });
    let refused = server.raise(&broken).await;
    let Err(JobError::Permanent(log)) = refused else {
        panic!("refused for good: {refused:?}");
    };
    assert!(
        log.starts_with("The research alert event is malformed."),
        "{log}"
    );
}

/// The fixture of research, with a whole position on the earlier run of the first series.
fn research_with_positions() -> FakeResearch {
    let mut fixture: Value = serde_json::from_str(SAMPLE).expect("json");
    fixture["runs"][1]["observations"][0]["details"] = json!({
        "market": "us",
        "country": "US",
        "language": "en",
        "device": "desktop",
        "observedAt": "2026-02-18T10:00:05Z",
        "supplierSearchId": "search-16",
    });
    FakeResearch::from_file(&fixture.to_string()).expect("the fixture")
}

#[tokio::test]
async fn a_rank_change_names_both_places_and_the_earlier_run() {
    let research: Arc<dyn Research> = Arc::new(research_with_positions());
    let server = server_with(|host| host.offer::<dyn Research>(research)).await;
    let project = Uuid::parse_str("01955000-0000-7000-8000-00000000d001").expect("an id");
    let body = json!({ "trigger": "rank-changed", "sinkId": "inbox" });
    let (status, made) = server
        .send(
            axum::http::Method::POST,
            &format!("/v1/projects/{project}/alert-rules"),
            Some(body),
        )
        .await;
    assert_eq!(status, axum::http::StatusCode::OK, "{made}");
    let run = Uuid::parse_str("01955000-0000-7000-8000-00000000e010").expect("an id");
    let ended = Ended {
        run_id: run,
        project_id: project,
        completed_at: datetime!(2026-02-25 10:00:10 UTC),
        failed: false,
        trigger: None,
    };
    server
        .raise(&envelope(1, Some(acme()), &ended))
        .await
        .expect("raised");
    let alerts = server.alerts().await;
    assert_eq!(alerts.len(), 1, "{alerts:?}");
    let alert = &alerts[0];
    let earlier = Uuid::parse_str("01955000-0000-7000-8000-00000000e011").expect("an id");
    assert_eq!(alert.earlier_run_id, Some(earlier));
    assert_eq!(
        (alert.previous_position, alert.current_position),
        (Some(7), Some(4))
    );
    assert_eq!(alert.observed_at, datetime!(2026-02-25 10:00:05 UTC));
    let (_, listed) = server
        .send(
            axum::http::Method::GET,
            &format!("/v1/projects/{project}/alerts"),
            None,
        )
        .await;
    assert_eq!(listed[0]["providerId"], json!("made-up-serp"));
    assert_eq!(listed[0]["capability"], json!("rank"));
    assert_eq!(listed[0]["baselineRunId"], json!(earlier));
}

#[tokio::test]
async fn a_rank_check_without_an_earlier_position_gives_no_alert() {
    let research: Arc<dyn Research> = Arc::new(FakeResearch::sample());
    let server = server_with(|host| host.offer::<dyn Research>(research)).await;
    let project = Uuid::parse_str("01955000-0000-7000-8000-00000000d001").expect("an id");
    let body = json!({ "trigger": "rank-changed", "sinkId": "inbox" });
    server
        .send(
            axum::http::Method::POST,
            &format!("/v1/projects/{project}/alert-rules"),
            Some(body),
        )
        .await;
    let ended = Ended {
        run_id: Uuid::parse_str("01955000-0000-7000-8000-00000000e010").expect("an id"),
        project_id: project,
        completed_at: datetime!(2026-02-25 10:00:10 UTC),
        failed: false,
        trigger: None,
    };
    server
        .raise(&envelope(1, Some(acme()), &ended))
        .await
        .expect("raised");
    assert_eq!(server.alerts().await.len(), 0);
}
