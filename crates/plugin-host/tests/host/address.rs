// SPDX-License-Identifier: Apache-2.0
//! A service whose address a workspace can set, and whose key can be the operator's. The key never goes to a host the
//! workspace chose.

use std::sync::Arc;

use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::principal::WorkspaceKind;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::manifest::{Layer, Manifest};
use ever_pinler_plugin_api::outbound::HttpRequest;
use ever_pinler_plugin_api::settings::{CredentialField, CredentialsSchema, Field};
use ever_pinler_plugin_api::{Capability, EnvVar, HostRule};
use ever_pinler_plugin_host::Registry;
use serde_json::json;
use url::Url;

use crate::support::*;

const SERVICE: &str = "https://api.example.com/v1";
const OWN_SERVER: &str = "https://collector.example.net/v1";
const PART: &str = "example.model";

ever_pinler_core::contract! {
    /// A service at an address.
    trait Writer = "writer" @ 1, Connection {
        /// Calls an address and says how that ended.
        fn ask(Said) -> Said as "ask", resend Safe;
    }
}

struct Client(HostHandle);

#[ever_pinler_core::async_trait]
impl Writer for Client {
    async fn ask(&self, _: &Call, input: Said) -> Answer<Said> {
        let url = Url::parse(&input.text).expect("an address");
        let error = self.0.http()?.send(HttpRequest::get(url)).await.err();
        let error = error.expect("the client of these tests reaches nobody");
        let text = format!("{:?}: {}", error.reason, error.log);
        Ok(Said { text })
    }
}

fn service(manifest: Manifest) -> TestPlugin {
    let address = Field::text("address", "Address").default(SERVICE);
    let hosts = vec![HostRule::InSetting("address".into())];
    let manifest = manifest
        .settings(vec![address])
        .capability(Capability::Http(hosts));
    TestPlugin {
        manifest: manifest.provides::<dyn Writer>(),
        register: |registrar| {
            registrar.provide::<dyn Writer>(|host| Ok(Arc::new(Client(host))));
        },
    }
}

fn with_key() -> Manifest {
    let key = EnvVar::optional("PINLER_MODEL_KEY", "The key.").secret();
    let account = vec![CredentialField::secret("key", "Key").or_variable("PINLER_MODEL_KEY")];
    plugin(PART)
        .env(key)
        .credentials(CredentialsSchema::new(account))
        .capability(Capability::Secrets(vec!["key".into()]))
}

fn started(manifest: Manifest, variables: &[(&str, &str)]) -> (Running, TenantScope) {
    let registry = Registry::default()
        .module(module("writing"))
        .plugin(service(manifest));
    let running = start(&registry, variables).expect("a host");
    let scope = running.records.add(WorkspaceKind::Team);
    (running, scope)
}

fn set_address(running: &Running, scope: &TenantScope, address: &str) {
    running.records.change(scope, PART, |part| {
        part.settings.insert("address".to_owned(), json!(address));
    });
}

async fn asks(running: &Running, scope: &TenantScope, address: &str) -> String {
    let cx = running.context("writing");
    let writer = cx.connected::<dyn Writer>(scope, &part_id(PART)).await;
    let text = address.to_owned();
    let writer = writer.expect("it is built");
    let said = writer.ask(&call(), Said { text }).await;
    said.expect("an answer").text
}

#[tokio::test]
async fn the_operators_key_never_goes_to_a_host_the_workspace_chose() {
    let (running, scope) = started(with_key(), &[("PINLER_MODEL_KEY", "operators-key")]);
    let reached = asks(&running, &scope, SERVICE).await;
    assert!(reached.starts_with("ConnectionRefused"), "{reached}");
    let called_for = *running.calls.2.lock().expect("a workspace");
    assert_eq!(
        called_for,
        Some(scope.workspace()),
        "it takes its own share"
    );

    set_address(&running, &scope, OWN_SERVER);
    let refused = asks(&running, &scope, OWN_SERVER).await;
    assert!(refused.starts_with("HostNotGranted"), "{refused}");
    assert!(
        refused.contains("the workspace chose this host in address"),
        "{refused}"
    );
    assert!(refused.contains("a secret of the operator"), "{refused}");
    let calls = running.calls.0.lock().expect("the calls").len();
    assert_eq!(calls, 1, "the refused call never left");

    let own = account(&scope, PART, "own-key");
    running
        .records
        .change(&scope, PART, |part| part.account = Some(own));
    let reached = asks(&running, &scope, OWN_SERVER).await;
    assert!(reached.starts_with("ConnectionRefused"), "{reached}");
}

#[tokio::test]
async fn another_secret_of_the_operator_counts_also_beside_an_account_of_the_workspace() {
    let client = EnvVar::optional("PINLER_MODEL_CLIENT", "The client.").secret();
    let mut manifest = with_key().env(client);
    manifest.capabilities = vec![Capability::Secrets(vec![
        "key".into(),
        "PINLER_MODEL_CLIENT".into(),
    ])];
    for (variables, outcome) in [
        (
            &[("PINLER_MODEL_CLIENT", "operators-client")][..],
            "HostNotGranted",
        ),
        (&[][..], "ConnectionRefused"),
    ] {
        let (running, scope) = started(manifest.clone(), variables);
        let own = account(&scope, PART, "own-key");
        running
            .records
            .change(&scope, PART, |part| part.account = Some(own));
        set_address(&running, &scope, OWN_SERVER);
        let ended = asks(&running, &scope, OWN_SERVER).await;
        assert!(ended.starts_with(outcome), "{ended}");
    }
}

#[tokio::test]
async fn a_plugin_without_any_secret_calls_the_host_the_workspace_chose() {
    let (running, scope) = started(plugin(PART), &[]);
    set_address(&running, &scope, OWN_SERVER);
    let reached = asks(&running, &scope, OWN_SERVER).await;
    assert!(reached.starts_with("ConnectionRefused"), "{reached}");
}

/// A plugin of the build may, because whoever built it read what it does there.
#[tokio::test]
async fn a_plugin_from_outside_reaches_no_mail_service_that_a_workspace_typed() {
    const MAIL_SERVICE: &str = "https://api.resend.com/emails";
    let mut outside = plugin(PART);
    outside.layer = Layer::Endpoint;
    let outside = Arc::new(service(outside));
    let allowed = outside.manifest.capabilities.clone();
    let from_outside = Registry::default().operator_plugin(outside, allowed);
    let of_the_build = Registry::default().plugin(service(plugin(PART)));
    for (registry, outcome) in [
        (from_outside, "HostNotGranted"),
        (of_the_build, "ConnectionRefused"),
    ] {
        let running = start(&registry.module(module("writing")), &[]).expect("a host");
        let scope = running.records.add(WorkspaceKind::Team);
        running
            .records
            .change(&scope, PART, |part| part.on = Some(true));
        set_address(&running, &scope, MAIL_SERVICE);
        let ended = asks(&running, &scope, MAIL_SERVICE).await;
        assert!(ended.starts_with(outcome), "{ended}");
        set_address(&running, &scope, OWN_SERVER);
        let elsewhere = asks(&running, &scope, OWN_SERVER).await;
        assert!(elsewhere.starts_with("ConnectionRefused"), "{elsewhere}");
    }
}
