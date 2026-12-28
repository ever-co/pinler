// SPDX-License-Identifier: Apache-2.0
//! One request to a site: what it carries, its limits, and what a missing answer means.
#![expect(clippy::expect_used, reason = "a test stops where it fails")]

use std::sync::Arc;

use ever_pinler_cms_wire::{AGENT, ANSWER_BYTES, Site, private_hosts, verified};
use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::contract::{Answer, CallError, Failure};
use ever_pinler_core::env::Env;
use ever_pinler_core::name::PluginId;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::outbound::{AllowedHost, HttpRequest, Reason, Redirects};
use ever_pinler_plugin_api::plugin::Verified;
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_publish_target_api::failure::{codes, is_worth_another_try, nothing_was_sent};
use ever_pinler_publish_target_api::{Cms, NOT_PUBLIC, PRIVATE_HOSTS, Step};
use ever_pinler_test_utils::TEST_NOW;
use serde_json::json;
use time::{Duration, OffsetDateTime};

const CMS: Cms<'static> = Cms("WordPress");
const NOT_REACHED: &str = "WordPress at https://example.com could not be reached.";

fn host(address: Option<&str>, setting: Option<&str>, web: &Arc<Recorded>) -> HostHandle {
    let set = setting.map(|value| (PRIVATE_HOSTS.to_owned(), value.to_owned()));
    let set: std::collections::HashMap<String, String> = set.into_iter().collect();
    let env = Env::from_source(set).declared(&[private_hosts()]);
    let clock = Arc::new(FixedClock::at(TEST_NOW));
    let host = HostHandle::builder(PluginId::from_static("test.site"), clock)
        .env(env.expect("the variable"))
        .outbound(Arc::clone(web) as _);
    match address {
        Some(address) => host.credentials([("site", address)]).build(),
        None => host.build(),
    }
}

fn answering(answer: &serde_json::Value) -> Arc<Recorded> {
    let exchange =
        json!({ "name": "the site", "request": { "url": "/blog/posts" }, "answer": answer });
    Arc::new(Recorded::from_files(&[
        &json!({ "exchanges": [exchange] }).to_string()
    ]))
}

fn within(seconds: i64) -> OffsetDateTime {
    TEST_NOW + Duration::seconds(seconds)
}

async fn ask(web: &Arc<Recorded>, step: &Step, deadline: OffsetDateTime) -> Answer<u16> {
    let host = host(Some("https://example.com/blog"), None, web);
    let site = Site::new(&host, CMS, "Enter a key.").expect("a site");
    let request = HttpRequest::get(site.route("posts?slug=a%2Fb").expect("a route"));
    let answer = site.ask(deadline, step, request).await?;
    Ok(answer.status)
}

#[tokio::test]
async fn a_request_keeps_the_folder_of_the_site_and_the_old_limits() {
    let web = answering(&json!({ "json": [] }));
    assert_eq!(ask(&web, &Step::Create, within(60)).await, Ok(200));
    assert_eq!(ask(&web, &Step::Create, within(7)).await, Ok(200));
    let asked = web.asked();
    let first = &asked[0];
    assert_eq!(
        first.url.as_str(),
        "https://example.com/blog/posts?slug=a%2Fb"
    );
    assert_eq!(first.headers, [("user-agent".to_owned(), AGENT.to_owned())]);
    assert_eq!(first.options.timeout_ms, 20_000);
    assert_eq!(first.options.max_bytes, ANSWER_BYTES);
    assert_eq!(ANSWER_BYTES, 2_000_000);
    assert_eq!(first.options.redirects, Redirects::Return);
    assert_eq!(first.options.allowed_hosts, None);
    assert!(!first.options.private_network);
    assert_eq!(
        asked[1].options.timeout_ms, 7_000,
        "the caller has no more time"
    );
}

#[tokio::test]
async fn nothing_is_sent_once_the_caller_stopped_waiting() {
    let web = answering(&json!({ "json": [] }));
    let error = ask(&web, &Step::Create, TEST_NOW).await.expect_err("late");
    assert_eq!(error.code, codes::DEADLINE_PASSED);
    assert_eq!(error.person.as_deref(), Some(NOT_REACHED));
    assert!(nothing_was_sent(&error) && web.asked().is_empty());
}

/// Only a new post is unknown afterwards. Everything else may be asked for again.
#[tokio::test]
async fn a_missing_answer_says_whether_the_site_can_have_the_request() {
    let not_sent = [
        Reason::NameNotFound,
        Reason::NameNotResolved,
        Reason::ConnectionRefused,
        Reason::ConnectionTimedOut,
        Reason::CertificateExpired,
        Reason::PortNotAllowed,
    ];
    let maybe_sent = [
        Reason::ConnectionClosed,
        Reason::TimedOut,
        Reason::TooLarge,
        Reason::Other,
    ];
    for reason in not_sent.into_iter().chain(maybe_sent) {
        let web = answering(&json!({ "reason": reason }));
        let is_sent = maybe_sent.contains(&reason);
        for step in [Step::Create, Step::Update] {
            let error = ask(&web, &step, within(60)).await.expect_err("no answer");
            assert_eq!(error.person.as_deref(), Some(NOT_REACHED), "{reason:?}");
            assert_eq!(nothing_was_sent(&error), !is_sent, "{reason:?}");
            let code = match (is_sent, &step) {
                (false, _) => codes::NOT_REACHED,
                (true, Step::Create) => CallError::ANSWER_LOST,
                _ => codes::NO_ANSWER,
            };
            assert_eq!(
                (error.kind, &*error.code),
                (Failure::Retry, code),
                "{reason:?}"
            );
        }
    }
    let web = answering(&json!({ "reason": Reason::AddressNotPublic }));
    let error = ask(&web, &Step::Create, within(60)).await;
    let error = error.expect_err("a private address");
    assert_eq!(
        (error.kind, &*error.code),
        (Failure::Permanent, codes::NOT_PUBLIC)
    );
    assert_eq!(error.person.as_deref(), Some(NOT_PUBLIC));
    let web = answering(&json!({ "reason": Reason::HostNotGranted }));
    let error = ask(&web, &Step::Create, within(60)).await;
    let error = error.expect_err("not granted");
    assert_eq!(
        (error.kind, &*error.code),
        (Failure::Halt, codes::HOST_NOT_GRANTED)
    );
    assert!(nothing_was_sent(&error));
}

