// SPDX-License-Identifier: Apache-2.0
//! The plugin against a made-up site: the client of the host is replaced by one that keeps each request and answers
//! what the test asks, so nothing leaves the machine. The guarded client has its own tests for addresses and time.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_core::capability::{Capability, HostRule};
use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::contract::{Call, CallError, Failure};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::outbound::{
    BodyReader, CallOptions, HttpRequest, HttpStream, LeadsTo, Method, Outbound, OutboundError,
    Reason, Redirects,
};
use ever_pinler_plugin_api::plugin::{Plugin, Registrar, registration_problems};
use ever_pinler_plugin_webhooks_http::{PRIVATE_HOSTS, WebhooksHttp};
use ever_pinler_test_utils::{TEST_NOW, call_in, two_workspaces};
use ever_pinler_webhook_delivery_api::failure::{self, codes};
use ever_pinler_webhook_delivery_api::testing::conformance::{self, Arrived, Bench, SiteAnswer};
use ever_pinler_webhook_delivery_api::{
    Delivery, DeliveryId, EventName, Look, Looked, WebhookDelivery, WebhookSecret,
};
use time::Duration;
use url::Url;

const SITE: &str = "https://hooks.site.test/pinler";

#[derive(Default)]
struct Site {
    next: Mutex<Option<Next>>,
    asked: Mutex<Vec<HttpRequest>>,
    leads_to: Mutex<Option<Result<LeadsTo, Reason>>>,
}

#[derive(Debug, Clone, Copy)]
enum Next {
    Answer(SiteAnswer),
    Fail(Reason),
}

fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Nothing;

#[async_trait]
impl BodyReader for Nothing {
    async fn next(&mut self) -> Result<Option<Vec<u8>>, OutboundError> {
        Ok(None)
    }
}

#[async_trait]
impl Outbound for Site {
    async fn open(&self, request: HttpRequest) -> Result<HttpStream, OutboundError> {
        let next = held(&self.next).take();
        let next = next.unwrap_or(Next::Answer(SiteAnswer::Status(204)));
        let url = request.url.clone();
        let failure = |reason| OutboundError::new(reason, "hooks.site.test: made up");
        match next {
            Next::Fail(reason) => Err(failure(reason)),
            Next::Answer(SiteAnswer::Unreachable) => Err(failure(Reason::ConnectionRefused)),
            Next::Answer(SiteAnswer::Silent) => {
                held(&self.asked).push(request);
                Err(failure(Reason::TimedOut))
            }
            Next::Answer(SiteAnswer::Status(status)) => {
                held(&self.asked).push(request);
                Ok(HttpStream {
                    status,
                    url,
                    headers: Vec::new(),
                    body: Box::new(Nothing),
                })
            }
        }
    }

    async fn text_records(&self, _: &str) -> Result<Vec<String>, OutboundError> {
        Ok(Vec::new())
    }

    async fn look_up(&self, _: &Url, options: &CallOptions) -> Result<LeadsTo, OutboundError> {
        assert_eq!(options.allowed_hosts, None, "it grants itself nothing");
        let leads_to = held(&self.leads_to).unwrap_or(Ok(LeadsTo::Public));
        leads_to.map_err(|reason| OutboundError::new(reason, "hooks.site.test: made up"))
    }
}

struct HttpBench {
    site: Arc<Site>,
    delivery: Arc<dyn WebhookDelivery>,
}

impl HttpBench {
    fn new() -> Self {
        let site = Arc::new(Site::default());
        let delivery = provider(site.clone());
        Self { site, delivery }
    }

    fn asked(&self) -> Vec<HttpRequest> {
        held(&self.site.asked).clone()
    }

    fn fail_next(&self, reason: Reason) {
        *held(&self.site.next) = Some(Next::Fail(reason));
    }
}

fn provider(site: Arc<Site>) -> Arc<dyn WebhookDelivery> {
    let id = WebhooksHttp.manifest().id;
    let host = HostHandle::builder(id, Arc::new(FixedClock::at(TEST_NOW)))
        .outbound(site)
        .build();
    let mut registrar = Registrar::default();
    WebhooksHttp.register(&mut registrar);
    let registration = registrar.into_registrations().remove(0);
    let contract = (registration.factory)(host).expect("the provider");
    contract
        .get::<dyn WebhookDelivery>()
        .expect("a webhook delivery")
}

