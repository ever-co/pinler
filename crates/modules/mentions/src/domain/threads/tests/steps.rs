// SPDX-License-Identifier: Apache-2.0
//! What a reply asks for, what a message keeps from its thread, and what to do next.

use ever_pinler_destinations::listing::PageState;
use ever_pinler_golden_cases::{GoldenError, cases, check, check_refusals};
use ever_pinler_text_rules::limits::outreach as limits;
use serde::Deserialize;
use serde_json::json;

use crate::domain::pitches::checks::Context;
use crate::domain::pitches::message::Draft;
use crate::domain::pitches::refusals::prospect_filter;
use crate::domain::threads::kinds::{PitchPurpose, ReplyOrigin, RequestKind, ThreadState};
use crate::domain::threads::placement::placement;
use crate::domain::threads::refusals::state_filter;
use crate::domain::threads::requests::{ReplyRequest, reply_requests, state_after_reply};
use crate::domain::threads::steps::{
    needs_own_link, next_step, outreach_checks, quote_source, reply_subject,
};
use crate::domain::threads::timing::FollowUpSettings;

#[test]
fn a_reply_asks_for_what_it_asked_before() -> Result<(), GoldenError> {
    check(cases!("mentions/reply-requests"), |(text,): (String,)| {
        reply_requests(&text)
    })
}

#[test]
fn a_reply_moves_its_thread_as_before() -> Result<(), GoldenError> {
    check(
        cases!("mentions/state-after-reply"),
        |(requests,): (Vec<ReplyRequest>,)| state_after_reply(&requests),
    )
}

#[test]
fn a_reply_keeps_the_subject_as_before() -> Result<(), GoldenError> {
    check(cases!("mentions/reply-subject"), |(subject,): (String,)| {
        reply_subject(&subject)
    })
}

#[test]
fn a_message_links_the_product_when_it_had_to_before() -> Result<(), GoldenError> {
    check(
        cases!("mentions/check-rules"),
        |(purpose,): (PitchPurpose,)| json!({ "ownLink": needs_own_link(purpose) }),
    )
}

#[test]
fn a_message_of_a_thread_is_checked_as_before() -> Result<(), GoldenError> {
    check(
        cases!("mentions/outreach-checks"),
        |(draft, context, purpose): (Draft, Context, PitchPurpose)| {
            outreach_checks(&draft, &context, purpose)
        },
    )
}

#[test]
fn a_quote_comes_from_where_it_came_before() -> Result<(), GoldenError> {
    check(
        cases!("mentions/quote-source"),
        |(purpose, page, replies): (PitchPurpose, Option<String>, Vec<String>)| {
            quote_source(purpose, page.as_deref(), &replies)
        },
    )
}

/// The old list had no sentence for a state it did not know.
#[test]
fn every_state_names_the_step_it_named_before() -> Result<(), GoldenError> {
    check(cases!("mentions/thread-next-step"), |(state,): (String,)| {
        ThreadState::parse(&state).map(next_step)
    })
}

#[derive(Deserialize)]
struct Page {
    state: PageState,
    mentions: bool,
}

#[test]
fn a_look_at_the_page_moves_the_thread_as_before() -> Result<(), GoldenError> {
    check(
        cases!("mentions/placement-result"),
        |(state, page, product): (ThreadState, Page, String)| {
            placement(state, page.state, page.mentions, &product)
        },
    )
}

/// The old refusal left out two of the states the filter takes, which it now names (T1385).
#[test]
fn a_list_of_threads_is_asked_for_a_state_as_before() -> Result<(), GoldenError> {
    let as_before = |said: &str| said.replace("agreed, live, removed, ", "agreed, ");
    check_refusals(
        cases!("mentions/thread-state-filter"),
        |words: Vec<String>| state_filter(words.first().map(String::as_str)).map_err(as_before),
    )
}

/// The old filter gave the text back.
#[test]
fn a_list_of_threads_is_asked_for_a_prospect_as_before() -> Result<(), GoldenError> {
    check_refusals(
        cases!("mentions/thread-prospect-filter"),
        |ids: Vec<String>| {
            let asked = prospect_filter(ids.first().map(String::as_str))?;
            Ok::<_, &str>(asked.and(ids.into_iter().next()))
        },
    )
}

#[test]
fn a_thread_has_the_limits_and_words_it_had_before() -> Result<(), GoldenError> {
    let settable = ThreadState::ALL.iter().filter(|state| state.is_settable());
    let settable: Vec<&ThreadState> = settable.collect();
    let (days, limits_of_all) = (FollowUpSettings::DAYS, FollowUpSettings::LIMITS);
    check(cases!("mentions/thread-limits"), |[]: [(); 0]| {
        json!({
            "threadStates": ThreadState::ALL, "settableThreadStates": settable, "pitchPurposes": PitchPurpose::ALL,
            "replyOrigins": ReplyOrigin::ALL, "replyRequestKinds": RequestKind::ALL,
            "outreachLimits": { "replyText": limits::REPLY_TEXT, "note": limits::NOTE },
            "followUpDefaults": FollowUpSettings::DEFAULT,
            "followUpRanges": {
                "days": { "min": days.start(), "max": days.end() },
                "limit": { "min": limits_of_all.start(), "max": limits_of_all.end() },
            },
        })
    })
}
