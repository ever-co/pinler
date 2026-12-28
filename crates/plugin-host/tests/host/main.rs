// SPDX-License-Identifier: Apache-2.0
//! What an operator chooses, what a workspace switches, and what each part then gets.
#![expect(
    clippy::expect_used,
    unreachable_pub,
    reason = "a test stops where it fails, and nobody links to it"
)]

mod abilities;
mod address;
mod asked;
mod automation;
mod declared;
mod listening;
mod paid;
mod saved;
mod settings;
mod site;
mod support;
mod told;
mod wires;
mod workspaces;

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Contract, Failure, Nothing};
use ever_pinler_core::env::DeclaredEnv;
use ever_pinler_core::name::ModuleId;
use ever_pinler_core::principal::WorkspaceKind;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_module_api::{Module, ModuleContext, Unavailable};
use ever_pinler_plugin_api::manifest::{Layer, Manifest};
use ever_pinler_plugin_api::outbound::{HttpRequest, Reason};
use ever_pinler_plugin_api::plugin::Verified;
use ever_pinler_plugin_api::settings::{CredentialField, CredentialsSchema, Field};
use ever_pinler_plugin_api::{Capability, EnvVar, HostRule};
use ever_pinler_plugin_host::{FillingState, Registry};
use serde_json::json;
use url::Url;

use support::*;

/// A mail plugin that needs a server from the operator.
fn smtp(id: &'static str) -> TestPlugin {
    let server = EnvVar::required("PINLER_SMTP_HOST", "The mail server.");
    mail(plugin(id).env(server))
}

/// A supplier with a key, from the workspace or from the operator.
fn supplier(id: &'static str) -> TestPlugin {
    let key = EnvVar::optional("PINLER_SEARCH_KEY", "The key.").secret();
    let account = vec![CredentialField::secret("key", "Key").or_variable("PINLER_SEARCH_KEY")];
    let manifest = plugin(id)
        .env(key)
        .credentials(CredentialsSchema::new(account))
        .capability(Capability::Secrets(vec!["key".into()]));
    search(manifest)
}

#[test]
fn a_module_that_is_left_out_does_not_run() {
    let registry = Registry::default()
        .module(module("alerts"))
        .module(notes_module());
    let all = install(&registry, &[]).expect("a sound build");
    assert_eq!(all.modules().len(), 2);

    let some = install(&registry, &[("PINLER_MODULES", "notes")]).expect("a sound build");
    let running: Vec<_> = some.modules().iter().map(|one| one.id.as_str()).collect();
    assert_eq!(running, ["notes"]);
    assert_eq!(some.left_out()[0].id, part_id("alerts"));
}

#[test]
fn the_start_is_refused_with_every_reason_at_once() {
    let mut reports = module("reports");
    reports.manifest = reports.manifest.requires::<dyn Notes>();
    reports.manifest = reports.manifest.requires::<dyn Mail>();
    let needy = EnvVar::required("PINLER_REPORTS_DIR", "A folder.");
    reports.manifest = reports.manifest.env(needy);
    let registry = Registry::default()
        .module(reports)
        .module(notes_module())
        .plugin(smtp("example.smtp"));
    let variables = [("PINLER_MODULES", "reports, letters")];
    let problems = install(&registry, &variables).expect_err("a lot is missing");
    let expected = [
        "PINLER_MODULES names letters, which is not in this build",
        "reports: PINLER_REPORTS_DIR is required but not set",
        "reports requires notes@1, which the module notes offers and PINLER_MODULES leaves out",
        "reports requires mail@1, and no plugin is set up for it; choose one with PINLER_MAIL_PROVIDER: example.smtp",
    ];
    assert_eq!(problems, expected);
}

/// A module that cannot use one value of its variable, and learns of another only when every part is there.
struct Picky(TestModule);

#[async_trait]
impl Module for Picky {
    fn id(&self) -> ModuleId {
        self.0.id()
    }

    fn manifest(&self) -> Manifest {
        self.0.manifest()
    }

    fn settings_problems(&self, env: &DeclaredEnv) -> Vec<String> {
        let value = env.get("PINLER_PICKY_LIST").unwrap_or_default();
        let odd = value.split(',').map(str::trim).filter(|one| *one == "odd");
        odd.map(|one| format!("PINLER_PICKY_LIST names {one}, which it cannot use"))
            .collect()
    }

    async fn start_problems(&self, cx: &ModuleContext) -> Vec<String> {
        let lacks = cx.env().get("PINLER_PICKY_LIST") == Some("absent");
        let problem =
            lacks.then(|| "PINLER_PICKY_LIST names absent, which is not set up".to_owned());
        problem.into_iter().collect()
    }
}

