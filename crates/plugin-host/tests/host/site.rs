// SPDX-License-Identifier: Apache-2.0
//! A plugin that reads the site of a project and holds a key for its own service. The key never goes to the site.

use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::principal::WorkspaceKind;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::outbound::{AllowedHost, Bytes, HttpRequest, Method};
use ever_pinler_plugin_api::settings::{CredentialField, CredentialsSchema};
use ever_pinler_plugin_api::{Capability, EnvVar, HostRule};
use ever_pinler_plugin_host::Registry;
use serde_json::json;
use url::Url;

use crate::support::*;

const PART: &str = "example.reader";
const SITE: &str = "https://shop.example.org/";
const SERVICE: &str = "https://api.example.com/v1";
/// A service the operator runs beside the server, on an address nobody outside reaches.
const RENDERER: (&str, &str) = ("PINLER_READER_RENDERER", "http://renderer:3000");
/// Made up, with characters that look different in an address, in JSON and in a form.
const KEY: &str = r#"Made/Up "Key"+1"#;

ever_pinler_core::contract! {
    /// Sends whatever it is told to, as a plugin with a mistake could.
    trait Reader = "reader" @ 1, Connection {
        /// Sends a request and says how that ended.
        fn send(HttpRequest) -> Said as "send", resend Safe;
    }
}

struct Careless(HostHandle);

#[ever_pinler_core::async_trait]
impl Reader for Careless {
    async fn send(&self, _: &Call, request: HttpRequest) -> Answer<Said> {
        let error = self.0.http()?.send(request).await.err();
        let error = error.expect("the client of these tests reaches nobody");
        let text = format!("{:?}: {}", error.reason, error.log);
        Ok(Said { text })
    }
}

fn started(variables: &[(&str, &str)]) -> (Running, TenantScope) {
    let key = EnvVar::optional("PINLER_READER_KEY", "The key.").secret();
    let field = CredentialField::secret("key", "Key").or_variable("PINLER_READER_KEY");
    let renderer = EnvVar::optional(RENDERER.0, "Where pages are drawn.");
    let hosts = vec![
        HostRule::Named("api.example.com".into()),
        HostRule::InSetting(RENDERER.0.into()),
        HostRule::ProjectSite,
    ];
    let manifest = plugin(PART)
        .env(key)
        .env(renderer)
        .credentials(CredentialsSchema::new(vec![field]))
        .capability(Capability::Http(hosts))
        .capability(Capability::Secrets(vec!["key".into()]));
    let reader = TestPlugin {
        manifest: manifest.provides::<dyn Reader>(),
        register: |registrar| {
            registrar.provide::<dyn Reader>(|host| Ok(Arc::new(Careless(host))));
        },
    };
    let registry = Registry::default().module(module("audits")).plugin(reader);
    let running = start(&registry, variables).expect("a host");
    let scope = running.records.add(WorkspaceKind::Team);
    (running, scope)
}

async fn sends(running: &Running, scope: &TenantScope, request: HttpRequest) -> String {
    let cx = running.context("audits");
    let reader = cx.connected::<dyn Reader>(scope, &part_id(PART)).await;
    let reader = reader.expect("it is built");
    let said = reader.send(&call(), request).await;
    said.expect("an answer").text
}

fn at(address: &str) -> Url {
    Url::parse(address).expect("an address")
}

fn with_body(address: &str, body: impl Into<Vec<u8>>) -> HttpRequest {
    let mut request = HttpRequest::new(Method::Post, at(address));
    request.body = Bytes(body.into());
    request
}

/// The key in each place of a request, in the forms in which a library would write it there.
fn with_the_key(address: &str) -> Vec<(&'static str, HttpRequest)> {
    let mut query = at(address);
    query.query_pairs_mut().append_pair("key", KEY);
    let mut path = at(address);
    path.path_segments_mut().expect("a path").push(KEY);
    let mut login = at(address);
    login.set_password(Some(KEY)).expect("a place for it");
    let form = query.query().unwrap_or_default().to_owned();
    let basic = STANDARD.encode(format!("reader:{KEY}"));
    let reading = || HttpRequest::get(at(address));
    vec![
        ("the query", HttpRequest::get(query)),
        ("the path", HttpRequest::get(path)),
        ("the login in the address", HttpRequest::get(login)),
        ("a header", reading().header("x-key", KEY)),
        (
            "a bearer header",
            reading().header("authorization", format!("Bearer {KEY}")),
        ),
        (
            "a basic header",
            reading().header("Authorization", format!("Basic {basic}")),
        ),
        ("the body", with_body(address, KEY)),
        ("a body in JSON", reading().json(&json!({ "key": KEY }))),
        ("a body of a form", with_body(address, form)),
    ]
}

