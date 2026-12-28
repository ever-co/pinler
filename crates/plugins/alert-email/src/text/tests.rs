// SPDX-License-Identifier: Apache-2.0
use std::collections::HashMap;

use ever_pinler_alert_sink_api::testing::conformance::event;
use ever_pinler_alert_text::{origin, testing};
use ever_pinler_core::env::Env;
use ever_pinler_golden_cases::cases;

use super::*;

#[test]
fn with_an_origin_the_message_links_to_the_panel_and_the_runs() {
    let text = body(&event(1, "rank-changed"), Some("https://app.example.com"));
    let expected = [
        "Organic rank moved up from 7 to 3.",
        "Observed 2026-03-02 at 08:55 UTC.",
        "",
        "Open the run: https://app.example.com/projects/0195a000-0000-7000-8000-00000000b001/runs/0195a000-0000-7000-8000-00000000c001",
        "Previous run: https://app.example.com/projects/0195a000-0000-7000-8000-00000000b001/runs/0195a000-0000-7000-8000-00000000c000",
        "",
        "This address is on the research alert list of a Pinler workspace.",
    ];
    assert_eq!(text, expected.join("\n"));
}

#[test]
fn without_an_origin_the_message_names_the_project_and_the_run() {
    let text = body(&event(1, "run-failed"), None);
    let line =
        "Project 0195a000-0000-7000-8000-00000000b001, run 0195a000-0000-7000-8000-00000000c001.";
    assert_eq!(text.lines().nth(3), Some(line));
}

/// Every message the old channel wrote, line by line.
#[test]
fn each_recorded_message_reads_as_it_did() {
    let recorded = cases!("alerts/email-messages");
    for message in testing::messages(recorded.text) {
        let settings: HashMap<String, String> = message.settings;
        let env = Env::from_source(settings).declared(&origin::variables());
        let origin = origin::web(&env.expect("both are optional")).expect("an origin");
        let sent = &message.output["transports"][0]["messages"][0];
        let event = &message.event;
        let name = &message.name;
        assert_eq!(sent["subject"], subject(event), "{name}");
        assert_eq!(sent["text"], body(event, origin.as_deref()), "{name}");
    }
}

#[test]
fn the_alert_of_a_fall_opens_the_week_it_speaks_of() {
    let text = body(
        &event(1, "visibility-drop"),
        Some("https://app.example.com"),
    );
    assert!(text.contains("/visibility?days=7\n"), "{text}");
}

#[test]
fn an_alert_that_says_more_says_it_before_its_links() {
    let mut weekly = event(1, "visibility-weekly");
    weekly.run_id = None;
    weekly.details = vec!["Visibility: 42% in 1,204 answers.".to_owned()];
    let text = body(&weekly, Some("https://app.example.com"));
    let lines: Vec<&str> = text.lines().collect();
    let expected = [
        "Your week in the answers of the engines.",
        "Observed 2026-03-02 at 08:55 UTC.",
        "",
        "Visibility: 42% in 1,204 answers.",
        "",
        "Open Visibility: https://app.example.com/projects/0195a000-0000-7000-8000-00000000b001/visibility",
    ];
    assert_eq!(lines[..6], expected);
}