#[test]
fn a_module_refuses_the_start_over_a_value_it_cannot_use() {
    let mut picky = module("picky");
    let list = EnvVar::optional("PINLER_PICKY_LIST", "A list.");
    picky.manifest = picky.manifest.env(list);
    let registry = Registry::default()
        .module(Picky(picky))
        .module(notes_module());
    install(&registry, &[("PINLER_PICKY_LIST", "even")]).expect("a value it can use");

    let odd = [("PINLER_PICKY_LIST", "even, odd")];
    let problems = install(&registry, &odd).expect_err("a value it cannot use");
    assert_eq!(
        problems,
        ["picky: PINLER_PICKY_LIST names odd, which it cannot use"]
    );

    let left_out = [("PINLER_PICKY_LIST", "odd"), ("PINLER_MODULES", "notes")];
    let installed = install(&registry, &left_out).expect("a module that does not run is not asked");
    assert_eq!(installed.modules().len(), 1);
}

#[tokio::test]
async fn a_module_that_runs_may_stop_the_start_once_every_part_is_there() {
    let picky = || {
        let mut picky = module("picky");
        let list = EnvVar::optional("PINLER_PICKY_LIST", "A list.");
        picky.manifest = picky.manifest.env(list);
        Registry::default()
            .module(Picky(picky))
            .module(notes_module())
    };
    let check = async |variables: &[(&str, &str)]| {
        let running = start(&picky(), variables).expect("a host");
        running.host.check_start().await
    };
    let absent = ("PINLER_PICKY_LIST", "absent");
    let refused = check(&[absent]).await.expect_err("it lacks a part");
    let sentence = "picky: PINLER_PICKY_LIST names absent, which is not set up";
    assert_eq!(refused.0, [sentence]);
    assert!(check(&[]).await.is_ok());
    let without = check(&[absent, ("PINLER_MODULES", "notes")]).await;
    assert!(without.is_ok(), "a module that does not run is not asked");
}

#[test]
fn modules_start_after_the_ones_they_require() {
    let mut reports = module("reports");
    reports.manifest = reports.manifest.requires::<dyn Notes>();
    let registry = Registry::default().module(reports).module(notes_module());
    let installation = install(&registry, &[]).expect("a sound build");
    let order: Vec<_> = installation.modules().iter().map(|one| &one.id).collect();
    assert_eq!(order[0].as_str(), "notes");
}

#[test]
fn two_modules_cannot_offer_the_same_service() {
    let mut other = notes_module();
    other.manifest.id = part_id("other");
    let registry = Registry::default().module(notes_module()).module(other);
    let problems = install(&registry, &[]).expect_err("two owners");
    assert_eq!(problems, ["notes, other all offer notes@1"]);
}

#[test]
fn the_operator_chooses_the_provider() {
    let chosen = |registry: &Registry, variables: &[(&str, &str)]| {
        let installation = install(registry, variables)?;
        Ok::<_, Vec<String>>(installation.chosen(&<dyn Mail>::CONTRACT).cloned())
    };
    let pretender = || mail(plugin("example.mail-fake").fake());
    let one = Registry::default()
        .plugin(smtp("example.smtp"))
        .plugin(pretender());
    let server = ("PINLER_SMTP_HOST", "mail.example.com");

    assert_eq!(chosen(&one, &[]), Ok(None), "nothing is set up");
    assert_eq!(chosen(&one, &[server]), Ok(Some(part_id("example.smtp"))));
    let fake = ("PINLER_MAIL_PROVIDER", "example.mail-fake");
    assert_eq!(
        chosen(&one, &[server, fake]),
        Ok(Some(part_id("example.mail-fake")))
    );
    let named = ("PINLER_MAIL_PROVIDER", "example.smtp");
    let refused = chosen(&one, &[named]).expect_err("it is not set up");
    assert_eq!(
        refused,
        ["PINLER_MAIL_PROVIDER names example.smtp, which needs PINLER_SMTP_HOST"]
    );
    let refused = chosen(&one, &[("PINLER_MAIL_PROVIDER", "pigeon")]).expect_err("no such plugin");
    assert_eq!(
        refused,
        [
            "PINLER_MAIL_PROVIDER names pigeon, which does not offer mail@1; these do: example.smtp, example.mail-fake"
        ]
    );
    let two = one.plugin(smtp("example.second"));
    let refused = chosen(&two, &[server]).expect_err("two are set up");
    assert_eq!(
        refused,
        [
            "several plugins offer mail@1: example.smtp, example.second; choose one with PINLER_MAIL_PROVIDER"
        ]
    );
}

#[test]
fn a_provider_with_a_value_of_no_use_stops_the_start() {
    let broken = EnvVar::optional("PINLER_TEST_BROKEN", "Breaks it.");
    let registry = Registry::default().plugin(mail(plugin("example.smtp").env(broken)));
    assert!(start(&registry, &[]).is_ok());
    let variables = [("PINLER_TEST_BROKEN", "the port is no number")];
    let refused = start(&registry, &variables).err().expect("a refusal");
    assert_eq!(refused, ["example.smtp: not_set_up: the port is no number"]);
}