#[async_trait]
impl Bench for HttpBench {
    fn delivery(&self) -> Arc<dyn WebhookDelivery> {
        self.delivery.clone()
    }

    fn site(&self) -> Url {
        Url::parse(SITE).expect("an address")
    }

    fn answer_next(&self, answer: SiteAnswer) {
        *held(&self.site.next) = Some(Next::Answer(answer));
    }

    async fn arrived(&self) -> Vec<Arrived> {
        let asked = self.asked().into_iter();
        let arrived = asked.map(|request| Arrived {
            url: request.url,
            headers: request.headers,
            body: String::from_utf8(request.body.0).expect("a body in UTF-8"),
        });
        arrived.collect()
    }
}

fn call() -> Call {
    let [acme, _] = two_workspaces();
    call_in(&acme)
}

fn delivery(url: &str) -> Delivery {
    let id = DeliveryId::new("0195a000-0000-7000-8000-00000000d002").expect("an id");
    let event = EventName::new("article.unpublished").expect("a name");
    let url = Url::parse(url).expect("an address");
    let body = r#"{"id":"0195a000-0000-7000-8000-000000000001","kind":"news","slug":"first-light","url":null,"revision":3}"#;
    let secret = WebhookSecret::from_key(&[7; 32]);
    let signed = Delivery::sign(id, event, url, body.to_owned(), &secret, TEST_NOW);
    signed.expect("a signed delivery")
}

#[tokio::test]
async fn it_keeps_the_rules_of_webhook_delivery() {
    conformance::provider(&HttpBench::new()).await;
}

#[tokio::test]
async fn it_posts_waits_ten_seconds_and_follows_no_redirect() {
    let bench = HttpBench::new();
    let answer = bench.delivery.deliver(&call(), delivery(SITE)).await;
    assert!(answer.expect("an answer").delivered());
    let asked = bench.asked();
    assert_eq!(asked.len(), 1);
    let request = &asked[0];
    assert_eq!(request.method, Method::Post);
    assert_eq!(request.options.timeout_ms, 10_000);
    assert_eq!(request.options.redirects, Redirects::Return);
    assert_eq!(request.options.allowed_hosts, None);
    assert!(!request.options.private_network);
}

#[tokio::test]
async fn a_caller_with_less_time_waits_less() {
    let bench = HttpBench::new();
    let soon = Call {
        deadline: TEST_NOW + Duration::seconds(3),
        ..call()
    };
    let answer = bench.delivery.deliver(&soon, delivery(SITE)).await;
    assert!(answer.expect("an answer").delivered());
    assert_eq!(bench.asked()[0].options.timeout_ms, 3_000);
}

#[tokio::test]
async fn a_private_address_is_refused_with_the_sentence_of_the_first_release() {
    let bench = HttpBench::new();
    bench.fail_next(Reason::AddressNotPublic);
    let error = bench
        .delivery
        .deliver(&call(), delivery("http://10.0.0.8/hook"))
        .await;
    let error = error.expect_err("refused");
    assert_eq!(error.kind, Failure::Retry);
    assert_eq!(&*error.code, codes::NOT_PUBLIC);
    assert_eq!(
        error.person.as_deref(),
        Some("The site must resolve exclusively to public internet addresses.")
    );
}

#[tokio::test]
async fn an_address_is_looked_up_and_nothing_is_sent() {
    let bench = HttpBench::new();
    let look = |found| {
        *held(&bench.site.leads_to) = Some(found);
        let url = Url::parse(SITE).expect("an address");
        let delivery = bench.delivery.clone();
        async move { delivery.look(&call(), Look { url }).await }
    };
    let public = look(Ok(LeadsTo::Public)).await;
    assert_eq!(public, Ok(Looked { inside: false }));
    let opened = look(Ok(LeadsTo::OwnNetwork)).await;
    assert_eq!(opened, Ok(Looked { inside: true }));
    let refused = look(Err(Reason::AddressNotPublic)).await;
    let refused = refused.expect_err("refused");
    assert_eq!(&*refused.code, codes::NOT_PUBLIC);
    assert_eq!(refused.person.as_deref(), Some(failure::NOT_PUBLIC));
    let unknown = look(Err(Reason::NameNotFound)).await;
    let unknown = unknown.expect_err("no such name");
    assert_eq!(&*unknown.code, codes::NOT_REACHED);
    assert_eq!(bench.asked(), []);
}