#[tokio::test]
async fn an_answer_that_is_no_json_is_read_as_nothing() {
    let web = answering(&json!({ "text": "<h1>Welcome</h1>" }));
    let host = host(Some("https://example.com/blog/"), None, &web);
    let site = Site::new(&host, CMS, "Enter a key.").expect("a site");
    assert_eq!(site.address(), "https://example.com/blog");
    let request = HttpRequest::get(site.route("posts").expect("a route"));
    let answer = site.ask(within(60), &Step::ReadPosts, request).await;
    let answer = answer.expect("an answer");
    assert!(answer.body.is_null());
    assert_eq!(
        format!("{answer:?}"),
        "SiteAnswer(200)",
        "never what it said"
    );
}

#[tokio::test]
async fn a_header_can_hold_a_count() {
    let headers = json!({ "X-WP-Total": " 12 ", "x-other": "many" });
    let web = answering(&json!({ "json": [], "headers": headers }));
    let host = host(Some("https://example.com/blog"), None, &web);
    let site = Site::new(&host, CMS, "Enter a key.").expect("a site");
    let request = HttpRequest::get(site.route("posts").expect("a route"));
    let answer = site.ask(within(60), &Step::ReadPosts, request).await;
    let answer = answer.expect("an answer");
    assert_eq!(answer.count("x-wp-total"), Some(12));
    assert_eq!(answer.count("x-other"), None);
    assert_eq!(answer.count("x-missing"), None);
}

/// `true` and nothing else opens the network of the installation, for the host of each request alone.
#[tokio::test]
async fn the_operator_opens_private_addresses() {
    let web = answering(&json!({ "json": [] }));
    let address = "http://10.0.0.7:8080/blog";
    let sentence = "The site address must start with https://.";
    for setting in [None, Some("false"), Some("1"), Some("TRUE")] {
        let site = Site::new(&host(Some(address), setting, &web), CMS, "Enter a key.");
        let error = site.expect_err("plain HTTP");
        assert_eq!(error.code, codes::BAD_ADDRESS, "{setting:?}");
        assert_eq!(error.person.as_deref(), Some(sentence), "{setting:?}");
    }
    let site = Site::new(
        &host(Some(address), Some("true"), &web),
        CMS,
        "Enter a key.",
    );
    let site = site.expect("a site");
    let request = HttpRequest::get(site.route("posts").expect("a route"));
    let answer = site.ask(within(60), &Step::ReadPosts, request).await;
    assert!(answer.is_ok());
    let opened = AllowedHost {
        name: "10.0.0.7".to_owned(),
        below: false,
        by_operator: true,
    };
    assert_eq!(web.asked()[0].options.allowed_hosts, Some(vec![opened]));
}

#[test]
fn an_account_without_an_address_says_what_to_enter() {
    let web = Arc::new(Recorded::default());
    let error = Site::new(&host(None, None, &web), CMS, "Enter a key.");
    let error = error.expect_err("no address");
    assert_eq!(error.code, codes::SIGN_IN_INCOMPLETE);
    assert_eq!(error.person.as_deref(), Some("Enter a key."));
}

/// Without the grant the plugin stops, and says so to the operator.
#[tokio::test]
async fn a_plugin_without_the_grant_asks_nothing() {
    let clock = Arc::new(FixedClock::at(TEST_NOW));
    let host = HostHandle::builder(PluginId::from_static("test.site"), clock)
        .credentials([("site", "https://example.com")])
        .build();
    let site = Site::new(&host, CMS, "Enter a key.").expect("a site");
    let request = HttpRequest::get(site.route("posts").expect("a route"));
    let answer = site.ask(within(60), &Step::ReadPosts, request).await;
    let error = answer.expect_err("no grant");
    assert_eq!((error.kind, &*error.code), (Failure::Halt, "not_granted"));
}

#[test]
fn a_site_that_cannot_be_asked_now_refuses_nobody() {
    let sentence = |text: &str| text.to_owned();
    let works = Verified::Works {
        note: Some(sentence("It works.")),
    };
    assert_eq!(verified(Ok(Ok(sentence("It works.")))), Ok(works));
    let refused = |text| {
        Ok(Verified::Refused {
            sentence: sentence(text),
        })
    };
    assert_eq!(
        verified(Ok(Err(sentence("It may not.")))),
        refused("It may not.")
    );
    let error = CMS.sign_in_incomplete("Enter a key.");
    assert_eq!(verified(Err(error)), refused("Enter a key."));
    let busy = CMS.refused(503, &Step::ReadSite, None);
    let answer = verified(Err(busy)).expect_err("later");
    assert!(is_worth_another_try(&answer));
}