/// A server without a mail server starts, and its log says why no mail leaves.
#[tokio::test]
async fn a_provider_that_is_not_set_up_stops_the_start_only_where_it_is_needed() {
    let smtp = || {
        let lacking = EnvVar::optional("PINLER_TEST_LACKING", "What it lacks.");
        mail(plugin("example.smtp").env(lacking))
    };
    let lacks = ("PINLER_TEST_LACKING", "no server is set");
    let registry = Registry::default().module(module("letters")).plugin(smtp());
    let running = start(&registry, &[lacks]).expect("a host without mail");
    let without = running.context("letters").provider::<dyn Mail>().await;
    let without = without.map(|_| ());
    assert_eq!(without, Err(Unavailable::NotInstalled));
    let report = running.host.report().to_string();
    let idle = "mail@1: example.smtp does nothing: not_set_up: no server is set";
    assert!(report.contains(idle), "{report}");

    let refusal = ["example.smtp: not_set_up: no server is set"];
    let named = ("PINLER_MAIL_PROVIDER", "example.smtp");
    let refused = start(&registry, &[lacks, named]).err();
    assert_eq!(refused.expect("the operator named it"), refusal);
    let mut letters = module("letters");
    letters.manifest = letters.manifest.requires::<dyn Mail>();
    let registry = Registry::default().module(letters).plugin(smtp());
    let refused = start(&registry, &[lacks]).err();
    assert_eq!(refused.expect("a module requires it"), refusal);
}

#[test]
fn a_wish_this_host_cannot_grant_stops_the_start() {
    let curious = rule(plugin("example.curious").capability(Capability::ReadData(vec![])));
    let refused = start(&Registry::default().plugin(curious), &[]).err();
    let refused = refused.expect("a refusal");
    assert_eq!(
        refused,
        ["example.curious: this host does not give data.read to plugins yet"]
    );
}

#[tokio::test]
async fn a_workspace_switches_a_module_off_and_its_service_with_it() {
    let registry = Registry::default()
        .module(notes_module())
        .module(module("alerts"));
    let running = start(&registry, &[]).expect("a host");
    let scope = running.records.add(WorkspaceKind::Team);
    let other = running.records.add(WorkspaceKind::Team);
    let cx = running.context("alerts");
    let notes = part_id("notes");
    let service = cx.service::<dyn Notes>(&scope).await.expect("a service");
    let said = service.say(&call(), Nothing {}).await.expect("a word");
    assert_eq!(said.text, "notes");

    let switch = |on| running.records.change(&scope, "notes", |part| part.on = on);
    switch(Some(false));
    let refused = cx.service::<dyn Notes>(&scope).await.map(|_| ());
    assert_eq!(refused, Err(Unavailable::SwitchedOff));
    assert!(!running.host.is_on(&scope, &notes).await.expect("a state"));
    assert!(running.host.is_on(&other, &notes).await.expect("a state"));
    assert!(cx.provider::<dyn Notes>().await.is_ok(), "no workspace");

    switch(Some(true));
    assert!(cx.service::<dyn Notes>(&scope).await.is_ok());
    let missing = cx.provider::<dyn Mail>().await.map(|_| ());
    assert_eq!(missing, Err(Unavailable::NotInstalled));
    let unknown = running.host.is_on(&scope, &part_id("unknown")).await;
    assert!(!unknown.expect("a state"));
}

#[tokio::test]
async fn what_others_need_stays_on() {
    let mut reports = module("reports");
    reports.manifest = reports.manifest.requires::<dyn Notes>();
    let mut platform = module("platform");
    platform.manifest = platform.manifest.always_on();
    let registry = Registry::default()
        .module(notes_module())
        .module(reports)
        .module(platform);
    let running = start(&registry, &[]).expect("a host");
    let scope = running.records.add(WorkspaceKind::Team);
    for (part, stays_on) in [("notes", true), ("platform", true), ("reports", false)] {
        running
            .records
            .change(&scope, part, |part| part.on = Some(false));
        let is_on = running.host.is_on(&scope, &part_id(part)).await;
        assert_eq!(is_on, Ok(stays_on), "{part}");
    }
}

