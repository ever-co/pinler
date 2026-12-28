// SPDX-License-Identifier: Apache-2.0
//! The way out for mail is there for every workspace, and an installation can do without it.

use axum::http::{Method, StatusCode};
use ever_pinler_api::compose;
use ever_pinler_core::PLATFORM_VERSION;
use ever_pinler_core::env::Env;
use ever_pinler_core::name::ModuleId;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::PartKind;
use ever_pinler_plugin_host::{Installation, MODULES_VARIABLE};
use ever_pinler_test_utils::{operator_of, two_workspaces};
use serde_json::json;

use crate::server::Server;

/// The modules of this build besides these, as an operator lists them.
fn all_but(left_out: &[&str]) -> String {
    let parts = compose().manifests();
    let modules = parts.iter().filter(|part| part.kind == PartKind::Module);
    let ids = modules.map(|part| part.id.as_str());
    let wanted: Vec<&str> = ids.filter(|id| !left_out.contains(id)).collect();
    wanted.join(",")
}

#[tokio::test]
async fn no_workspace_switches_off_the_way_out_for_mail_or_what_it_needs() {
    let server = Server::start(&compose(), &[]).await;
    let owner = operator_of(&two_workspaces()[0]);
    for (module, sentence) in [
        ("delivery", "Delivery is always on."),
        (
            "people",
            "People stays on, because Inbox, Delivery and Audiences need it.",
        ),
    ] {
        let path = format!("/v1/platform/modules/{module}");
        let off = Some(json!({ "on": false }));
        let (status, answer) = server.ask(&owner, (Method::PATCH, &path), off).await;
        assert_eq!(status, StatusCode::CONFLICT, "{module}: {answer}");
        assert_eq!(answer["message"], sentence);
    }
}

#[tokio::test]
async fn an_installation_without_it_starts() {
    let wanted = all_but(&["delivery"]);
    let server = Server::start(&compose(), &[(MODULES_VARIABLE, &wanted)]).await;
    let modules = server.modules();
    let modules: Vec<&str> = modules.iter().map(ModuleId::as_str).collect();
    assert!(modules.contains(&"people"));
    assert!(!modules.contains(&"delivery"));
}

#[test]
fn it_does_not_start_without_the_people_it_asks_for() {
    let wanted = [(MODULES_VARIABLE.to_owned(), all_but(&["people"]))];
    let env = Env::from_source(std::collections::HashMap::from(wanted));
    let version = Version::parse(PLATFORM_VERSION).expect("a version");
    let refused = Installation::of(&compose(), &env, &version).expect_err("people is missing");
    let sentence = "delivery requires people.contacts@1, which the module people offers and PINLER_MODULES leaves out";
    assert!(refused.0.iter().any(|line| line == sentence), "{refused}");
}
