// SPDX-License-Identifier: Apache-2.0
//! A name with several addresses, of which some do not answer.

use std::sync::Arc;
use std::time::Duration;

use ever_pinler_core::id::WorkspaceId;
use ever_pinler_fetch::{Client, FetchSettings, Outbound as _, OutboundError, Reason};
use ever_pinler_plugin_api::outbound::{CallOptions, HttpAnswer};
use futures_util::future::join_all;
use rustls::pki_types::CertificateDer;
use tokio::net::TcpListener;
use tokio::time::Instant;
use uuid::Uuid;

use crate::certificates::{answer_as, shown, signed_by_itself};
use crate::support::{
    Names, SETTINGS, Silent, Site, answer, client, get, granted, listen, listen_at, serve_at,
};

const NAME: &str = "shop.test";

/// Two listeners at one port, at the two addresses the name has.
async fn two_places() -> (TcpListener, TcpListener, u16) {
    let (first, port) = listen().await;
    let second = listen_at("127.0.0.2", port).await;
    (first, second, port)
}

/// Asks the name at this port. All its addresses together may take so long to connect.
async fn ask(
    scheme: &str,
    port: u16,
    trusted: Option<CertificateDer<'static>>,
    connecting: Duration,
) -> Result<HttpAnswer, OutboundError> {
    let settings = FetchSettings {
        certificates: trusted.into_iter().collect(),
        connecting,
        ..SETTINGS
    };
    let client = client(settings, Names::of(&[(NAME, &["127.0.0.1 127.0.0.2"])]));
    let request = get(&format!("{scheme}://{NAME}:{port}/"));
    client.send(request.options(granted("*shop.test"))).await
}

/// Takes a connection and never says a word.
fn stay_silent(listener: TcpListener) {
    serve_at(listener, |wire| async move {
        tokio::time::sleep(Duration::from_mins(1)).await;
        drop(wire);
    });
}

#[tokio::test]
async fn the_next_address_is_tried_when_one_takes_no_connection() {
    let (first, second, port) = two_places().await;
    drop(first);
    let site = Site::answering_at(second, vec![answer("200 OK", "the second")]);
    let found = ask("http", port, None, SETTINGS.connecting).await;
    assert_eq!(found.expect("an answer").text(), "the second");
    assert_eq!(site.seen().len(), 1);
}

#[tokio::test]
async fn a_silent_address_leaves_enough_time_for_the_next() {
    let (first, second, port) = two_places().await;
    stay_silent(first);
    let shown = shown(NAME, |_| ());
    let trusted = Some(shown.authority.clone());
    answer_as(shown, second);
    let started = Instant::now();
    let found = ask("https", port, trusted, Duration::from_secs(2)).await;
    assert_eq!(found.expect("an answer").text(), "to the end");
    assert!(started.elapsed() >= Duration::from_secs(1));
}

#[tokio::test]
async fn when_every_address_is_silent_the_call_ends_long_before_its_own_time() {
    let (first, second, port) = two_places().await;
    stay_silent(first);
    stay_silent(second);
    let started = Instant::now();
    let late = ask("https", port, None, Duration::from_millis(400)).await;
    let late = late.expect_err("nobody answers");
    assert_eq!(late.reason, Reason::ConnectionTimedOut);
    let took = started.elapsed();
    assert!(took >= Duration::from_millis(400), "{took:?}");
    assert!(took < Duration::from_secs(10), "{took:?}");
}

#[tokio::test]
async fn a_server_that_is_not_believed_is_not_asked_elsewhere() {
    let (first, second, port) = two_places().await;
    answer_as(signed_by_itself(), first);
    let refused = ask("https", port, None, SETTINGS.connecting).await;
    let refused = refused.expect_err("the first is not believed");
    assert_eq!(refused.reason, Reason::CertificateSelfSigned);
    let asked = tokio::time::timeout(Duration::from_millis(50), second.accept()).await;
    assert!(asked.is_err(), "the second was asked");
}

#[tokio::test]
async fn a_workspace_with_silent_name_servers_leaves_the_places_of_the_others() {
    let client = Client::new(SETTINGS, Arc::new(Silent)).expect("a client");
    let ask = async |workspace, nth: usize| {
        let options = CallOptions {
            timeout_ms: 300,
            workspace,
            ..CallOptions::default()
        };
        let request = get(&format!("https://{nth}.example.com/")).options(options);
        let failed = client.open(request).await.err().expect("no answer");
        failed.reason
    };
    let [busy, other] = [1, 2].map(|nth| Some(WorkspaceId(Uuid::from_u128(nth))));
    let of_busy = join_all((0..20).map(|nth| ask(busy, nth))).await;
    let without_a_place = of_busy.iter().filter(|reason| **reason == Reason::NoPlace);
    assert_eq!(without_a_place.count(), 4, "{of_busy:?}");
    assert_eq!(ask(busy, 20).await, Reason::NoPlace);
    for whom in [other, None] {
        let asked = ask(whom, 21).await;
        assert_eq!(asked, Reason::NameNotResolved, "a place, and no answer");
    }
}
