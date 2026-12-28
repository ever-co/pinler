// SPDX-License-Identifier: Apache-2.0
//! What is sent, what is read, and what an error says about a request that may have arrived.

use std::io::Write as _;
use std::time::Duration;

use ever_pinler_fetch::{Client, Outbound as _, OutboundError, Reason};
use ever_pinler_plugin_api::outbound::{CallOptions, HttpAnswer, HttpRequest, Method, Redirects};
use flate2::Compression;
use flate2::write::GzEncoder;
use tokio::io::AsyncWriteExt as _;
use url::Url;

use crate::support::{Site, answer, client_of, get, listen, read_request, serve};

fn site_at(port: u16) -> Client {
    client_of(&format!("shop.test=127.0.0.1:{port}"))
}

async fn ask(answer: Vec<u8>, request: HttpRequest) -> Result<HttpAnswer, OutboundError> {
    let site = Site::answering(vec![answer]).await;
    site_at(site.port).send(request).await
}

fn post(address: &str) -> HttpRequest {
    let request = HttpRequest::new(Method::Post, Url::parse(address).expect("an address"));
    request.json(&"hello".into())
}

fn within(milliseconds: u64) -> CallOptions {
    CallOptions {
        timeout_ms: milliseconds,
        ..CallOptions::default()
    }
}

fn with(redirects: Redirects) -> CallOptions {
    CallOptions {
        redirects,
        ..CallOptions::default()
    }
}

fn packed(body: &[u8]) -> Vec<u8> {
    let mut packed = GzEncoder::new(Vec::new(), Compression::best());
    packed.write_all(body).expect("bytes");
    packed.finish().expect("bytes")
}

#[tokio::test]
async fn a_request_is_sent_as_its_caller_wrote_it() {
    let site = Site::answering(vec![answer("200 OK", "")]).await;
    let request = post("http://shop.test/search?q=a%20b#top")
        .header("X-Shop-Key", "made-up")
        .header("host", "inside.example.com")
        .header("connection", "x-shop-key")
        .header("content-length", "100");
    site_at(site.port).send(request).await.expect("an answer");
    let sent = [
        "POST /search?q=a%20b HTTP/1.1",
        "host: shop.test",
        "connection: close",
        "content-type: application/json",
        "x-shop-key: made-up",
        "user-agent: EverPinler/0.1",
        "accept: */*",
        "accept-language: *",
        "accept-encoding: br, gzip",
        "content-length: 7",
        "",
        "\"hello\"",
    ];
    assert_eq!(site.seen(), [sent.join("\r\n")]);
}

#[tokio::test]
async fn a_caller_may_name_itself_and_sends_no_body_as_an_empty_one() {
    let site = Site::answering(vec![answer("200 OK", "")]).await;
    let url = Url::parse("http://shop.test:8080").expect("an address");
    let request = HttpRequest::new(Method::Put, url).header("User-Agent", "a browser");
    site_at(site.port).send(request).await.expect("an answer");
    let sent = site.seen().remove(0);
    let start = "PUT / HTTP/1.1\r\nhost: shop.test:8080\r\n";
    assert!(sent.starts_with(start), "{sent}");
    assert!(sent.contains("user-agent: a browser\r\n"), "{sent}");
    assert!(sent.contains("content-length: 0\r\n"), "{sent}");
    assert!(!sent.contains("EverPinler"), "{sent}");
}

#[tokio::test]
async fn a_header_that_cannot_be_sent_stops_the_call_before_it_starts() {
    let (listener, port) = listen().await;
    for (name, value) in [("x-key", "made-up\r\nhost: other"), ("x key", "made-up")] {
        let request = get("http://shop.test/").header(name, value);
        let refused = site_at(port).send(request).await.expect_err(name);
        assert_eq!(refused.reason, Reason::RequestNotValid);
        assert!(refused.log.contains(name), "{refused}");
        assert!(!refused.log.contains("made-up"), "{refused}");
    }
    let none = tokio::time::timeout(Duration::from_millis(50), listener.accept()).await;
    assert!(none.is_err(), "nothing connected");
}

