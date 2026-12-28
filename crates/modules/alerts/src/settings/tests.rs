// SPDX-License-Identifier: Apache-2.0
//! The loader rule of the old server: the list is trimmed, empty entries are skipped, each names its compiled channel
//! by the path or the package name of its module, in its order, and the grants are a map of lists.

use std::collections::HashMap;

use ever_pinler_core::env::Env;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::WorkspaceName;
use ever_pinler_core::principal::{Workspace, WorkspaceKind};
use serde_json::json;
use uuid::Uuid;

use super::{GRANTS, MODULES, Settings, variables};

fn read(pairs: &[(&str, &str)]) -> Result<Settings, Vec<String>> {
    let values: HashMap<String, String> = pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect();
    let env = Env::from_source(values).declared(&variables());
    Settings::of(&env.expect("both variables may be absent"))
}

fn listed(value: &str) -> Result<Vec<String>, Vec<String>> {
    read(&[(MODULES, value)]).map(|settings| settings.listed)
}

fn named(name: &'static str, id: u128) -> Workspace {
    Workspace {
        id: WorkspaceId(Uuid::from_u128(id)),
        name: WorkspaceName::from_static(name),
        kind: WorkspaceKind::Operator,
    }
}

#[test]
fn nothing_set_lists_and_grants_nothing() {
    assert_eq!(read(&[]), Ok(Settings::default()));
    assert!(Settings::default().grants_nothing());
    assert_eq!(listed(" , ,"), Ok(Vec::new()));
}

#[test]
fn paths_and_package_names_select_the_compiled_channels_in_their_order() {
    let value = " /srv/packages/plugins/alert-webhook/index.mjs ,, @ever-pinler/alert-sink-email ,";
    assert_eq!(
        listed(value),
        Ok(vec!["webhook".to_owned(), "email".to_owned()])
    );
    let checkout = r"C:\work\pinler\packages\plugins\alert-email\index.mjs";
    assert_eq!(listed(checkout), Ok(vec!["email".to_owned()]));
    let relative = "./packages/plugins/alert-email/index.mjs";
    assert_eq!(listed(relative), Ok(vec!["email".to_owned()]));
}

#[test]
fn a_module_of_the_operators_own_stops_the_start_with_its_name() {
    let own = [
        "/opt/channels/pager.mjs",
        "/opt/channels/alert-email/index.mjs",
        "@example/alert-sink-email",
        "/srv/packages/plugins/alert-email/main.mjs",
    ];
    for entry in own {
        let sentence = format!(
            "PINLER_ALERT_SINK_MODULES names {entry}, a channel module of the operator's own, which this server cannot run yet."
        );
        assert_eq!(
            listed(&format!("@ever-pinler/alert-sink-email, {entry}")),
            Err(vec![sentence])
        );
    }
}

/// The receipts keep the id they had, which is not the name of their module.
#[test]
fn every_channel_of_the_old_server_is_selected_by_either_name() {
    let channels = [
        ("email", "email"),
        ("file", "local-file"),
        ("slack", "slack"),
        ("telegram", "telegram"),
        ("webhook", "webhook"),
    ];
    for (name, id) in channels {
        let path = format!("/srv/packages/plugins/alert-{name}/index.mjs");
        assert_eq!(listed(&path), Ok(vec![id.to_owned()]));
        let package = format!("@ever-pinler/alert-sink-{name}");
        assert_eq!(listed(&package), Ok(vec![id.to_owned()]));
    }
}

#[test]
fn a_second_channel_the_inbox_or_an_id_of_the_wrong_shape_is_invalid() {
    let invalid = vec!["Invalid or duplicate research alert sink.".to_owned()];
    let twice = "@ever-pinler/alert-sink-email, /srv/packages/plugins/alert-email/index.mjs";
    assert_eq!(listed(twice), Err(invalid.clone()));
    assert_eq!(
        listed("@ever-pinler/alert-sink-inbox"),
        Err(invalid.clone())
    );
    let long = format!("@ever-pinler/alert-sink-{}", "a".repeat(65));
    for entry in [
        "@ever-pinler/alert-sink-Email",
        "@ever-pinler/alert-sink-",
        "@ever-pinler/alert-sink-9",
        &long,
    ] {
        assert_eq!(listed(entry), Err(invalid.clone()), "{entry}");
    }
    let longest = format!("@ever-pinler/alert-sink-{}", "a".repeat(64));
    assert_eq!(listed(&longest), Ok(vec!["a".repeat(64)]));
}

#[test]
fn grants_are_a_map_of_lists_or_the_start_stops() {
    let grants = json!({
        "acme": ["email", "webhook", "elsewhere"],
        named("other", 0x2).id.uuid().to_string(): ["email"],
        "empty": [],
    });
    let grants = grants.to_string();
    let modules = "@ever-pinler/alert-sink-webhook, @ever-pinler/alert-sink-email";
    let settings = read(&[(MODULES, modules), (GRANTS, &grants)]).expect("sound settings");
    let by_name = named("acme", 0x1);
    assert_eq!(settings.granted(&by_name), ["webhook", "email"]);
    assert_eq!(settings.granted(&named("other", 0x2)), ["email"]);
    let nothing = Vec::<&str>::new();
    assert_eq!(settings.granted(&named("empty", 0x3)), nothing);
    assert_eq!(settings.granted(&named("acme-two", 0x4)), nothing);

    let invalid = vec!["Invalid tenant research alert sink grants.".to_owned()];
    for value in ["[]", r#"{"a": "email"}"#, r#"{"a": [1]}"#, "not json"] {
        assert_eq!(read(&[(GRANTS, value)]), Err(invalid.clone()), "{value}");
    }
    let both = read(&[(MODULES, "@ever-pinler/alert-sink-inbox"), (GRANTS, "[]")]);
    let mut every = vec!["Invalid or duplicate research alert sink.".to_owned()];
    every.extend(invalid);
    assert_eq!(both, Err(every));
}