#[tokio::test]
async fn contributions_come_in_order_without_those_that_are_off() {
    let mut outside = plugin("example.outside");
    outside.layer = Layer::Endpoint;
    let needy = EnvVar::required("PINLER_RULE_KEY", "A key.");
    let registry = Registry::default()
        .module(module("audits"))
        .plugin(rule(plugin("example.b")))
        .plugin(rule(plugin("example.a")))
        .plugin(rule(plugin("example.needy").env(needy)))
        .operator_plugin(Arc::new(rule(outside)), Vec::new());
    let running = start(&registry, &[]).expect("a host");
    let scope = running.records.add(WorkspaceKind::Team);
    let cx = running.context("audits");
    let names = async || {
        let rules = cx.contributions::<dyn Rule>(&scope).await.expect("rules");
        assert_eq!(rules.broken, []);
        let names = rules.working.iter().map(|rule| rule.part.to_string());
        names.collect::<Vec<_>>()
    };
    assert_eq!(names().await, ["example.a", "example.b"]);
    let switch = |part: &str, on| {
        let change = |saved: &mut ever_pinler_plugin_host::SavedPart| saved.on = Some(on);
        running.records.change(&scope, part, change);
    };
    switch("example.a", false);
    switch("example.outside", true);
    assert_eq!(names().await, ["example.b", "example.outside"]);

    let states = cx.plugins::<dyn Rule>(&scope).await.expect("states");
    let states: Vec<_> = states
        .iter()
        .map(|one| (one.manifest.id.as_str(), one.on, one.configured))
        .collect();
    let expected = [
        ("example.a", false, true),
        ("example.b", true, true),
        ("example.needy", true, false),
        ("example.outside", true, true),
    ];
    assert_eq!(states, expected);
}

#[tokio::test]
async fn the_installation_has_its_contributions_whatever_a_workspace_switched() {
    let mut outside = plugin("example.outside");
    outside.layer = Layer::Endpoint;
    let needy = EnvVar::required("PINLER_RULE_KEY", "A key.");
    let registry = Registry::default()
        .module(module("audits"))
        .plugin(rule(plugin("example.b")))
        .plugin(rule(plugin("example.a")))
        .plugin(rule(plugin("example.needy").env(needy)))
        .operator_plugin(Arc::new(rule(outside)), Vec::new());
    let running = start(&registry, &[]).expect("a host");
    let scope = running.records.add(WorkspaceKind::Team);
    let change = |saved: &mut ever_pinler_plugin_host::SavedPart| saved.on = Some(false);
    running.records.change(&scope, "example.a", change);
    let cx = running.context("audits");
    let rules = cx.installation_contributions::<dyn Rule>().await;
    let rules = rules.expect("rules");
    assert_eq!(rules.broken, []);
    let names: Vec<_> = rules
        .working
        .iter()
        .map(|rule| rule.part.to_string())
        .collect();
    assert_eq!(names, ["example.a", "example.b", "example.outside"]);
}

#[tokio::test]
async fn the_installation_has_the_connections_the_operator_set_up() {
    let registry = Registry::default()
        .module(module("research"))
        .plugin(supplier("example.b"))
        .plugin(supplier("example.a"))
        .plugin(search(plugin("example.free")));
    let without = start(&registry, &[]).expect("a host");
    let with = start(&registry, &[("PINLER_SEARCH_KEY", "operators-key")]).expect("a host");
    let scope = with.records.add(WorkspaceKind::Team);
    let own = account(&scope, "example.a", "own-key");
    let change = |saved: &mut ever_pinler_plugin_host::SavedPart| {
        saved.on = Some(false);
        saved.account = Some(own);
    };
    with.records.change(&scope, "example.a", change);
    let free = "example.free";
    let cases = [
        (&without, vec![free.to_owned()]),
        (
            &with,
            vec![
                "example.a with operators-key".to_owned(),
                "example.b with operators-key".to_owned(),
                free.to_owned(),
            ],
        ),
    ];
    for (running, expected) in cases {
        let found = running.context("research");
        let found = found.operator_connections::<dyn Search>().await;
        let found = found.expect("the connections");
        assert_eq!(found.broken, []);
        let mut said = Vec::new();
        for one in found.working {
            let word = one.contract.say(&call(), Nothing {}).await;
            said.push(word.expect("a word").text);
        }
        assert_eq!(said, expected);
    }
}

#[tokio::test]
async fn a_plugin_without_an_account_answers_with_nobodys_also_while_it_is_off() {
    let registry = Registry::default()
        .module(module("research"))
        .plugin(supplier("example.supplier"));
    let running = start(&registry, &[("PINLER_SEARCH_KEY", "operators-key")]).expect("a host");
    let scope = running.records.add(WorkspaceKind::Team);
    let own = account(&scope, "example.supplier", "own-key");
    let change = |saved: &mut ever_pinler_plugin_host::SavedPart| {
        saved.on = Some(false);
        saved.account = Some(own);
    };
    running.records.change(&scope, "example.supplier", change);
    let cx = running.context("research");
    let part = part_id("example.supplier");
    let search = cx.without_account::<dyn Search>(&part).await;
    let word = search.expect("a plugin").say(&call(), Nothing {}).await;
    assert_eq!(word.expect("a word").text, "example.supplier");
    let nowhere = part_id("example.nowhere");
    let missing = cx.without_account::<dyn Search>(&nowhere).await.map(|_| ());
    assert_eq!(missing, Err(Unavailable::NotInstalled));
}

