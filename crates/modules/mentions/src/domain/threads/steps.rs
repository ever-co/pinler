// SPDX-License-Identifier: Apache-2.0
//! What a message of a thread keeps from the ones before it, and what to do next in a thread.

use ever_pinler_text_rules::characters::{is_space, trim};
use ever_pinler_text_rules::limits::pitch::SUBJECT;

use super::kinds::{PitchPurpose, ThreadState};
use crate::domain::pitches::checks::{Check, Context, pitch_checks};
use crate::domain::pitches::message::Draft;
use crate::domain::text::cut;

/// The subject of a follow-up or an answer. It stays the one of the thread, so mail apps group the messages.
pub(crate) fn reply_subject(subject: &str) -> String {
    let subject = trim(subject);
    if subject.is_empty() || is_answer(subject) {
        return subject.to_owned();
    }
    cut(&format!("Re: {subject}"), SUBJECT).to_owned()
}

fn is_answer(subject: &str) -> bool {
    let Some((mark, rest)) = subject.split_at_checked("re".len()) else {
        return false;
    };
    let after = rest.trim_start_matches(is_space);
    mark.eq_ignore_ascii_case("re") && after.starts_with(':')
}

/// Whether a message must link one of the project's own pages. Only the first one must; the others refer back to it.
pub(crate) fn needs_own_link(purpose: PitchPurpose) -> bool {
    purpose == PitchPurpose::Pitch
}

/// The findings of a message of a thread. Quotes are looked at in every one.
pub(crate) fn outreach_checks(
    draft: &Draft,
    context: &Context,
    purpose: PitchPurpose,
) -> Vec<Check> {
    pitch_checks(draft, context, needs_own_link(purpose))
}

/// Where a quote may come from: the page, and for an answer also the replies it answers.
pub(crate) fn quote_source(
    purpose: PitchPurpose,
    page: Option<&str>,
    replies: &[String],
) -> Option<String> {
    let answers_replies = purpose == PitchPurpose::Answer && !replies.is_empty();
    if !answers_replies {
        return page.map(str::to_owned);
    }
    let sources = page.into_iter().chain(replies.iter().map(String::as_str));
    let filled: Vec<&str> = sources.filter(|text| !text.is_empty()).collect();
    Some(filled.join("\n\n"))
}

/// What to do in the thread a prospect has. It is said when another pitch to the prospect is refused.
pub(crate) const fn next_step(state: ThreadState) -> &'static str {
    match state {
        ThreadState::Sent => {
            "This prospect already has a thread waiting for an answer. Prepare a follow-up in it once one is due."
        }
        ThreadState::Replied => "This prospect answered in its thread. Draft an answer there.",
        ThreadState::NeedsYou => {
            "This prospect answered with a request only you can decide. Answer it yourself from your mail app, then set the thread's state."
        }
        ThreadState::Agreed => "This prospect agreed in its thread. There is nothing more to send.",
        ThreadState::Live => {
            "This prospect's page carries the mention. There is nothing more to send."
        }
        ThreadState::Removed => {
            "This prospect's page no longer carries the mention. Answer them yourself from your mail app, then set the thread's state."
        }
        ThreadState::Declined => {
            "This prospect declined in its thread. Change the thread's state if they change their mind."
        }
        ThreadState::NoAnswer => {
            "This prospect's thread got no answer. Record their reply in it if one comes."
        }
        ThreadState::Redirected => {
            "This prospect's thread was redirected to another address. Use the pitch it opened."
        }
    }
}