#[tokio::test]
async fn headers_are_read_as_they_came() {
    let head = b"HTTP/1.1 418 Teapot\r\nSet-Cookie: a=1\r\nset-cookie: b=2\r\nx-old: caf\xe9\r\n\
        x-new: caf\xc3\xa9\r\nno header: at all\r\n\r\n";
    let found = ask(head.to_vec(), get("http://shop.test/")).await;
    let found = found.expect("an answer");
    assert_eq!(found.status, 418);
    let pairs = found.headers.iter();
    let pairs: Vec<(&str, &str)> = pairs
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    let expected = [
        ("set-cookie", "a=1"),
        ("set-cookie", "b=2"),
        ("x-old", "café"),
        ("x-new", "café"),
    ];
    assert_eq!(pairs, expected);
}

#[tokio::test]
async fn a_packed_body_is_unpacked_and_counted_unpacked() {
    let body = vec![b'a'; 100_000];
    let packed = packed(&body);
    assert!(packed.len() < 1_000);
    let head = "200 OK\r\ncontent-encoding: gzip";
    let found = ask(answer(head, &packed), get("http://shop.test/")).await;
    assert_eq!(found.expect("an answer").body.0, body);

    let options = CallOptions {
        max_bytes: 10_000,
        ..CallOptions::default()
    };
    let request = get("http://shop.test/").options(options);
    let refused = ask(answer(head, &packed), request.clone()).await;
    let refused = refused.expect_err("it is longer unpacked");
    assert_eq!(refused.reason, Reason::TooLarge);
    let words = "The site answered with more than 10000 bytes.";
    assert!(refused.log.contains(words), "{refused}");

    let exact = ask(answer("200 OK", vec![b'a'; 10_000]), request).await;
    assert_eq!(exact.expect("it fits").body.0.len(), 10_000);

    let broken = ask(answer(head, "no such thing"), get("http://shop.test/")).await;
    assert_eq!(broken.expect_err("it is broken").reason, Reason::Other);
}

#[tokio::test]
async fn an_answer_without_a_body_may_say_how_it_would_be_packed() {
    let url = Url::parse("http://shop.test/").expect("an address");
    let head = "200 OK\r\ncontent-encoding: gzip\r\ncontent-length: 5000";
    let found = ask(answer(head, ""), HttpRequest::new(Method::Head, url)).await;
    let found = found.expect("an answer");
    assert_eq!(found.header("content-length"), Some("5000"));
    let head = "304 Not Modified\r\ncontent-encoding: br";
    let found = ask(answer(head, ""), get("http://shop.test/")).await;
    assert_eq!(found.expect("an answer").status, 304);
}

#[tokio::test]
async fn redirects_are_followed_to_the_address_that_answers() {
    let site = Site::answering(vec![
        answer("301 Moved\r\nlocation: /new", "moved"),
        answer("302 Found\r\nlocation: http://www.test/last", "found"),
        answer("200 OK", "here"),
    ])
    .await;
    let port = site.port;
    let client = client_of(&format!(
        "shop.test=127.0.0.1:{port}, www.test=127.0.0.1:{port}"
    ));
    let request = get("http://shop.test/old")
        .options(with(Redirects::Follow(2)))
        .header("authorization", "made-up");
    let found = client.send(request).await.expect("an answer");
    assert_eq!(found.text(), "here");
    assert_eq!(found.url.as_str(), "http://www.test/last");
    let has_key = |sent: &String| sent.contains("authorization: made-up");
    let keys: Vec<bool> = site.seen().iter().map(has_key).collect();
    assert_eq!(keys, [true, true, false]);
}