#[tokio::test]
async fn a_part_of_the_server_sees_every_contribution_whatever_a_workspace_switched() {
    let registry = Registry::default()
        .module(module("audits"))
        .plugin(rule(plugin("example.b")))
        .plugin(rule(plugin("example.a")));
    let running = start(&registry, &[]).expect("a host");
    let scope = running.records.add(WorkspaceKind::Team);
    let off = |saved: &mut ever_pinler_plugin_host::SavedPart| saved.on = Some(false);
    running.records.change(&scope, "example.a", off);
    let found = running.host.contributions::<dyn Rule>();
    let mut parts: Vec<String> = found.iter().map(|(part, _)| part.to_string()).collect();
    parts.sort();
    assert_eq!(parts, ["example.a", "example.b"]);
    assert!(running.host.contributions::<dyn Notes>().is_empty());
}

#[test]
fn a_started_host_says_what_runs_and_what_does_nothing() {
    let needy = EnvVar::required("PINLER_RULE_KEY", "A key.");
    let broken = EnvVar::optional("PINLER_TEST_BROKEN", "Breaks it.");
    let hosts = Capability::Http(vec![HostRule::Named("example.com".into())]);
    let outside = rule(plugin("example.outside").capability(hosts));
    let registry = Registry::default()
        .module(notes_module())
        .module(module("alerts"))
        .plugin(mail(plugin("example.mail-fake").fake()))
        .plugin(mail(plugin("example.mail")))
        .plugin(rule(plugin("example.a")))
        .plugin(rule(plugin("example.needy").env(needy)))
        .plugin(rule(plugin("example.broken").env(broken)))
        .plugin(supplier("example.supplier"))
        .operator_plugin(Arc::new(outside), Vec::new());
    let variables = [
        ("PINLER_MODULES", "notes"),
        ("PINLER_SEARCH_KEY", "operators-key"),
        ("PINLER_TEST_BROKEN", "the port is no number"),
    ];
    let running = start(&registry, &variables).expect("a host");
    let expected = "\
modules: notes
left out: alerts
mail@1: example.mail-fake does nothing: PINLER_MAIL_PROVIDER does not name it; example.mail
notes@1: notes
rule@1: example.a; example.needy does nothing: needs PINLER_RULE_KEY; \
        example.broken does nothing: not_set_up: the port is no number; example.outside
search@1: example.supplier (with the operator's account)
example.outside was not granted net.http";
    assert_eq!(running.host.report().to_string(), expected);

    let unstarted = running.host.installation().report();
    let rules = unstarted
        .seams
        .iter()
        .find(|seam| seam.contract.name.as_str() == "rule");
    let broken = &rules.expect("the rules").parts[2];
    assert_eq!(broken.state, FillingState::Works, "only its start tells");
    let json = serde_json::to_value(&unstarted).expect("a report");
    assert_eq!(json["seams"][0]["variable"], "PINLER_MAIL_PROVIDER");
    assert!(!json.to_string().contains("operators-key"));
}

#[tokio::test]
async fn a_workspace_uses_its_own_account_or_the_operators_where_that_is_allowed() {
    let registry = Registry::default()
        .module(module("research"))
        .plugin(supplier("example.supplier"));
    let part = part_id("example.supplier");
    let without = start(&registry, &[]).expect("a host");
    let with = start(&registry, &[("PINLER_SEARCH_KEY", "operators-key")]).expect("a host");
    let cases = [
        (&with, WorkspaceKind::Team, false, Ok("operators-key")),
        (&with, WorkspaceKind::Operator, false, Ok("operators-key")),
        (
            &with,
            WorkspaceKind::Personal,
            false,
            Err(Unavailable::NotConnected),
        ),
        (
            &with,
            WorkspaceKind::Visitor,
            false,
            Err(Unavailable::NotConnected),
        ),
        (&with, WorkspaceKind::Personal, true, Ok("own-key")),
        (&with, WorkspaceKind::Team, true, Ok("own-key")),
        (
            &without,
            WorkspaceKind::Team,
            false,
            Err(Unavailable::NotConnected),
        ),
        (&without, WorkspaceKind::Team, true, Ok("own-key")),
    ];
    for (running, kind, has_own, expected) in cases {
        let scope = running.records.add(kind);
        if has_own {
            let own = account(&scope, "example.supplier", "own-key");
            let save = |saved: &mut ever_pinler_plugin_host::SavedPart| saved.account = Some(own);
            running.records.change(&scope, "example.supplier", save);
        }
        let cx = running.context("research");
        let built = cx.connected::<dyn Search>(&scope, &part).await;
        let said = match built {
            Ok(search) => Ok(search.say(&call(), Nothing {}).await.expect("a word").text),
            Err(error) => Err(error),
        };
        let expected = expected.map(|key| format!("example.supplier with {key}"));
        assert_eq!(said, expected, "{kind:?}, own account: {has_own}");
        let states = cx.plugins::<dyn Search>(&scope).await.expect("states");
        assert_eq!(states[0].configured, expected.is_ok());
    }
}

#[tokio::test]
async fn an_account_is_never_filled_up_with_values_of_the_operator() {
    let login = CredentialField::secret("login", "Login").or_variable("PINLER_SEARCH_LOGIN");
    let mut password = CredentialField::secret("key", "Key").or_variable("PINLER_SEARCH_KEY");
    password.required = false;
    let variable = |name| EnvVar::optional(name, "Part of an account.").secret();
    let names = vec!["login".into(), "key".into()];
    let mut supplier = search(
        plugin("example.supplier")
            .env(variable("PINLER_SEARCH_LOGIN"))
            .env(variable("PINLER_SEARCH_KEY"))
            .credentials(CredentialsSchema::new(vec![login, password]))
            .capability(Capability::Secrets(names)),
    );
    supplier.register = |registrar| {
        registrar.provide::<dyn Search>(|host| {
            let field = host.secret("key").map(|key| key.reveal().to_owned());
            let variable = host.env().secret("PINLER_SEARCH_KEY");
            let variable = variable.map(|key| key.reveal().to_owned());
            let field = field.unwrap_or_else(|error| error.code.into_owned());
            Ok(Arc::new(Voice(format!("{field}, {variable:?}"))))
        });
    };
    let registry = Registry::default()
        .module(module("research"))
        .plugin(supplier);
    let operators = [
        ("PINLER_SEARCH_LOGIN", "operator"),
        ("PINLER_SEARCH_KEY", "operators-key"),
    ];
    let running = start(&registry, &operators).expect("a host");
    let part = part_id("example.supplier");
    let cx = running.context("research");
    let says = async |scope: &TenantScope| {
        let search = cx.connected::<dyn Search>(scope, &part).await;
        let said = search.expect("it is built").say(&call(), Nothing {}).await;
        said.expect("a word").text
    };
    let scope = running.records.add(WorkspaceKind::Team);
    let with_operators = "operators-key, Some(\"operators-key\")";
    assert_eq!(says(&scope).await, with_operators);
    let own = account_of(&scope, "example.supplier", &[("login", "ana")]);
    running.records.change(&scope, "example.supplier", |part| {
        part.account = Some(own);
    });
    assert_eq!(says(&scope).await, "missing_secret, None");
}

#[tokio::test]
async fn an_account_opens_only_for_its_workspace_and_its_plugin() {
    let registry = Registry::default()
        .module(module("research"))
        .plugin(supplier("example.supplier"))
        .plugin(supplier("example.other"));
    let running = start(&registry, &[]).expect("a host");
    let scope = running.records.add(WorkspaceKind::Team);
    let elsewhere = running.records.add(WorkspaceKind::Team);
    let saved = account(&scope, "example.supplier", "own-key");
    for (scope, part, works) in [
        (&scope, "example.supplier", true),
        (&scope, "example.other", false),
        (&elsewhere, "example.supplier", false),
    ] {
        let copy = Some(saved.clone());
        running
            .records
            .change(scope, part, |part| part.account = copy);
        let cx = running.context("research");
        let built = cx.connected::<dyn Search>(scope, &part_id(part)).await;
        assert_eq!(built.is_ok(), works, "{part}");
    }
}

#[tokio::test]
async fn one_broken_connection_leaves_the_others_working() {
    let registry = Registry::default()
        .module(module("research"))
        .plugin(supplier("example.a"))
        .plugin(supplier("example.b"))
        .plugin(supplier("example.c"))
        .plugin(supplier("example.unconnected"));
    let running = start(&registry, &[]).expect("a host");
    let scope = running.records.add(WorkspaceKind::Team);
    for part in ["example.a", "example.b", "example.c"] {
        let owner = if part == "example.b" {
            "example.other"
        } else {
            part
        };
        let saved = account(&scope, owner, "own-key");
        running
            .records
            .change(&scope, part, |part| part.account = Some(saved));
    }
    let cx = running.context("research");
    let found = cx.contributions::<dyn Search>(&scope).await;
    let found = found.expect("the others");
    let working: Vec<_> = found.working.iter().map(|one| one.part.as_str()).collect();
    assert_eq!(working, ["example.a", "example.c"]);
    let said = found.working[1].contract.say(&call(), Nothing {}).await;
    assert_eq!(said.expect("a word").text, "example.c with own-key");
    let [broken] = found.broken.as_slice() else {
        panic!("one of them is broken: {:?}", found.broken);
    };
    assert_eq!(broken.part, part_id("example.b"));
    let Unavailable::Failed(why) = &broken.why else {
        panic!("it says why: {:?}", broken.why);
    };
    assert_eq!(why, "the sealed value does not open");
}

#[tokio::test]
async fn the_check_of_an_account_is_made_also_while_the_plugin_is_off() {
    let registry = Registry::default()
        .module(module("research"))
        .plugin(supplier("example.supplier"));
    let running = start(&registry, &[]).expect("a host");
    let scope = running.records.add(WorkspaceKind::Personal);
    let part = part_id("example.supplier");
    let cx = running.context("research");
    let nothing = cx.verify(&scope, &part).await;
    assert_eq!(nothing, Err(Unavailable::NotConnected));
    let own = account(&scope, "example.supplier", "own-key");
    running.records.change(&scope, "example.supplier", |part| {
        part.account = Some(own);
        part.on = Some(false);
    });
    let verified = cx.verify(&scope, &part).await.expect("an answer");
    let note = Some("own-key".to_owned());
    assert_eq!(verified, Verified::Works { note });
}

#[tokio::test]
async fn what_a_plugin_says_about_an_account_never_holds_its_secret() {
    let registry = Registry::default()
        .module(module("research"))
        .plugin(supplier("example.supplier"));
    let running = start(&registry, &[]).expect("a host");
    let scope = running.records.add(WorkspaceKind::Personal);
    let own = account(&scope, "example.supplier", "a-key-that-is-long-enough");
    running.records.change(&scope, "example.supplier", |part| {
        part.account = Some(own);
    });
    let cx = running.context("research");
    let verified = cx.verify(&scope, &part_id("example.supplier")).await;
    assert_eq!(verified, Ok(Verified::Works { note: None }));
}

#[tokio::test]
async fn a_module_learns_what_runs_here() {
    let registry = Registry::default()
        .module(module("research"))
        .plugin(supplier("example.supplier"));
    let running = start(&registry, &[]).expect("a host");
    let installed = running.context("research").parts().installed();
    assert_eq!(installed.report, running.host.report());
    assert_eq!(installed.report.seams.len(), 1);
}

#[tokio::test]
async fn settings_come_with_their_defaults() {
    let mut notes = module("notes");
    let fields = vec![
        Field::whole_number("limit", "Limit", 1, 10).default(3),
        Field::text("tone", "Tone").default("plain"),
    ];
    notes.manifest = notes.manifest.settings(fields);
    let running = start(&Registry::default().module(notes), &[]).expect("a host");
    let scope = running.records.add(WorkspaceKind::Team);
    running.records.change(&scope, "notes", |part| {
        part.settings.insert("limit".to_owned(), json!(5));
    });
    let settings: serde_json::Value = running
        .context("notes")
        .settings(&scope)
        .await
        .expect("settings");
    assert_eq!(settings, json!({ "limit": 5, "tone": "plain" }));
}

#[tokio::test]
async fn a_plugin_reaches_only_the_hosts_it_was_granted() {
    let origin = EnvVar::optional("PINLER_SEARCH_ORIGIN", "Another address.");
    let hosts = vec![
        HostRule::Below("example.com".into()),
        HostRule::InSetting("PINLER_SEARCH_ORIGIN".into()),
    ];
    let wish = Capability::Http(hosts);
    let manifest = plugin("example.caller")
        .env(origin)
        .capability(wish.clone());
    let caller = || Arc::new(calling_rule(manifest.clone()));
    let variables = [("PINLER_SEARCH_ORIGIN", "http://search.internal:9200")];
    let granted = Registry::default()
        .module(module("audits"))
        .operator_plugin(caller(), vec![wish]);
    let running = start(&granted, &variables).expect("a host");
    assert_eq!(
        asks(&running, "https://api.example.com/").await,
        "ConnectionRefused"
    );
    assert_eq!(
        asks(&running, "http://search.internal:9200/").await,
        "ConnectionRefused"
    );
    assert_eq!(
        asks(&running, "https://example.org/").await,
        "HostNotGranted"
    );
    let calls = running.calls.0.lock().expect("the calls").clone();
    assert_eq!(calls.len(), 2, "the refused call never left");
    let hosts = calls[0].as_ref().expect("a list of hosts");
    let by_operator: Vec<bool> = hosts.iter().map(|host| host.by_operator).collect();
    assert_eq!(by_operator, [false, true]);

    let refused = Registry::default()
        .module(module("audits"))
        .operator_plugin(caller(), Vec::new());
    let running = start(&refused, &variables).expect("a host");
    assert_eq!(
        asks(&running, "https://api.example.com/").await,
        "not_granted"
    );
    let plugin = &running.host.installation().plugins()[0];
    assert_eq!(plugin.refused.len(), 1);
}

/// An address can be a secret as a whole, such as one that lets whoever knows it post into a chat.
#[tokio::test]
async fn an_address_that_is_a_secret_opens_its_host_too() {
    let address = EnvVar::optional("PINLER_CHAT_HOOK", "Where messages go.").secret();
    let hosts = vec![HostRule::InSetting("PINLER_CHAT_HOOK".into())];
    let manifest = plugin("example.caller")
        .env(address)
        .capability(Capability::Secrets(vec!["PINLER_CHAT_HOOK".into()]))
        .capability(Capability::Http(hosts));
    let registry = Registry::default()
        .module(module("audits"))
        .plugin(calling_rule(manifest));
    let hook = "https://hooks.chat.example/services/made-up-hook";
    let running = start(&registry, &[("PINLER_CHAT_HOOK", hook)]).expect("a host");
    assert_eq!(asks(&running, hook).await, "ConnectionRefused");
    let elsewhere = asks(&running, "https://example.org/").await;
    assert_eq!(elsewhere, "HostNotGranted");
}

/// Lets the plugin call an address and gives back how it ended.
async fn asks(running: &Running, address: &str) -> String {
    let scope = running.records.add(WorkspaceKind::Team);
    let cx = running.context("audits");
    let rules = cx.contributions::<dyn Asking>(&scope).await.expect("rules");
    let address = Said {
        text: address.to_owned(),
    };
    let said = rules.working[0].contract.ask(&call(), address).await;
    said.expect("an answer").text
}

ever_pinler_core::contract! {
    /// Calls an address.
    trait Asking = "asking" @ 1, Contribution {
        /// Calls it and says how that ended.
        fn ask(Said) -> Said as "ask", resend Safe;
    }
}

struct Caller(ever_pinler_plugin_api::host::HostHandle);

#[ever_pinler_core::async_trait]
impl Asking for Caller {
    async fn ask(
        &self,
        _: &ever_pinler_core::contract::Call,
        input: Said,
    ) -> ever_pinler_core::contract::Answer<Said> {
        let url = Url::parse(&input.text).expect("an address");
        let http = match self.0.http() {
            Ok(http) => http,
            Err(error) => {
                assert_eq!(error.kind, Failure::Halt);
                let text = error.code.into_owned();
                return Ok(Said { text });
            }
        };
        let error = http.send(HttpRequest::get(url)).await.err();
        let reason = error.map_or(Reason::Other, |error| error.reason);
        let text = format!("{reason:?}");
        Ok(Said { text })
    }
}

fn calling_rule(manifest: ever_pinler_plugin_api::manifest::Manifest) -> TestPlugin {
    TestPlugin {
        manifest: manifest.provides::<dyn Asking>(),
        register: |registrar| registrar.provide::<dyn Asking>(|host| Ok(Arc::new(Caller(host)))),
    }
}

#[tokio::test]
async fn a_plugin_uses_the_contracts_it_names_and_no_others() {
    let uses = |manifest: ever_pinler_plugin_api::manifest::Manifest| TestPlugin {
        manifest: manifest.provides::<dyn Search>(),
        register: |registrar| {
            registrar.provide::<dyn Search>(|host| {
                let rules = host.contracts::<dyn Rule>().map(|rules| rules.len());
                let mail = host.contract::<dyn Mail>().map(|_| ());
                let code = |error: ever_pinler_core::contract::CallError| error.code.into_owned();
                let rules = rules.map_or_else(code, |count| count.to_string());
                let mail = mail.map_or_else(code, |()| "mail".to_owned());
                Ok(Arc::new(Voice(format!("{rules}, {mail}"))))
            });
        },
    };
    let registry = Registry::default()
        .module(module("audits"))
        .plugin(rule(plugin("example.a")))
        .plugin(rule(plugin("example.b")))
        .plugin(mail(plugin("example.mail")))
        .plugin(uses(plugin("example.one").uses::<dyn Rule>()))
        .plugin(uses(plugin("example.two").uses::<dyn Mail>()))
        .plugin(uses(plugin("example.none")));
    let running = start(&registry, &[]).expect("a host");
    let scope = running.records.add(WorkspaceKind::Team);
    running
        .records
        .change(&scope, "example.a", |part| part.on = Some(false));
    let cx = running.context("audits");
    for (part, expected) in [
        ("example.one", "1, not_granted"),
        ("example.two", "not_granted, mail"),
        ("example.none", "not_granted, not_granted"),
    ] {
        let built = cx.connected::<dyn Search>(&scope, &part_id(part)).await;
        let said = built.expect("it is built").say(&call(), Nothing {}).await;
        assert_eq!(said.expect("a word").text, expected, "{part}");
    }
}

#[tokio::test]
async fn a_stopped_host_is_gone_although_modules_still_hold_it() {
    let registry = Registry::default().module(notes_module());
    let running = start(&registry, &[]).expect("a host");
    let cx = running.context("notes").clone();
    drop(running);
    let answer = cx.provider::<dyn Notes>().await.map(|_| ());
    assert_eq!(answer, Err(Unavailable::failed("the server stops")));
}
