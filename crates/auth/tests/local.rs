// SPDX-License-Identifier: Apache-2.0
//! The one owner of an installation for a single person.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::sync::Arc;

use axum::http::Request;
use axum::http::request::Parts;
use ever_pinler_auth::{CredentialProvider as _, LocalOwner};
use ever_pinler_core::access::CredentialNeed;
use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::principal::Caller;
use ever_pinler_http::{AppAddress, FromBrowser};
use ever_pinler_test_utils::two_workspaces;
use time::Duration;
use time::macros::datetime;

const MINUTE: Duration = Duration::MINUTE;

fn owner() -> (LocalOwner, Arc<FixedClock>) {
    let clock = Arc::new(FixedClock::at(datetime!(2030-01-01 12:00 UTC)));
    let [workspace, _] = two_workspaces();
    (LocalOwner::new(workspace, clock.clone()), clock)
}

/// The cookie a browser sends back, from the one it was given.
fn kept(given: &axum::http::HeaderValue) -> String {
    let given = given.to_str().expect("a text");
    given.split(';').next().expect("a pair").to_owned()
}

fn sent(name: &str, value: &str, by_the_app: bool) -> Parts {
    let request = Request::get("/v1/runs").header(name, value).body(());
    let (mut parts, ()) = request.expect("a request").into_parts();
    if by_the_app {
        FromBrowser::mark(&mut parts, &AppAddress::default());
    }
    parts
}

async fn lets_in(owner: &LocalOwner, parts: &Parts) -> Result<bool, u16> {
    let found = owner.resolve(parts, &CredentialNeed::Required).await;
    let found = found.map_err(|problem| problem.status)?;
    Ok(found.is_some_and(|found| found.caller == Caller::LocalOwner))
}

#[tokio::test]
async fn an_address_lets_in_once_and_the_session_lasts() {
    let (owner, clock) = owner();
    let launch = owner.launch(MINUTE).expect("a launch");
    let given = owner
        .let_in(launch.reveal())
        .expect("an answer")
        .expect("a cookie");
    let again = owner.let_in(launch.reveal()).expect("an answer");
    assert_eq!(again, None);

    let rules = given.to_str().expect("a text").to_owned();
    assert!(
        rules.ends_with("; Path=/; HttpOnly; SameSite=Lax; Max-Age=2592000"),
        "{rules}"
    );
    let parts = sent("cookie", &kept(&given), true);
    clock.advance(Duration::days(29));
    assert_eq!(lets_in(&owner, &parts).await, Ok(true));
    clock.advance(Duration::days(2));
    assert_eq!(lets_in(&owner, &parts).await, Err(401));
}

#[tokio::test]
async fn an_old_or_an_invented_address_lets_nobody_in() {
    let (owner, clock) = owner();
    let launch = owner.launch(MINUTE).expect("a launch");
    assert_eq!(owner.let_in("invented").expect("an answer"), None);
    clock.advance(MINUTE);
    assert_eq!(owner.let_in(launch.reveal()).expect("an answer"), None);
}

#[tokio::test]
async fn the_session_counts_in_the_app_only_and_ends_when_asked() {
    let (owner, _) = owner();
    let launch = owner.launch(MINUTE).expect("a launch");
    let given = owner
        .let_in(launch.reveal())
        .expect("an answer")
        .expect("a cookie");
    let cookie = kept(&given);
    let program = sent("cookie", &cookie, false);
    assert_eq!(lets_in(&owner, &program).await, Ok(false));
    let key = sent("authorization", "Bearer x", false);
    assert_eq!(lets_in(&owner, &key).await, Err(401));

    let browser = sent("cookie", &cookie, true);
    assert_eq!(lets_in(&owner, &browser).await, Ok(true));
    owner.let_out(&browser.headers);
    assert_eq!(lets_in(&owner, &browser).await, Err(401));
    let nothing = sent("accept", "text/html", true);
    assert_eq!(lets_in(&owner, &nothing).await, Ok(false));
}

#[tokio::test]
async fn a_session_the_program_no_longer_knows_asks_to_reconnect() {
    let (before, _) = owner();
    let launch = before.launch(MINUTE).expect("a launch");
    let given = before.let_in(launch.reveal()).expect("an answer");
    let cookie = kept(&given.expect("a cookie"));
    let (after_a_restart, _) = owner();
    let restarted = &after_a_restart;
    let refused = |parts: Parts| async move {
        let found = restarted.resolve(&parts, &CredentialNeed::Required).await;
        let problem = found.expect_err("a refusal");
        (problem.status, problem.message)
    };
    let browser = sent("cookie", &cookie, true);
    let sentence = "Reconnect to your workspace.".to_owned();
    assert_eq!(refused(browser).await, (401, sentence));
    let program = sent("authorization", "Bearer x", false);
    let sentence = "A valid project tenant credential is required.".to_owned();
    assert_eq!(refused(program).await, (401, sentence));
}
