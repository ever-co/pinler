// SPDX-License-Identifier: Apache-2.0
//! Which of several memberships counts, and what a move leaves behind.

use ever_pinler_test_utils::TEST_NOW;
use time::Duration;

use super::*;

/// A membership with this number since so many days after the start.
fn a_row(number: u128, state: StoredState, day: i64) -> Model {
    Model {
        workspace_id: Uuid::nil(),
        id: Uuid::from_u128(number),
        project_id: Uuid::nil(),
        audience_id: Uuid::nil(),
        contact_id: Uuid::from_u128(number),
        list_address: None,
        list_name: None,
        test: false,
        state,
        state_before: None,
        since: TEST_NOW + Duration::days(day),
        language: None,
        tags: Vec::new(),
        intent: None,
        edition: None,
        source_site: None,
        source_form: None,
        first_subscribed_at: None,
        confirmed_at: None,
        unsubscribed_at: None,
        unsubscribe_reason: None,
        welcome_at: None,
        external_ref: None,
        created_at: TEST_NOW,
        changed_at: TEST_NOW,
    }
}

fn counts(rows: [(StoredState, i64); 2]) -> StoredState {
    let numbered = (1..).zip(rows);
    let rows = numbered.map(|(number, (state, day))| a_row(number, state, day));
    let rows: Vec<Model> = rows.collect();
    let found = counting(rows.iter()).expect("one of them").state;
    let turned = counting(rows.iter().rev()).expect("one of them").state;
    assert_eq!(found, turned, "their order says nothing");
    found
}

#[test]
fn the_newest_word_counts() {
    use StoredState::{Archived, Bounced, Complained, Pending, Subscribed, Unsubscribed};
    let cases = [
        ([(Subscribed, 1), (Unsubscribed, 2)], Unsubscribed),
        ([(Subscribed, 2), (Unsubscribed, 1)], Subscribed),
        ([(Subscribed, 1), (Unsubscribed, 1)], Unsubscribed),
        ([(Subscribed, 1), (Complained, 1)], Complained),
        ([(Subscribed, 1), (Archived, 2)], Archived),
        ([(Subscribed, 1), (Pending, 2)], Subscribed),
        ([(Unsubscribed, 1), (Pending, 2)], Pending),
        ([(Unsubscribed, 2), (Pending, 1)], Unsubscribed),
        ([(Subscribed, 1), (Bounced, 2)], Subscribed),
        ([(Unsubscribed, 1), (Bounced, 2)], Unsubscribed),
        ([(Pending, 1), (Bounced, 2)], Pending),
    ];
    for (rows, expected) in cases {
        assert_eq!(counts(rows), expected, "{rows:?}");
    }
    assert_eq!(counting([].iter()), None);
}

#[test]
fn a_move_keeps_where_they_stood_and_since_when() {
    let mut row = a_row(1, StoredState::Pending, 0);
    let first = TEST_NOW + Duration::DAY;
    moves(&mut row, StoredState::Subscribed, first);
    assert_eq!(row.state_before, Some(StoredState::Pending));
    assert_eq!((row.since, row.first_subscribed_at), (first, Some(first)));
    moves(&mut row, StoredState::Subscribed, first + Duration::DAY);
    assert_eq!(row.since, first, "it was no move");
    let left = first + Duration::WEEK;
    moves(&mut row, StoredState::Unsubscribed, left);
    assert_eq!((row.since, row.unsubscribed_at), (left, Some(left)));
    moves(&mut row, StoredState::Pending, left + Duration::DAY);
    moves(&mut row, StoredState::Subscribed, left + Duration::WEEK);
    assert_eq!(row.first_subscribed_at, Some(first), "the first time stays");
}