#[tokio::test]
async fn a_redirect_is_an_answer_unless_the_call_says_more() {
    let moved = || answer("308 Moved\r\nlocation: /new", "moved");
    let found = ask(moved(), get("http://shop.test/")).await;
    let found = found.expect("an answer");
    assert_eq!(found.status, 308);
    assert_eq!(found.header("location"), Some("/new"));
    let request = get("http://shop.test/").options(with(Redirects::Refuse));
    let refused = ask(moved(), request).await.expect_err("refused");
    assert_eq!(refused.reason, Reason::RedirectRefused);
}

/// What an error says decides whether a post is sent twice.
#[tokio::test]
async fn an_error_says_whether_the_request_may_have_left() {
    let reason = |found: Result<HttpAnswer, OutboundError>| found.expect_err("no answer").reason;
    let (listener, unused) = listen().await;
    drop(listener);
    let refused = site_at(unused).send(post("http://shop.test/")).await;
    assert_eq!(reason(refused), Reason::ConnectionRefused);

    let closing = serve(|wire| async move { drop(wire) }).await;
    let closed = site_at(closing).send(post("https://shop.test/")).await;
    assert_eq!(reason(closed), Reason::ConnectionRefused);

    let silent = serve(|wire| async move {
        tokio::time::sleep(Duration::from_secs(30)).await;
        drop(wire);
    });
    let request = post("https://shop.test/").options(within(200));
    let late = site_at(silent.await).send(request).await;
    assert_eq!(reason(late), Reason::ConnectionTimedOut);

    let silent = serve(|mut wire| async move {
        read_request(&mut wire).await;
        tokio::time::sleep(Duration::from_secs(30)).await;
    });
    let request = post("http://shop.test/").options(within(200));
    let late = site_at(silent.await).send(request).await;
    assert_eq!(reason(late), Reason::TimedOut);

    let closing = serve(|mut wire| async move {
        read_request(&mut wire).await;
    });
    let closed = site_at(closing.await).send(post("http://shop.test/")).await;
    assert_eq!(reason(closed), Reason::ConnectionClosed);

    let noise = b"what do you want?\r\n\r\n".to_vec();
    let noise = ask(noise, post("http://shop.test/")).await;
    assert_eq!(reason(noise), Reason::Other);
}

#[tokio::test]
async fn half_a_body_is_no_answer() {
    const HALF: &[u8] = b"HTTP/1.1 200 OK\r\ncontent-length: 10\r\n\r\nhalf";
    let found = ask(HALF.to_vec(), get("http://shop.test/")).await;
    let reason = found.expect_err("half an answer").reason;
    assert_eq!(reason, Reason::ConnectionClosed);

    let stalled = serve(|mut wire| async move {
        read_request(&mut wire).await;
        wire.write_all(HALF).await.expect("an open connection");
        tokio::time::sleep(Duration::from_secs(30)).await;
    });
    let client = site_at(stalled.await);
    let request = get("http://shop.test/").options(within(300));
    let mut found = client.open(request).await.expect("a head");
    assert_eq!(found.status, 200);
    let first = found.body.next().await.expect("a piece");
    assert_eq!(first.as_deref(), Some(b"half".as_slice()));
    let late = found.body.next().await.expect_err("nothing more comes");
    assert_eq!(late.reason, Reason::TimedOut);
}

#[tokio::test]
async fn a_post_that_was_answered_is_never_called_unsent() {
    let (listener, unused) = listen().await;
    drop(listener);
    let accepted = format!("303 See Other\r\nlocation: http://next.test:{unused}/");
    let site = Site::answering(vec![answer(&accepted, "")]).await;
    let client = client_of(&format!(
        "shop.test=127.0.0.1:{}, next.test=127.0.0.1",
        site.port
    ));
    let request = post("http://shop.test/").options(with(Redirects::Follow(1)));
    let lost = client
        .send(request)
        .await
        .expect_err("nobody listens there");
    assert_eq!(lost.reason, Reason::ConnectionClosed);
}