#[tokio::test]
async fn an_address_of_the_own_network_goes_to_the_client_of_the_host_which_decides() {
    let bench = HttpBench::new();
    let intranet = delivery("http://Hooks.Intranet.test:8080/in");
    let answer = bench.delivery.deliver(&call(), intranet).await;
    assert!(answer.expect("an answer").delivered());
    let asked = &bench.asked()[0];
    assert_eq!(asked.url.as_str(), "http://hooks.intranet.test:8080/in");
    assert_eq!(
        asked.options.allowed_hosts, None,
        "it grants itself nothing"
    );
    assert!(!asked.options.private_network);
}

#[tokio::test]
async fn a_host_that_was_not_granted_is_not_asked_again() {
    let bench = HttpBench::new();
    bench.fail_next(Reason::HostNotGranted);
    let refused = bench.delivery.deliver(&call(), delivery(SITE)).await;
    let refused = refused.expect_err("refused");
    assert_ne!(refused.kind, Failure::Retry, "{}", refused.log);
}

#[tokio::test]
async fn every_failure_of_the_client_says_why_in_the_old_words() {
    let not_reached = Some(failure::NOT_REACHED);
    let no_answer = failure::no_answer();
    let cases: [(Reason, Failure, &str, Option<&str>); 9] = [
        (
            Reason::TimedOut,
            Failure::Retry,
            codes::NO_ANSWER,
            Some(&no_answer),
        ),
        (
            Reason::ConnectionTimedOut,
            Failure::Retry,
            codes::NO_ANSWER,
            Some(&no_answer),
        ),
        (
            Reason::ConnectionRefused,
            Failure::Retry,
            codes::NOT_REACHED,
            not_reached,
        ),
        (
            Reason::ConnectionClosed,
            Failure::Retry,
            codes::NOT_REACHED,
            not_reached,
        ),
        (
            Reason::NameNotFound,
            Failure::Retry,
            codes::NOT_REACHED,
            not_reached,
        ),
        (
            Reason::CertificateExpired,
            Failure::Retry,
            codes::NOT_REACHED,
            not_reached,
        ),
        (
            Reason::SchemeNotAllowed,
            Failure::Permanent,
            codes::NOT_REACHED,
            not_reached,
        ),
        (
            Reason::RequestNotValid,
            Failure::Permanent,
            codes::BAD_DELIVERY,
            None,
        ),
        (
            Reason::HostNotGranted,
            Failure::Halt,
            "host_not_granted",
            None,
        ),
    ];
    for (reason, kind, code, person) in cases {
        let bench = HttpBench::new();
        bench.fail_next(reason);
        let error: CallError = bench
            .delivery
            .deliver(&call(), delivery(SITE))
            .await
            .expect_err("no answer");
        assert_eq!((error.kind, &*error.code), (kind, code), "{reason:?}");
        assert_eq!(error.person.as_deref(), person, "{reason:?}");
    }
}

#[test]
fn the_body_is_never_printed() {
    let printed = format!("{:?}", delivery(SITE));
    assert!(!printed.contains("first-light"), "{printed}");
    assert!(printed.contains("hooks.site.test"), "{printed}");
}

#[test]
fn the_plugin_declares_what_it_reads_and_where_it_calls() {
    let plugin = WebhooksHttp;
    let manifest: Manifest = plugin.manifest();
    assert_eq!(
        manifest.problems(&Version::new(0, 1, 0)),
        Vec::<String>::new()
    );
    assert_eq!(registration_problems(&plugin), Vec::<String>::new());
    let names: Vec<&str> = manifest
        .env
        .iter()
        .map(|variable| variable.name.as_str())
        .collect();
    assert_eq!(names, [PRIVATE_HOSTS]);
    assert!(manifest.env.iter().all(|variable| !variable.secret));
    assert_eq!(
        manifest.capabilities,
        [Capability::Http(vec![
            HostRule::ProjectSite,
            HostRule::PrivateSiteWhen(PRIVATE_HOSTS.to_owned()),
        ])]
    );
}
