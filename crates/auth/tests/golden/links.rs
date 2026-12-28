// SPDX-License-Identifier: Apache-2.0
//! A link opens its one record on a route for links of its kind, and nothing anywhere else.

use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use ever_pinler_auth::native::{KindTwice, LinkBook};
use ever_pinler_core::access::AccessRule;
use ever_pinler_core::contract::Call;
use ever_pinler_core::id::CallId;
use ever_pinler_core::name::{LinkKind, ModuleId, PartId};
use ever_pinler_public_links_api::testing::FakeLinks;
use ever_pinler_public_links_api::{Linked, PublicLinks};
use http_body_util::BodyExt as _;
use serde_json::Value;
use time::OffsetDateTime;
use tokio::runtime::Runtime;
use tower::ServiceExt as _;
use uuid::Uuid;

use crate::routes::{self, Put};
use crate::world::World;

const REPORT: LinkKind = LinkKind::from_static("project-report");
const BADGE: LinkKind = LinkKind::from_static("listing-badge");
const SENTENCE: &str = "Shared report not found.";
const LINK: &str = "made-up-link-of-the-tests-0000000000";
const RECORD: Uuid = Uuid::from_u128(77);

fn reports_module() -> PartId {
    PartId::from(ModuleId::from_static("reports"))
}

fn call() -> Call {
    Call::new(CallId(Uuid::nil()), OffsetDateTime::UNIX_EPOCH)
}

/// What one request gets: the status, the sentence of a refusal, and the record a caller was let in to.
struct Got {
    status: StatusCode,
    message: Option<String>,
    record: Option<(LinkKind, Uuid)>,
}

async fn send(world: &World, route: &str, authorization: Option<&str>) -> Got {
    let rules = vec![
        ("links/report".to_owned(), AccessRule::link(REPORT)),
        ("links/badge".to_owned(), AccessRule::link(BADGE)),
        ("links/plain".to_owned(), AccessRule::signed_in()),
        ("links/anyone".to_owned(), AccessRule::anyone()),
    ];
    let router = routes::behind_these(&world.guard(), rules);
    let mut request = Request::get(format!("/{route}"));
    if let Some(value) = authorization {
        request = request.header("authorization", value);
    }
    let answer = router
        .oneshot(request.body(Body::empty()).expect("a request"))
        .await;
    let answer = answer.expect("an answer");
    let status = answer.status();
    let put = answer.extensions().get::<Put>().cloned();
    let principal = put.and_then(|Put(principal)| principal);
    let record = principal.as_ref().and_then(|one| one.linked_record());
    let body = answer
        .into_body()
        .collect()
        .await
        .expect("a body")
        .to_bytes();
    let body: Option<Value> = serde_json::from_slice(&body).ok();
    let message = body.and_then(|body| body["message"].as_str().map(str::to_owned));
    Got {
        status,
        message,
        record: record.map(|(kind, record)| (kind.clone(), record)),
    }
}

async fn world_with_a_link() -> (World, FakeLinks) {
    let world = World::of("accounts");
    let reports = FakeLinks::new(REPORT, SENTENCE);
    let linked = Linked {
        workspace: world.workspace("acme"),
        record: RECORD,
    };
    reports.hand_out(LINK, linked);
    let modules: Vec<(PartId, Arc<dyn PublicLinks>)> =
        vec![(reports_module(), Arc::new(reports.clone()))];
    let book = LinkBook::of(modules, &call()).await.expect("an answer");
    (world.with_links(book.expect("one module a kind")), reports)
}

#[test]
fn a_link_reads_its_one_record_and_works_nowhere_else() {
    let runtime = Runtime::new().expect("a runtime");
    runtime.block_on(async {
        let (world, reports) = world_with_a_link().await;
        let bearer = format!("Bearer {LINK}");
        let opened = send(&world, "links/report", Some(&bearer)).await;
        assert_eq!(opened.status, StatusCode::OK);
        assert_eq!(opened.record, Some((REPORT, RECORD)));

        let refused = |got: &Got| (got.status, got.message.clone());
        let not_found = (StatusCode::NOT_FOUND, Some(SENTENCE.to_owned()));
        let wrong = send(
            &world,
            "links/report",
            Some("Bearer made-up-link-nobody-handed-out"),
        )
        .await;
        assert_eq!(refused(&wrong), not_found);
        let missing = send(&world, "links/report", None).await;
        assert_eq!(refused(&missing), not_found);

        let other_kind = send(&world, "links/badge", Some(&bearer)).await;
        assert_eq!(
            refused(&other_kind),
            (
                StatusCode::NOT_FOUND,
                Some("This link opens nothing.".to_owned())
            )
        );
        let plain = send(&world, "links/plain", Some(&bearer)).await;
        assert_eq!(plain.status, StatusCode::UNAUTHORIZED);
        let anyone = send(&world, "links/anyone", Some(&bearer)).await;
        assert_eq!(anyone.record, None);

        reports.end(LINK);
        let ended = send(&world, "links/report", Some(&bearer)).await;
        assert_eq!(refused(&ended), not_found);
    });
}

#[test]
fn two_modules_never_open_the_same_kind() {
    let runtime = Runtime::new().expect("a runtime");
    let first: Arc<dyn PublicLinks> = Arc::new(FakeLinks::new(REPORT, SENTENCE));
    let second: Arc<dyn PublicLinks> = Arc::new(FakeLinks::new(REPORT, "Another sentence."));
    let part = |name| PartId::from(ModuleId::from_static(name));
    let both = vec![(part("reports"), first.clone()), (part("copies"), second)];
    let book = runtime.block_on(LinkBook::of(both, &call()));
    let refused = book.expect("an answer").expect_err("a kind twice");
    assert_eq!(refused, KindTwice(REPORT));
    let one = runtime.block_on(LinkBook::of(vec![(part("reports"), first)], &call()));
    let one = one.expect("an answer").expect("one module a kind");
    assert_eq!(one.opener(&REPORT), Some(&reports_module()));
    assert_eq!(one.opener(&BADGE), None);
}

#[test]
fn a_key_sent_to_a_link_route_never_reaches_the_module_that_opens_links() {
    let runtime = Runtime::new().expect("a runtime");
    runtime.block_on(async {
        let (world, reports) = world_with_a_link().await;
        let operator = world.filled("<operator-key:acme>");
        let shaped = format!("pnl_{}", "L".repeat(43));
        for key in [&operator, &shaped] {
            let linked = Linked {
                workspace: world.workspace("acme"),
                record: RECORD,
            };
            reports.hand_out(key, linked);
            let sent = send(&world, "links/report", Some(&format!("Bearer {key}"))).await;
            assert_eq!(sent.status, StatusCode::NOT_FOUND);
            assert_eq!(sent.record, None);
        }
    });
}
