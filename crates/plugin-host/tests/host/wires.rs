// SPDX-License-Identifier: Apache-2.0
//! A plugin that connects to the mail server a workspace names. It reaches that server alone, and never with a password
//! of the operator.

use std::sync::Arc;

use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::principal::WorkspaceKind;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::settings::{CredentialField, CredentialsSchema, Field};
use ever_pinler_plugin_api::wire::WireTarget;
use ever_pinler_plugin_api::{Capability, EnvVar, HostRule, TcpRule};
use ever_pinler_plugin_host::Registry;
use serde_json::json;

use crate::support::*;

const PART: &str = "example.sender";
const OWN: &str = "smtp.example.com";

ever_pinler_core::contract! {
    /// Something that is reached over a connection.
    trait Post = "post" @ 1, Connection {
        /// Connects to a server and port, as `host port`, and says how that ended.
        fn reach(Said) -> Said as "reach", resend Safe;
    }
}

struct Sender(HostHandle);

#[ever_pinler_core::async_trait]
impl Post for Sender {
    async fn reach(&self, _: &Call, input: Said) -> Answer<Said> {
        let (host, port) = input.text.split_once(' ').expect("a server and a port");
        let to = WireTarget::new(host, port.parse().expect("a port"));
        let wires = self.0.wires()?;
        let encrypted = wires.open(to.clone()).await.err().expect("nobody answers");
        let open = wires.open_plainly(to).await.err();
        assert_eq!(open.map(|error| error.reason), Some(encrypted.reason));
        let text = format!("{:?}: {}", encrypted.reason, encrypted.log);
        Ok(Said { text })
    }
}

fn sender(manifest: Manifest, connects: bool) -> TestPlugin {
    let password = CredentialField::secret("password", "Password").or_variable("PINLER_PASSWORD");
    let rule = TcpRule {
        host: HostRule::InSetting("server".into()),
        ports: vec![465, 587],
    };
    let manifest = manifest
        .env(EnvVar::optional("PINLER_PASSWORD", "The password.").secret())
        .settings(vec![Field::text("server", "Server")])
        .credentials(CredentialsSchema::new(vec![password]))
        .capability(Capability::Secrets(vec!["password".into()]))
        .provides::<dyn Post>();
    let manifest = if connects {
        manifest.capability(Capability::Tcp(vec![rule]))
    } else {
        manifest
    };
    TestPlugin {
        manifest,
        register: |registrar| {
            registrar.provide::<dyn Post>(|host| Ok(Arc::new(Sender(host))));
        },
    }
}

fn started(connects: bool, variables: &[(&str, &str)]) -> (Running, TenantScope) {
    started_for(WorkspaceKind::Team, connects, variables)
}

fn started_for(
    kind: WorkspaceKind,
    connects: bool,
    variables: &[(&str, &str)],
) -> (Running, TenantScope) {
    let registry = Registry::default()
        .module(module("sending"))
        .plugin(sender(plugin(PART), connects));
    let running = start(&registry, variables).expect("a host");
    let scope = running.records.add(kind);
    running.records.change(&scope, PART, |part| {
        part.settings.insert("server".to_owned(), json!(OWN));
    });
    (running, scope)
}

fn connect(running: &Running, scope: &TenantScope) {
    let own = account_of(scope, PART, &[("password", "own-password")]);
    running
        .records
        .change(scope, PART, |part| part.account = Some(own));
}

async fn reach(running: &Running, scope: &TenantScope, text: &str) -> Answer<String> {
    let cx = running.context("sending");
    let post = cx.connected::<dyn Post>(scope, &part_id(PART)).await;
    let text = text.to_owned();
    let said = post
        .expect("it is built")
        .reach(&call(), Said { text })
        .await;
    said.map(|said| said.text)
}

#[tokio::test]
async fn a_plugin_connects_to_the_server_of_its_workspace_and_to_no_other() {
    let (running, scope) = started(true, &[]);
    connect(&running, &scope);
    for (to, ended) in [
        ("smtp.example.com 587", "ConnectionRefused"),
        ("SMTP.example.com 465", "ConnectionRefused"),
        ("smtp.example.com 2525", "HostNotGranted"),
        ("smtp.example.com 25", "HostNotGranted"),
        ("imap.example.com 587", "HostNotGranted"),
        ("127.0.0.1 587", "HostNotGranted"),
        ("smtp.example.com/x 587", "RequestNotValid"),
    ] {
        let said = reach(&running, &scope, to).await.expect("an answer");
        assert!(said.starts_with(ended), "{to}: {said}");
    }
    let seen = running.calls.0.lock().expect("the calls").clone();
    assert_eq!(seen.len(), 4, "what was refused never left");
    for allowed in seen {
        let allowed = allowed.expect("a list of servers");
        let allowed = allowed
            .iter()
            .map(|one| (one.name.as_str(), one.by_operator));
        assert_eq!(allowed.collect::<Vec<_>>(), [(OWN, false)]);
    }
}

#[tokio::test]
async fn the_password_of_the_operator_never_meets_the_server_of_a_workspace() {
    let (running, scope) = started(true, &[("PINLER_PASSWORD", "operators-password")]);
    let said = reach(&running, &scope, "smtp.example.com 587").await;
    let said = said.expect("an answer");
    assert!(said.starts_with("HostNotGranted"), "{said}");
    assert!(said.contains("the workspace chose this server"), "{said}");
    assert!(!said.contains("operators-password"), "{said}");
    assert_eq!(running.calls.0.lock().expect("the calls").len(), 0);
}

/// Many servers in a network take mail from every computer beside them without a password.
#[tokio::test]
async fn no_stranger_reaches_a_mail_server_inside() {
    for (kind, goes_inside) in [
        (WorkspaceKind::Operator, true),
        (WorkspaceKind::Team, true),
        (WorkspaceKind::Demo, false),
        (WorkspaceKind::Personal, false),
        (WorkspaceKind::Visitor, false),
    ] {
        let (running, scope) = started_for(kind, true, &[]);
        connect(&running, &scope);
        let said = reach(&running, &scope, "smtp.example.com 587").await;
        let said = said.expect("an answer");
        assert!(said.starts_with("ConnectionRefused"), "{kind:?}: {said}");
        let share = format!("{:?}", Some(scope.workspace()));
        assert!(said.ends_with(&share), "the share of its workspace: {said}");
        assert_eq!(said.contains("inside"), goes_inside, "{kind:?}: {said}");
    }
}

#[tokio::test]
async fn without_the_grant_there_are_no_connections() {
    let (running, scope) = started(false, &[]);
    connect(&running, &scope);
    let refused = reach(&running, &scope, "smtp.example.com 587").await;
    let refused = refused.expect_err("nothing was granted");
    assert_eq!(refused.code, "not_granted");
    assert!(refused.log.contains("net.tcp"), "{}", refused.log);
}
