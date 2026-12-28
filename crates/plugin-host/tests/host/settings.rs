// SPDX-License-Identifier: Apache-2.0
//! What a workspace sets for a plugin is used, or it cannot be set.

use std::sync::Arc;

use ever_pinler_core::contract::{Answer, Call, Nothing};
use ever_pinler_core::principal::WorkspaceKind;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::settings::{CredentialField, CredentialsSchema, Field};
use ever_pinler_plugin_api::{Capability, EnvVar};
use ever_pinler_plugin_host::Registry;
use serde_json::json;

use crate::support::*;

#[derive(serde::Deserialize)]
struct Form {
    tone: String,
}

/// A rule that says the tone the workspace set and the key it works with.
fn rule_with_form(manifest: Manifest) -> TestPlugin {
    let tone = Field::text("tone", "Tone").default("plain");
    TestPlugin {
        manifest: manifest.settings(vec![tone]).provides::<dyn Rule>(),
        register: |registrar| registrar.provide::<dyn Rule>(|host| Ok(Arc::new(toned(&host)?))),
    }
}

fn toned(host: &HostHandle) -> Answer<Voice> {
    let Form { tone } = host.settings()?;
    let key = host.credentials().and_then(|_| host.secret("key").ok());
    let key = key.map_or("no key", |key| key.reveal());
    Ok(Voice(format!("{}: {tone}, {key}", host.part())))
}

fn with_optional_key(id: &'static str) -> Manifest {
    let key = EnvVar::optional("PINLER_RULE_KEY", "The key.").secret();
    let mut field = CredentialField::secret("key", "Key").or_variable("PINLER_RULE_KEY");
    field.required = false;
    plugin(id)
        .env(key)
        .credentials(CredentialsSchema::new(vec![field]))
        .capability(Capability::Secrets(vec!["key".into()]))
}

fn set_tone(running: &Running, scope: &TenantScope, part: &str, tone: &str) {
    running.records.change(scope, part, |part| {
        part.settings.insert("tone".to_owned(), json!(tone));
    });
}

async fn rules_say(running: &Running, scope: &TenantScope) -> Vec<String> {
    let cx = running.context("audits");
    let rules = cx.contributions::<dyn Rule>(scope).await.expect("rules");
    assert_eq!(rules.broken, []);
    let mut said = Vec::new();
    for rule in &rules.working {
        let answer = rule.contract.say(&call(), Nothing {}).await;
        said.push(answer.expect("a word").text);
    }
    said
}

#[tokio::test]
async fn a_contribution_works_with_what_each_workspace_set() {
    let registry = Registry::default()
        .module(module("audits"))
        .plugin(rule(plugin("example.a")))
        .plugin(rule_with_form(with_optional_key("example.b")));
    let variables = [("PINLER_RULE_KEY", "operators-key")];
    let running = start(&registry, &variables).expect("a host");
    let team = running.records.add(WorkspaceKind::Team);
    let other = running.records.add(WorkspaceKind::Team);
    let personal = running.records.add(WorkspaceKind::Personal);
    set_tone(&running, &team, "example.b", "strict");
    let own = account(&other, "example.b", "own-key");
    running
        .records
        .change(&other, "example.b", |part| part.account = Some(own));

    for (scope, expected) in [
        (&team, "example.b: strict, operators-key"),
        (&other, "example.b: plain, own-key"),
        (&personal, "example.b: plain, no key"),
    ] {
        assert_eq!(rules_say(&running, scope).await, ["example.a", expected]);
    }

    let report = running.host.report().to_string();
    let line = "rule@1: example.a; example.b (with the settings of each workspace)";
    assert!(report.contains(line), "{report}");
    running
        .records
        .change(&team, "example.b", |part| part.on = Some(false));
    assert_eq!(rules_say(&running, &team).await, ["example.a"]);
}

/// Asks every rule it finds, as a page audit does.
struct Audit(HostHandle);

#[ever_pinler_core::async_trait]
impl Search for Audit {
    async fn say(&self, call: &Call, _: Nothing) -> Answer<Said> {
        let mut heard = Vec::new();
        for (plugin, rule) in self.0.contracts::<dyn Rule>()? {
            heard.push(match rule {
                Ok(rule) => rule.say(call, Nothing {}).await?.text,
                Err(error) => format!("{plugin}: {}: {}", error.code, error.log),
            });
        }
        let text = heard.join(" | ");
        Ok(Said { text })
    }
}

fn audit(manifest: Manifest) -> TestPlugin {
    TestPlugin {
        manifest: manifest.provides::<dyn Search>().uses::<dyn Rule>(),
        register: |registrar| registrar.provide::<dyn Search>(|host| Ok(Arc::new(Audit(host)))),
    }
}

#[tokio::test]
async fn a_plugin_finds_the_contributions_as_its_workspace_set_them() {
    let registry = Registry::default()
        .module(module("audits"))
        .plugin(rule(plugin("example.a")))
        .plugin(rule_with_form(with_optional_key("example.b")))
        .plugin(rule_with_form(with_optional_key("example.c")))
        .plugin(audit(plugin("example.audit")));
    let running = start(&registry, &[]).expect("a host");
    let scope = running.records.add(WorkspaceKind::Team);
    set_tone(&running, &scope, "example.c", "strict");
    let of_another_plugin = account(&scope, "example.a", "own-key");
    running.records.change(&scope, "example.b", |part| {
        part.account = Some(of_another_plugin);
    });
    let cx = running.context("audits");
    let part = part_id("example.audit");
    let audit = cx.connected::<dyn Search>(&scope, &part).await;
    let audit = audit.expect("it is built");
    let said = audit.say(&call(), Nothing {}).await.expect("a word").text;
    let heard: Vec<&str> = said.split(" | ").collect();
    assert_eq!(heard.len(), 3, "{said}");
    assert_eq!(heard[0], "example.a");
    assert!(heard[1].starts_with("example.b: not_built: "), "{said}");
    assert_eq!(heard[2], "example.c: strict, no key");
}

#[test]
fn a_provider_with_a_form_for_workspaces_stops_the_start() {
    let tone = Field::text("tone", "Tone");
    let smtp = mail(plugin("example.smtp").settings(vec![tone]));
    let refused = install(&Registry::default().plugin(smtp), &[]);
    assert_eq!(
        refused.expect_err("nobody would read the form"),
        [
            "example.smtp: it fills mail@1 for the whole installation, so its values are variables and no settings of a workspace"
        ]
    );
}
