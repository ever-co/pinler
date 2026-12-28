// SPDX-License-Identifier: Apache-2.0
//! The text of a pitch, its findings, its recipient, and what an approval of it covers.

use ever_pinler_golden_cases::{GoldenError, cases, check};
use ever_pinler_page_text::ContactPoint;
use ever_pinler_text_rules::passages::{links_in_text, quoted_passages};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::domain::pitches::batch::{Approval, Passed, batch_approval};
use crate::domain::pitches::checks::{Context, blocking, pitch_checks};
use crate::domain::pitches::message::{Draft, Sender, footer_text};
use crate::domain::pitches::recipient::{default_recipient, merge_contacts};
use crate::domain::pitches::region::{consent_region, page_language_tag};

#[test]
fn the_footer_says_who_writes_as_before() -> Result<(), GoldenError> {
    check(
        cases!("mentions/footer-text"),
        |(sender,): (Option<Sender>,)| footer_text(sender.as_ref()),
    )
}

#[test]
fn the_text_ends_with_the_footer_as_before() -> Result<(), GoldenError> {
    check(cases!("mentions/pitch-text"), |(draft,): (Draft,)| {
        draft.text()
    })
}

#[test]
fn an_approval_covers_what_it_covered_before() -> Result<(), GoldenError> {
    check(cases!("mentions/pitch-hash"), |(draft,): (Draft,)| {
        draft.content_hash()
    })
}

#[test]
fn a_mail_app_opens_with_the_message_as_before() -> Result<(), GoldenError> {
    check(cases!("mentions/pitch-handoff"), |(draft,): (Draft,)| {
        draft.handoff()
    })
}

/// The first message of a thread is the usual one, so the old function took the rules only where they differ.
#[derive(Deserialize)]
#[serde(untagged)]
enum Checked {
    Usual(Draft, Context),
    WithRules(Draft, Context, Rules),
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Rules {
    own_link: bool,
}

#[test]
fn a_pitch_is_checked_as_before() -> Result<(), GoldenError> {
    check(cases!("mentions/pitch-checks"), |checked: Checked| {
        let (draft, context, needs_own_link) = match checked {
            Checked::Usual(draft, context) => (draft, context, true),
            Checked::WithRules(draft, context, rules) => (draft, context, rules.own_link),
        };
        let found = pitch_checks(&draft, &context, needs_own_link);
        let held = blocking(&found);
        assert!(found.iter().take(held.len()).eq(held));
        found
    })
}

#[test]
fn a_quote_is_found_as_before() -> Result<(), GoldenError> {
    check(cases!("mentions/quoted-passages"), |(text,): (String,)| {
        json!(quoted_passages(&text))
    })
}

#[test]
fn a_link_is_found_as_before() -> Result<(), GoldenError> {
    check(cases!("mentions/links-in-text"), |(text,): (String,)| {
        json!(links_in_text(&text))
    })
}

#[test]
fn a_page_says_its_language_as_before() -> Result<(), GoldenError> {
    check(cases!("mentions/page-language-tag"), |(html,): (String,)| {
        page_language_tag(&html)
    })
}

#[test]
fn a_site_belongs_to_a_region_as_before() -> Result<(), GoldenError> {
    check(
        cases!("mentions/consent-region"),
        |(host, tag): (String, Option<String>)| consent_region(&host, tag.as_deref()),
    )
}

#[test]
fn a_pitch_goes_to_the_address_it_went_to_before() -> Result<(), GoldenError> {
    check(
        cases!("mentions/default-recipient"),
        |(contacts, page): (Vec<ContactPoint>, String)| {
            default_recipient(&contacts, &page).cloned()
        },
    )
}

#[test]
fn two_pages_give_their_contact_points_together_as_before() -> Result<(), GoldenError> {
    check(
        cases!("mentions/merge-contacts"),
        |(first, more): (Vec<ContactPoint>, Vec<ContactPoint>)| merge_contacts(first, more),
    )
}

#[test]
fn an_entry_of_a_batch_is_read_as_before() -> Result<(), GoldenError> {
    check(
        cases!("mentions/batch-approval"),
        |(entry,): (Value,)| match batch_approval(&entry) {
            Ok(Approval {
                written,
                content_hash,
                ..
            }) => json!({ "pitchId": written, "contentHash": content_hash }),
            Err(Passed { written, reason }) => json!({ "pitchId": written, "reason": reason }),
        },
    )
}