fn reach_of_the_last_call(running: &Running) -> Option<Vec<AllowedHost>> {
    let calls = running.calls.0.lock().expect("the calls");
    calls.last().expect("a call").clone()
}

#[tokio::test]
async fn a_key_never_goes_to_the_site_of_a_project() {
    let (running, scope) = started(&[("PINLER_READER_KEY", KEY)]);
    for (place, request) in with_the_key(SITE) {
        let refused = sends(&running, &scope, request).await;
        assert!(refused.starts_with("HostNotGranted"), "{place}: {refused}");
        assert!(refused.contains(PART), "{place}: {refused}");
        assert!(refused.contains("carries a secret"), "{place}: {refused}");
        assert!(!refused.contains("Made"), "{place}: {refused}");
    }
    let calls = running.calls.0.lock().expect("the calls").len();
    assert_eq!(calls, 0, "no refused call left");
}

#[tokio::test]
async fn the_key_of_a_workspace_is_kept_from_the_site_as_well() {
    let (running, scope) = started(&[]);
    let own = account(&scope, PART, "own-made-up-key");
    running
        .records
        .change(&scope, PART, |part| part.account = Some(own));
    let request = HttpRequest::get(at(SITE)).header("x-key", "own-made-up-key");
    let refused = sends(&running, &scope, request).await;
    assert!(refused.starts_with("HostNotGranted"), "{refused}");
    let in_the_name = HttpRequest::get(at("https://own-made-up-key.example.org/"));
    let refused = sends(&running, &scope, in_the_name).await;
    assert!(
        refused.contains("a host whose name holds a secret"),
        "{refused}"
    );
    assert!(!refused.contains("own-made-up-key"), "{refused}");
}

#[tokio::test]
async fn the_key_goes_to_the_service_and_no_answer_leads_it_on() {
    let (running, scope) = started(&[("PINLER_READER_KEY", KEY)]);
    for (place, request) in with_the_key(SERVICE) {
        let reached = sends(&running, &scope, request).await;
        assert!(
            reached.starts_with("ConnectionRefused"),
            "{place}: {reached}"
        );
        let hosts = reach_of_the_last_call(&running).expect("only the named hosts");
        let hosts: Vec<_> = hosts.iter().map(|host| host.name.as_str()).collect();
        assert_eq!(hosts, ["api.example.com"], "{place}");
    }
}

#[tokio::test]
async fn the_site_is_read_without_the_key() {
    let (running, scope) = started(&[("PINLER_READER_KEY", KEY)]);
    let request = with_body(SITE, "Make it up").header("accept", "text/html");
    let reached = sends(&running, &scope, request).await;
    assert!(reached.starts_with("ConnectionRefused"), "{reached}");
    assert_eq!(reach_of_the_last_call(&running), None, "any public host");
}

#[tokio::test]
async fn a_service_of_the_operator_is_reached_by_a_call_without_the_key() {
    let (running, scope) = started(&[RENDERER, ("PINLER_READER_KEY", KEY)]);
    let request = HttpRequest::get(at("http://renderer:3000/draw?page=1"));
    let reached = sends(&running, &scope, request).await;
    assert!(reached.starts_with("ConnectionRefused"), "{reached}");
    let hosts = reach_of_the_last_call(&running).expect("the list that says whose host it is");
    let renderer = hosts.iter().find(|host| host.name == "renderer");
    assert!(renderer.expect("the renderer").by_operator);

    let request = HttpRequest::get(at(SITE));
    sends(&running, &scope, request).await;
    assert_eq!(reach_of_the_last_call(&running), None, "any public host");
}
