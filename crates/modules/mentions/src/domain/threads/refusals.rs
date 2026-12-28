// SPDX-License-Identifier: Apache-2.0
//! Why no follow-up or answer can be prepared in a thread now, with what to do instead.

use time::OffsetDateTime;

use super::kinds::{PitchPurpose, ThreadState};
use super::steps::next_step;
use super::timing::{FollowUpSettings, ThreadTiming, day};
use crate::domain::pitches::sentences::NEEDS_YOU;

const ANSWER_THEM: &str = "They answered. Draft an answer instead of a follow-up.";
const FOLLOW_UPS_OFF: &str =
    "Follow-ups are off for this project. Allow one under follow-up settings to send it.";
const ALL_SENT: &str = "This thread already got every follow-up your settings allow. Mark it no-answer if nothing comes.";
const NOTHING_SENT: &str = "This thread has no sent message to follow up yet.";
const NOT_ANSWERED: &str = "They have not answered yet. Paste their reply in the thread first.";
const ALREADY_REDIRECTED: &str =
    "This thread was already redirected. Use the pitch it opened for the new address.";
const WRONG_STATE: &str = "Give state as sent, replied, needs-you, agreed, live, removed, declined, no-answer or redirected.";

/// Why a thread in this state gets no follow-up, or nothing while it waits for an answer.
fn not_waiting(state: ThreadState) -> Option<String> {
    match state {
        ThreadState::Sent => None,
        ThreadState::NeedsYou => Some(NEEDS_YOU.to_owned()),
        ThreadState::Replied => Some(ANSWER_THEM.to_owned()),
        other => {
            let state = other.as_str();
            Some(format!(
                "This thread is {state}, so no follow-up is due. Set it back to sent if you still wait for an answer."
            ))
        }
    }
}

/// Why a message that was written for a thread cannot go out any more. They may have answered or declined since it was
/// prepared, so this is asked again whenever it is approved or handed over. A message that did go out is recorded all
/// the same, and then the thread keeps the state this speaks for.
pub(crate) fn outgoing_refusal(purpose: PitchPurpose, state: ThreadState) -> Option<String> {
    match purpose {
        PitchPurpose::FollowUp => not_waiting(state),
        PitchPurpose::Answer if state == ThreadState::Declined => answer_refusal(state),
        PitchPurpose::Pitch | PitchPurpose::Answer => None,
    }
}

/// Why no follow-up can be prepared now, or nothing when one is due.
pub(crate) fn follow_up_refusal(
    thread: &ThreadTiming,
    settings: FollowUpSettings,
    now: OffsetDateTime,
) -> Option<String> {
    if let Some(refusal) = not_waiting(thread.state) {
        return Some(refusal);
    }
    if settings.limit == 0 {
        return Some(FOLLOW_UPS_OFF.to_owned());
    }
    if thread.is_at_limit(settings) {
        return Some(ALL_SENT.to_owned());
    }
    let Some(due) = thread.follow_up_due_at(settings) else {
        return Some(NOTHING_SENT.to_owned());
    };
    let day = day(due);
    (due > now).then(|| {
        format!(
            "A follow-up is due on {day}. Wait until then, or shorten the delay under follow-up settings."
        )
    })
}

/// Why no answer can be prepared now, or nothing when their reply waits for one.
pub(crate) fn answer_refusal(state: ThreadState) -> Option<String> {
    match state {
        ThreadState::Replied => None,
        ThreadState::NeedsYou => Some(NEEDS_YOU.to_owned()),
        ThreadState::Sent => Some(NOT_ANSWERED.to_owned()),
        other => {
            let state = other.as_str();
            Some(format!(
                "This thread is {state}. Set it back to replied if you want to answer them."
            ))
        }
    }
}

/// Why a thread cannot end as redirected now. Redirected would take the place of a declined state, and nothing would
/// show their no any more, so a person takes the no back first.
pub(crate) const fn redirect_refusal(state: ThreadState) -> Option<&'static str> {
    match state {
        ThreadState::Redirected => Some(ALREADY_REDIRECTED),
        ThreadState::Declined => Some(next_step(state)),
        ThreadState::Sent
        | ThreadState::Replied
        | ThreadState::NeedsYou
        | ThreadState::Agreed
        | ThreadState::Live
        | ThreadState::Removed
        | ThreadState::NoAnswer => None,
    }
}

/// The state a list of threads asks for, or the sentence for a word of no state.
pub(crate) fn state_filter(word: Option<&str>) -> Result<Option<ThreadState>, &'static str> {
    word.map(|word| ThreadState::parse(word).ok_or(WRONG_STATE))
        .transpose()
}
