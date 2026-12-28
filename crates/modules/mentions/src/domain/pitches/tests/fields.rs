// SPDX-License-Identifier: Apache-2.0
//! How the parts of a pitch change, and when it cannot go on.

use ever_pinler_golden_cases::{GoldenError, cases, check, check_refusals};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::domain::pitches::fields::{Change, Fields, Known, default_kind, said, written_subject};
use crate::domain::pitches::kinds::PitchState;
use crate::domain::pitches::refusals::{
    Stopped, closed_message, pitch_refusal, prospect_filter, state_filter,
};
use crate::domain::threads::kinds::PitchPurpose;

#[derive(Deserialize)]
struct Reason {
    kind: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Reading {
    links_product: Option<bool>,
    mentions_product: Option<bool>,
}

#[test]
fn a_page_gets_the_request_it_got_before() -> Result<(), GoldenError> {
    check(
        cases!("mentions/default-pitch-kind"),
        |(reasons, reading): (Vec<Reason>, Option<Reading>)| {
            let has = |kind: &str| reasons.iter().any(|reason| reason.kind == kind);
            default_kind(Known {
                is_ranking_list: has("ranking-list"),
                is_cited: has("cited"),
                names_product: reading.as_ref().and_then(|page| page.mentions_product),
                links_product: reading.as_ref().and_then(|page| page.links_product),
            })
        },
    )
}

#[test]
fn a_row_gives_its_parts_as_before() -> Result<(), GoldenError> {
    check(cases!("mentions/fields-of"), |(row,): (Fields,)| row)
}

#[test]
fn a_row_gives_what_an_approval_covers_as_before() -> Result<(), GoldenError> {
    check(cases!("mentions/draft-of"), |(row,): (Fields,)| row.draft())
}

fn parts() -> Fields {
    let row = serde_json::json!({
        "kind": "add-to-list", "recipient": "desk@example.org", "recipientName": null,
        "targetUrl": "https://chairbook.example.com/", "subject": "One", "body": "Two", "footer": "Three",
    });
    serde_json::from_value(row).expect("the parts of a pitch")
}

/// The old helper took values of every type. The name of the recipient carries them here as JSON.
#[test]
fn a_part_that_is_not_named_stays_as_before() -> Result<(), GoldenError> {
    let name = |value: &Value| (!value.is_null()).then(|| value.to_string());
    check(cases!("mentions/kept"), |values: Vec<Value>| {
        let (current, next) = match values.as_slice() {
            [current] => (current, None),
            [next, current] => (current, Some(name(next))),
            _ => panic!("a value and the one before it"),
        };
        let before = Fields {
            recipient_name: name(current),
            ..parts()
        };
        let after = before.changed(Change {
            recipient_name: next,
            ..Change::default()
        });
        let text = after.recipient_name.as_deref().unwrap_or("null");
        serde_json::from_str::<Value>(text).expect("JSON")
    })
}

#[test]
fn an_address_is_kept_in_lower_case_as_before() -> Result<(), GoldenError> {
    check(
        cases!("mentions/lower-or-null"),
        |(address,): (Option<String>,)| {
            let change = Change {
                recipient: Some(address),
                ..Change::default()
            };
            parts().changed(change).recipient
        },
    )
}

#[test]
fn a_change_touches_only_the_parts_it_names() {
    let change = Change {
        subject: Some("New".to_owned()),
        target_url: Some("https://chairbook.example.com/new".to_owned()),
        ..Change::default()
    };
    let changed = parts().changed(change);
    let expected = Fields {
        subject: "New".to_owned(),
        target_url: "https://chairbook.example.com/new".to_owned(),
        ..parts()
    };
    assert_eq!(changed, expected);
    assert_eq!(parts().changed(Change::default()), parts());
}

#[derive(Deserialize)]
struct Current {
    purpose: PitchPurpose,
    subject: String,
}

#[test]
fn a_thread_keeps_its_subject_as_before() -> Result<(), GoldenError> {
    check(
        cases!("mentions/written-subject"),
        |(current, proposed): (Current, String)| {
            written_subject(current.purpose, &current.subject, &proposed).to_owned()
        },
    )
}

/// The facts of the old case, in the order the old file has them.
#[derive(Deserialize, Serialize)]
struct Facts {
    salons: u32,
    countries: Vec<String>,
}

#[derive(Deserialize)]
struct Profile {
    summary: String,
    description: String,
    facts: Option<Facts>,
}

#[test]
fn a_profile_says_what_it_said_before() -> Result<(), GoldenError> {
    check(
        cases!("mentions/profile-text"),
        |(profile,): (Option<Profile>,)| {
            profile.map_or_else(String::new, |profile| {
                said(
                    &profile.summary,
                    &profile.description,
                    profile.facts.as_ref(),
                )
            })
        },
    )
}

#[derive(Deserialize)]
struct Stated {
    state: String,
}

#[test]
fn a_pitch_is_open_when_it_was_before() -> Result<(), GoldenError> {
    check(cases!("mentions/is-open"), |(row,): (Stated,)| {
        PitchState::parse(&row.state).is_some_and(PitchState::is_open)
    })
}

#[derive(Deserialize)]
struct Closed {
    state: PitchState,
}

#[test]
fn a_closed_pitch_says_what_it_said_before() -> Result<(), GoldenError> {
    check(cases!("mentions/closed-message"), |(row,): (Closed,)| {
        closed_message(row.state)
    })
}

#[derive(Deserialize)]
struct Prospect {
    state: String,
    host: String,
}

#[test]
fn a_pitch_is_refused_as_before() -> Result<(), GoldenError> {
    check(
        cases!("mentions/pitch-refusal"),
        |(prospect, blocked): (Prospect, Vec<String>)| {
            pitch_refusal(prospect.state == "shortlisted", &prospect.host, &blocked)
        },
    )
}

#[derive(Deserialize)]
struct Failure {
    kind: String,
    message: String,
}

#[test]
fn a_write_that_failed_says_what_it_said_before() -> Result<(), GoldenError> {
    check(
        cases!("mentions/failure-message"),
        |(failure, stage): (Failure, String)| {
            let stopped = match (failure.kind.as_str(), stage.as_str()) {
                ("unreadable" | "http", _) => Stopped::Refused(&failure.message),
                ("plain", "model") => Stopped::Model(&failure.message),
                _ => Stopped::Unknown,
            };
            stopped.sentence().to_owned()
        },
    )
}

#[test]
fn a_list_of_pitches_is_asked_for_a_state_as_before() -> Result<(), GoldenError> {
    check_refusals(
        cases!("mentions/pitch-state-filter"),
        |words: Vec<String>| state_filter(words.first().map(String::as_str)),
    )
}

/// The old filter gave the text back.
#[test]
fn a_list_of_pitches_is_asked_for_a_prospect_as_before() -> Result<(), GoldenError> {
    check_refusals(
        cases!("mentions/pitch-prospect-filter"),
        |ids: Vec<String>| {
            let asked = prospect_filter(ids.first().map(String::as_str))?;
            Ok::<_, &str>(asked.and(ids.into_iter().next()))
        },
    )
}
