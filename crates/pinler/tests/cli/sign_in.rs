// SPDX-License-Identifier: Apache-2.0
//! Signing in and out with the built program against a stand-in server.

use super::support::{KEY, Pinler, Reply, StandIn, everything_in};
use serde_json::json;

#[test]
fn a_key_from_the_input_signs_in_and_never_shows() {
    let server = StandIn::start(|_| None);
    let pinler = Pinler::new(&server.address);
    let ran = pinler.with(&["login", "--json"], &[], Some(&format!("{KEY}\n")));
    assert_eq!(ran.code, 0, "{}", ran.all());
    let signed = ran.json();
    assert_eq!(signed["access"], "read");
    assert_eq!(signed["keyIn"], "file");
    assert!(!ran.all().contains(KEY));
    let settings = std::fs::read_to_string(pinler.config().join("settings.json")).expect("saved");
    assert!(!settings.contains(KEY), "the settings hold no key");
    let seen = server.seen();
    assert_eq!(seen[0].path, "/v1/providers");
    assert_eq!(
        seen[0].header("authorization"),
        Some(&*format!("Bearer {KEY}"))
    );
    let who = pinler.run(&["whoami", "--json"]).json();
    assert_eq!(who["access"], "read");
    assert_eq!(who["signIn"], signed["signIn"]);
}

#[test]
fn a_refused_key_is_not_kept() {
    let server = StandIn::start(|_| None);
    let pinler = Pinler::new(&server.address);
    let other = "pnl_anotherMadeUpKeyThatTheServerRefuses012345";
    let ran = pinler.with(&["login"], &[], Some(other));
    assert_eq!(ran.code, 3, "{}", ran.all());
    assert!(ran.err.contains("did not accept your key"), "{}", ran.err);
    assert!(!ran.all().contains(other));
    assert!(!everything_in(pinler.folder.path()).contains(other));
}

#[test]
fn a_key_on_the_command_line_is_refused_and_not_repeated() {
    let pinler = Pinler::new("http://127.0.0.1:9");
    for words in [
        &["login", "--key", KEY][..],
        &["login", KEY],
        &["login", "--key=pnl_x"],
    ] {
        let ran = pinler.run(words);
        assert_eq!(ran.code, 2, "{words:?}: {}", ran.all());
        assert!(!ran.all().contains("pnl_"), "{}", ran.all());
    }
}

#[test]
fn without_a_key_the_advice_is_to_sign_in() {
    let server = StandIn::start(|_| None);
    let pinler = Pinler::new(&server.address);
    let ran = pinler.run(&["api", "list-projects"]);
    assert_eq!(ran.code, 3, "{}", ran.all());
    assert!(ran.err.contains("pinler login"), "{}", ran.err);
    assert!(server.seen().is_empty(), "nothing was asked");
    let ran = pinler.run(&["whoami", "--json"]);
    assert_eq!(ran.code, 3);
    assert_eq!(ran.error()["error"]["kind"], "not_signed_in");
}

#[test]
fn a_key_from_the_environment_needs_no_sign_in() {
    let server = StandIn::start(|_| None);
    let pinler = Pinler::new(&server.address);
    let ran = pinler.with(&["whoami", "--json"], &[("PINLER_API_KEY", KEY)], None);
    assert_eq!(ran.code, 0, "{}", ran.all());
    assert_eq!(ran.json()["access"], "read");
}

#[test]
fn signing_out_forgets_the_key() {
    let server = StandIn::start(|_| None);
    let pinler = Pinler::signed_in(&server.address);
    let ran = pinler.run(&["logout"]);
    assert_eq!(ran.code, 0, "{}", ran.all());
    assert!(!everything_in(&pinler.config()).contains(KEY));
    assert_eq!(pinler.run(&["whoami"]).code, 3);
}

#[test]
fn sign_ins_are_listed_and_changed() {
    let server = StandIn::start(|_| None);
    let pinler = Pinler::new(&server.address);
    for name in ["one", "two"] {
        let ran = pinler.with(&["login", "--name", name], &[], Some(KEY));
        assert_eq!(ran.code, 0, "{}", ran.all());
    }
    let listed = pinler.run(&["use", "--json"]).json();
    assert_eq!(
        listed[1],
        json!({ "name": "two", "server": server.address, "current": true, "project": null })
    );
    assert_eq!(pinler.run(&["use", "one", "--quiet"]).out, "one\n");
    let ran = pinler.run(&["use", "three"]);
    assert_eq!(ran.code, 5);
    assert!(ran.err.contains("one, two"), "{}", ran.err);
    let ran = pinler.run(&["--workspace", "two", "whoami", "--json"]);
    assert_eq!(ran.json()["signIn"], "two");
}

#[test]
fn a_key_does_not_travel_over_an_open_line() {
    let pinler = Pinler::new("http://api.example.test");
    let ran = pinler.with(&["login"], &[], Some(KEY));
    assert_eq!(ran.code, 2, "{}", ran.all());
    assert!(ran.err.contains("not encrypted"), "{}", ran.err);
}

#[test]
fn a_server_that_repeats_the_key_does_not_show_it() {
    let server = StandIn::start(|seen| {
        (seen.path == "/v1/providers")
            .then(|| Reply::refused(403, &format!("The key {KEY} has no access.")))
    });
    let pinler = Pinler::new(&server.address);
    let ran = pinler.with(&["login"], &[], Some(KEY));
    assert_eq!(ran.code, 4, "{}", ran.all());
    assert!(!ran.all().contains(KEY), "{}", ran.all());
    assert!(ran.err.contains("[hidden]"), "{}", ran.err);
}
