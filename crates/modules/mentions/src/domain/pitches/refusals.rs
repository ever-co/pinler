// SPDX-License-Identifier: Apache-2.0
//! Why a pitch cannot go on, and what stopped a write.

use ever_pinler_host_rules::blocked_by;

use super::kinds::PitchState;
use super::sentences::UNEXPECTED;

const NOT_SHORTLISTED: &str = "This prospect is no longer shortlisted. Shortlist it again under Prospects, or skip this pitch.";
const WRONG_PROSPECT: &str = "Give prospectId as the id of a prospect.";
const WRONG_STATE: &str = "Give state as draft, approved, sent or skipped.";

/// Why a pitch cannot be approved, handed off, written or recorded as sent: only while its page stays shortlisted and
/// its site is not blocked.
pub(crate) fn pitch_refusal(
    is_shortlisted: bool,
    host: &str,
    blocked: &[String],
) -> Option<String> {
    if !is_shortlisted {
        return Some(NOT_SHORTLISTED.to_owned());
    }
    let site = blocked_by(host, blocked)?;
    Some(format!(
        "You blocked {site}. Unblock it under Blocked sites first, or skip this pitch."
    ))
}

/// The refusal of a change to a pitch that went out or was skipped.
pub(crate) fn closed_message(state: PitchState) -> String {
    let state = state.as_str();
    format!("This pitch was {state}. Prepare a new one for the prospect to write another.")
}

/// The state a list of pitches asks for, or the sentence for a word of no state.
pub(crate) fn state_filter(word: Option<&str>) -> Result<Option<PitchState>, &'static str> {
    word.map(|word| PitchState::parse(word).ok_or(WRONG_STATE))
        .transpose()
}

/// The prospect a list of pitches or threads asks for, or the sentence for a text that is no id.
pub(crate) fn prospect_filter(text: Option<&str>) -> Result<Option<uuid::Uuid>, &'static str> {
    text.map(|text| crate::domain::text::id_of(text).ok_or(WRONG_PROSPECT))
        .transpose()
}

/// What stopped the writing of a pitch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stopped<'a> {
    /// Pinler refused it, or could not read the answer, with a sentence of its own.
    Refused(&'a str),
    /// The service of the model failed, with what it says to a person.
    Model(&'a str),
    /// Anything else. What it says is for the log.
    Unknown,
}

impl<'a> Stopped<'a> {
    /// What the person reads beside the pitch.
    pub(crate) fn sentence(self) -> &'a str {
        match self {
            Self::Refused(sentence) => sentence,
            Self::Model(sentence) if !sentence.is_empty() => sentence,
            Self::Model(_) | Self::Unknown => UNEXPECTED,
        }
    }
}
