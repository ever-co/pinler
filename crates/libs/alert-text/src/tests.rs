// SPDX-License-Identifier: Apache-2.0
use ever_pinler_alert_sink_api::testing::conformance::{KINDS, event};

use super::*;

const APP: &str = "https://app.example.com";
const PROJECT: &str = "https://app.example.com/projects/0195a000-0000-7000-8000-00000000b001";

/// The links of an alert of this kind, as `label address`.
fn linked(trigger: &str) -> Vec<String> {
    let text = AlertText::of(&event(1, trigger), Some(APP));
    text.leads(|link| format!("{} {}", link.label, link.url))
}

fn headline_of(trigger: &str) -> String {
    AlertText::of(&event(1, trigger), None).headline
}

#[test]
fn each_kind_of_the_first_release_keeps_its_headline() {
    let headlines = KINDS.map(headline_of);
    assert_eq!(
        headlines,
        [
            "A research check failed",
            "Organic rank moved up from 7 to 3",
            "A destination no longer lists your product",
            "A reply needs you",
            "A draft is ready to read",
            "A page now mentions your product",
            "A page no longer mentions your product",
            "Submissions changed this week",
            "Clicks from search fell",
            "A page left the search index",
            OTHER,
        ]
    );
}

/// The inbox names these too: a kind Pinler raises itself never reads as an unknown one outside of it.
#[test]
fn the_kinds_added_since_say_what_happened_and_where_to_act() {
    let kinds = [
        ("destinations-found", "/submissions"),
        ("link-back-missing", "/submissions"),
        ("visibility-late", "/visibility/engines"),
        ("visibility-ceiling", "/visibility/cost"),
        ("visibility-answers-leaving", "/visibility/settings"),
        ("visibility-drop", "/visibility?days=7"),
        ("visibility-content-gap", "/visibility/sources"),
        ("visibility-weekly", "/visibility"),
        ("visibility-new-competitor", "/visibility/brand"),
        ("clicks-fell", "/site-data"),
        ("page-left-index", "/site-data/indexing"),
    ];
    for (trigger, page) in kinds {
        assert_ne!(headline_of(trigger), OTHER, "{trigger}");
        let first = linked(trigger).into_iter().next().unwrap_or_default();
        assert!(first.ends_with(&format!("{PROJECT}{page}")), "{first}");
    }
}

#[test]
fn a_larger_or_an_equal_position_reads_as_down() {
    let mut fell = event(1, "rank-changed");
    for now in [7, 12] {
        fell.current_position = Some(now);
        let expected = format!("Organic rank moved down from 7 to {now}");
        assert_eq!(AlertText::of(&fell, None).headline, expected);
    }
}

#[test]
fn a_message_leads_to_the_page_where_a_person_acts_and_to_the_runs() {
    let run = format!("Open the run {PROJECT}/runs/0195a000-0000-7000-8000-00000000c001");
    let earlier = format!("Previous run {PROJECT}/runs/0195a000-0000-7000-8000-00000000c000");
    assert_eq!(linked("rank-changed"), [run.clone(), earlier]);
    let submissions = format!("Open Submissions {PROJECT}/submissions");
    assert_eq!(linked("listing-removed"), [submissions, run.clone()]);
    let mentions = format!("Open Mentions {PROJECT}/mentions");
    assert_eq!(linked("pitch-drafted"), [mentions, run.clone()]);
    assert_eq!(linked("a-later-kind"), [run]);
}

#[test]
fn without_an_origin_a_message_names_the_project_and_the_run() {
    let text = |trigger| AlertText::of(&event(1, trigger), None).leads(|link| link.url.clone());
    let project = "Project 0195a000-0000-7000-8000-00000000b001";
    let with_a_run = format!("{project}, run 0195a000-0000-7000-8000-00000000c001.");
    assert_eq!(text("run-failed"), [with_a_run]);
    assert_eq!(text("clicks-fell"), [format!("{project}.")]);
}

#[test]
fn the_time_is_told_in_utc_to_the_minute() {
    let observed = |event: &AlertEvent| AlertText::of(event, None).observed;
    let mut seen = event(1, "run-failed");
    assert_eq!(observed(&seen), "Observed 2026-03-02 at 08:55 UTC.");
    let two_hours_east = UtcOffset::from_hms(2, 0, 0);
    let two_hours_east = two_hours_east.unwrap_or_else(|why| panic!("{why}"));
    seen.observed_at = seen.observed_at.to_offset(two_hours_east);
    assert_eq!(observed(&seen), "Observed 2026-03-02 at 08:55 UTC.");
}
