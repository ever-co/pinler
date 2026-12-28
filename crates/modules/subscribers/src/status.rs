// SPDX-License-Identifier: Apache-2.0
//! Where somebody stands in an audience, and what moves them from one place to another. Everything that moves somebody asks
//! here, so no route, import or job has rules of its own.
//!
//! Two things hold throughout. Nobody who left, or whom an import brought without a usable consent, is subscribed again
//! before they open a link in a mail. And what comes back from an older list never undoes a "no" that is newer.

use time::OffsetDateTime;

use crate::tables::kinds::{StoredOutcome, StoredState};

/// What the list "do not write" says about somebody who signs up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Word {
    /// Nothing.
    Free,
    /// They left this audience, this product or everything. Only they take it back, by signing up and confirming.
    Left,
    /// They were erased. They may come back the same way, and nobody is told that they were here.
    Erased,
    /// Something they cannot take back themselves: their address takes no mail, they marked a mail as spam, the law
    /// forbids it, or somebody of the team put them there.
    Barred,
}

/// What a sign-up does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SignUp {
    pub(crate) outcome: StoredOutcome,
    /// Where they stand from now on. Nothing: it does not move them, and whoever has no membership gets none.
    pub(crate) moves_to: Option<StoredState>,
    /// Whether they are asked to confirm.
    pub(crate) asks: bool,
}

impl SignUp {
    pub(crate) const fn stays(outcome: StoredOutcome) -> Self {
        Self {
            outcome,
            moves_to: None,
            asks: false,
        }
    }

    const fn waits(outcome: StoredOutcome) -> Self {
        Self {
            outcome,
            moves_to: Some(StoredState::Pending),
            asks: true,
        }
    }
}

/// Somebody signs up. `now` is where they stand, or nothing for somebody new. `at_once` says that this audience takes
/// people without a mail and that the page showed them the text they agree to; it counts for somebody new only.
pub(crate) const fn signed_up(now: Option<StoredState>, word: Word, at_once: bool) -> SignUp {
    use StoredOutcome as Outcome;
    use StoredState as State;
    if matches!(word, Word::Barred) {
        return SignUp::stays(Outcome::Suppressed);
    }
    let left = matches!(word, Word::Left);
    match now {
        Some(State::Pending) => SignUp {
            outcome: Outcome::AlreadyPending,
            moves_to: None,
            asks: true,
        },
        Some(State::Subscribed) if matches!(word, Word::Free) => {
            SignUp::stays(Outcome::AlreadySubscribed)
        }
        Some(State::Unsubscribed) => SignUp::waits(Outcome::PreviouslyUnsubscribed),
        _ if left => SignUp::waits(Outcome::PreviouslyUnsubscribed),
        None if at_once && matches!(word, Word::Free) => SignUp {
            outcome: Outcome::CreatedSubscribed,
            moves_to: Some(State::Subscribed),
            asks: false,
        },
        None
        | Some(
            State::Subscribed
            | State::Bounced
            | State::Complained
            | State::Archived
            | State::Ineligible,
        ) => SignUp::waits(Outcome::CreatedPending),
    }
}

/// What happens to somebody who is in an audience.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(test), expect(dead_code, reason = "so far people only leave"))]
pub(crate) enum Step {
    /// They open the link in the mail and press the button.
    Confirms,
    /// They want no more mail.
    Leaves,
    /// Their address takes no mail.
    Bounces,
    /// They mark a mail as spam.
    Complains,
    /// Somebody of the team puts them away.
    IsArchived,
}

/// Where a step leads from here. Nothing: they stay where they are.
pub(crate) const fn after(now: StoredState, step: Step) -> Option<StoredState> {
    use StoredState as State;
    let (goes, leads_to) = match step {
        Step::Confirms => (matches!(now, State::Pending), State::Subscribed),
        Step::Leaves => (
            !matches!(now, State::Unsubscribed | State::Complained),
            State::Unsubscribed,
        ),
        Step::Bounces => (
            matches!(now, State::Pending | State::Subscribed),
            State::Bounced,
        ),
        Step::Complains => (
            matches!(now, State::Pending | State::Subscribed | State::Bounced),
            State::Complained,
        ),
        Step::IsArchived => (!matches!(now, State::Archived), State::Archived),
    };
    if goes { Some(leads_to) } else { None }
}

/// Where somebody goes whom the team takes out of the archive: back to where they stood. Nobody goes back to getting mail
/// who said "no" meanwhile, and whoever came archived has nowhere to go back to.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the archive comes with the pages of the team")
)]
pub(crate) const fn restored(before: Option<StoredState>, word: Word) -> Option<StoredState> {
    use StoredState as State;
    let Some(before) = before else {
        return None;
    };
    if matches!(before, State::Archived) {
        return None;
    }
    let would_get_mail = matches!(before, State::Pending | State::Subscribed);
    match word {
        Word::Left | Word::Erased if would_get_mail => Some(State::Unsubscribed),
        Word::Barred if would_get_mail => None,
        _ => Some(before),
    }
}

/// Where somebody stands here, and since when.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Here {
    pub(crate) state: StoredState,
    pub(crate) since: OffsetDateTime,
}

/// Where an import puts somebody. It may set any state, but whoever said "no" here after the day the import is from stays
/// where they are. Nothing: they stay.
#[cfg_attr(not(test), expect(dead_code, reason = "no import calls it yet"))]
pub(crate) fn imported(
    here: Option<Here>,
    wanted: StoredState,
    from: OffsetDateTime,
) -> Option<StoredState> {
    let Some(here) = here else {
        return Some(wanted);
    };
    let undoes_a_no = is_a_no(here.state) && !is_a_no(wanted);
    if here.state == wanted || (undoes_a_no && here.since >= from) {
        return None;
    }
    Some(wanted)
}

/// Whether somebody here said that they want no mail, or cannot get any.
const fn is_a_no(state: StoredState) -> bool {
    matches!(
        state,
        StoredState::Unsubscribed | StoredState::Bounced | StoredState::Complained
    )
}

#[cfg(test)]
mod tests;
