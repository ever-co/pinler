// SPDX-License-Identifier: Apache-2.0
//! The numbers, the words and the sentences of a pitch.

use ever_pinler_golden_cases::{GoldenError, cases, check};
use ever_pinler_text_rules::limits::pitch as limits;
use serde_json::{Value, json};

use crate::domain::pitches::kinds::{PitchKind, PitchOrigin, PitchState, SendRoute, WriteState};
use crate::domain::pitches::prompt::{MAX_TOKENS, PARALLEL_WRITES, WRITING_WAIT};
use crate::domain::pitches::sentences as say;

fn limits_of_a_pitch() -> Value {
    json!({
        "subject": limits::SUBJECT, "body": limits::BODY, "recipientName": limits::RECIPIENT_NAME,
        "senderName": limits::SENDER_NAME, "company": limits::COMPANY, "postalAddress": limits::POSTAL_ADDRESS,
        "optOut": limits::OPT_OUT, "skipReason": limits::SKIP_REASON, "note": limits::NOTE,
        "pageText": limits::PAGE_TEXT,
    })
}

#[test]
fn a_pitch_has_the_limits_and_words_it_had_before() -> Result<(), GoldenError> {
    check(cases!("mentions/pitch-limits"), |[]: [(); 0]| {
        json!({
            "pitchLimits": limits_of_a_pitch(), "mailtoMaxLength": limits::MAILTO,
            "longPitchWords": limits::LONG_WORDS, "defaultOptOut": say::DEFAULT_OPT_OUT,
            "pitchKinds": PitchKind::ALL, "pitchStates": PitchState::ALL, "openPitchStates": PitchState::OPEN,
            "pitchOrigins": PitchOrigin::ALL, "pitchSendRoutes": SendRoute::ALL, "pitchWriteStates": WriteState::ALL,
        })
    })
}

/// The old server ended a waiting write with this sentence when it restarted. Here a waiting write is a job that is still
/// there after a restart, so nobody reads it.
const OLD_RESTARTED: &str = "Writing stopped when Pinler restarted. Ask again.";

#[test]
fn a_pitch_says_what_it_said_before() -> Result<(), GoldenError> {
    check(cases!("mentions/pitch-service-names"), |[]: [(); 0]| {
        json!({
            "needsYouMessage": say::NEEDS_YOU, "noReplyYet": say::NO_REPLY_YET, "writingMaxTokens": MAX_TOKENS,
            "writingTimeout": WRITING_WAIT.whole_milliseconds(), "parallelJobs": PARALLEL_WRITES,
            "interrupted": say::INTERRUPTED, "restarted": OLD_RESTARTED, "unexpected": say::UNEXPECTED,
            "stale": say::STALE, "reapprove": say::REAPPROVE, "shortlistFirst": say::SHORTLIST_FIRST,
            "approvedBeforeWriting": say::APPROVED_BEFORE_WRITING,
        })
    })
}

#[test]
fn a_waiting_write_ends_as_before() -> Result<(), GoldenError> {
    check(
        cases!("mentions/pitch-closing"),
        |[]: [(); 0]| json!({ "skippedBeforeWriting": say::SKIPPED_BEFORE_WRITING }),
    )
}
