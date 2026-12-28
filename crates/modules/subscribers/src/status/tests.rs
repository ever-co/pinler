// SPDX-License-Identifier: Apache-2.0
//! Every state with everything that can happen in it.

use sea_orm::Iterable as _;
use time::Duration;
use time::macros::datetime;

use super::*;
use StoredOutcome as Outcome;
use StoredState::{Archived, Bounced, Complained, Ineligible, Pending, Subscribed, Unsubscribed};

const DAY: OffsetDateTime = datetime!(2026-03-02 09:00 UTC);
const WORDS: [Word; 4] = [Word::Free, Word::Left, Word::Erased, Word::Barred];
const STEPS: [Step; 5] = [
    Step::Confirms,
    Step::Leaves,
    Step::Bounces,
    Step::Complains,
    Step::IsArchived,
];

/// Nobody yet, and every state there is.
fn everywhere() -> Vec<Option<StoredState>> {
    let known = StoredState::iter().map(Some);
    std::iter::once(None).chain(known).collect()
}

const fn stays(outcome: Outcome) -> SignUp {
    SignUp::stays(outcome)
}

const fn waits(outcome: Outcome) -> SignUp {
    SignUp::waits(outcome)
}

#[test]
fn a_sign_up_has_one_answer_in_every_state() {
    let again = SignUp {
        outcome: Outcome::AlreadyPending,
        moves_to: None,
        asks: true,
    };
    let left = waits(Outcome::PreviouslyUnsubscribed);
    let new = waits(Outcome::CreatedPending);
    let barred = stays(Outcome::Suppressed);
    let there = stays(Outcome::AlreadySubscribed);
    // Free, left, erased, barred.
    let table = [
        (None, [new, left, new, barred]),
        (Some(Pending), [again, again, again, barred]),
        (Some(Subscribed), [there, left, new, barred]),
        (Some(Unsubscribed), [left, left, left, barred]),
        (Some(Bounced), [new, left, new, barred]),
        (Some(Complained), [new, left, new, barred]),
        (Some(Archived), [new, left, new, barred]),
        (Some(Ineligible), [new, left, new, barred]),
    ];
    assert_eq!(table.map(|row| row.0).to_vec(), everywhere());
    for (now, answers) in table {
        for (word, answer) in WORDS.into_iter().zip(answers) {
            assert_eq!(signed_up(now, word, false), answer, "{now:?} {word:?}");
        }
    }
}

#[test]
fn only_somebody_new_joins_without_a_mail() {
    let joined = SignUp {
        outcome: Outcome::CreatedSubscribed,
        moves_to: Some(Subscribed),
        asks: false,
    };
    for now in everywhere() {
        for word in WORDS {
            let at_once = signed_up(now, word, true);
            if (now, word) == (None, Word::Free) {
                assert_eq!(at_once, joined);
            } else {
                assert_eq!(at_once, signed_up(now, word, false), "{now:?} {word:?}");
            }
        }
    }
}

#[test]
fn nobody_who_said_no_is_subscribed_by_a_sign_up() {
    for now in everywhere() {
        for word in WORDS {
            for at_once in [false, true] {
                let answer = signed_up(now, word, at_once);
                let subscribes = answer.moves_to == Some(Subscribed);
                assert!(!subscribes || (now.is_none() && word == Word::Free));
                assert!(!answer.asks || word != Word::Barred, "{now:?}");
            }
        }
    }
}

#[test]
fn a_step_leads_to_one_place_from_every_state() {
    // Confirms, leaves, bounces, complains, is archived.
    let table = [
        (
            Pending,
            [
                Some(Subscribed),
                Some(Unsubscribed),
                Some(Bounced),
                Some(Complained),
                Some(Archived),
            ],
        ),
        (
            Subscribed,
            [
                None,
                Some(Unsubscribed),
                Some(Bounced),
                Some(Complained),
                Some(Archived),
            ],
        ),
        (Unsubscribed, [None, None, None, None, Some(Archived)]),
        (
            Bounced,
            [
                None,
                Some(Unsubscribed),
                None,
                Some(Complained),
                Some(Archived),
            ],
        ),
        (Complained, [None, None, None, None, Some(Archived)]),
        (Archived, [None, Some(Unsubscribed), None, None, None]),
        (
            Ineligible,
            [None, Some(Unsubscribed), None, None, Some(Archived)],
        ),
    ];
    let states: Vec<StoredState> = StoredState::iter().collect();
    assert_eq!(table.map(|row| row.0).to_vec(), states);
    for (now, expected) in table {
        for (step, expected) in STEPS.into_iter().zip(expected) {
            assert_eq!(after(now, step), expected, "{now:?} {step:?}");
        }
    }
}

#[test]
fn whoever_comes_out_of_the_archive_stands_where_they_stood() {
    for before in StoredState::iter().filter(|state| *state != Archived) {
        assert_eq!(restored(Some(before), Word::Free), Some(before));
    }
    for word in WORDS {
        assert_eq!(restored(None, word), None, "they came archived");
        assert_eq!(restored(Some(Archived), word), None);
        assert_eq!(restored(Some(Unsubscribed), word), Some(Unsubscribed));
    }
    for before in [Pending, Subscribed] {
        assert_eq!(restored(Some(before), Word::Left), Some(Unsubscribed));
        assert_eq!(restored(Some(before), Word::Erased), Some(Unsubscribed));
        assert_eq!(restored(Some(before), Word::Barred), None);
    }
}

#[test]
fn an_import_never_undoes_a_newer_no() {
    for wanted in StoredState::iter() {
        assert_eq!(imported(None, wanted, DAY), Some(wanted));
        for state in StoredState::iter() {
            let older = Here {
                state,
                since: DAY - Duration::DAY,
            };
            let newer = Here {
                state,
                since: DAY + Duration::DAY,
            };
            let moves = (state != wanted).then_some(wanted);
            assert_eq!(imported(Some(older), wanted, DAY), moves);
            let undoes_a_no = is_a_no(state) && !is_a_no(wanted);
            let expected = moves.filter(|_| !undoes_a_no);
            let found = imported(Some(newer), wanted, DAY);
            assert_eq!(found, expected, "{state:?} {wanted:?}");
        }
    }
}
