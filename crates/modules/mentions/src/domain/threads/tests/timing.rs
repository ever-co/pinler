// SPDX-License-Identifier: Apache-2.0
//! When a follow-up is due, and why none can be prepared. The last value of a case is the clock.

use ever_pinler_golden_cases::{GoldenError, cases, check};
use serde::Deserialize;
use time::Duration;

use crate::domain::old_rows::Moment;
use crate::domain::threads::kinds::ThreadState;
use crate::domain::threads::placement::{check_delay, check_hours};
use crate::domain::threads::refusals::{answer_refusal, follow_up_refusal};
use crate::domain::threads::timing::{
    FollowUpSettings, ThreadTiming, day, follow_up_cutoff, is_latest, later,
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    state: ThreadState,
    follow_ups_sent: u32,
    last_outgoing_at: Option<Moment>,
}

impl From<Row> for ThreadTiming {
    fn from(row: Row) -> Self {
        Self {
            state: row.state,
            follow_ups_sent: row.follow_ups_sent,
            last_outgoing_at: row.last_outgoing_at.map(|at| at.0),
        }
    }
}

type Timed = (Row, FollowUpSettings, Moment);

#[test]
fn a_follow_up_is_due_at_the_moment_it_was_before() -> Result<(), GoldenError> {
    check(
        cases!("mentions/follow-up-due-at"),
        |(row, settings): (Row, FollowUpSettings)| {
            let timing = ThreadTiming::from(row);
            timing.follow_up_due_at(settings).map(Moment)
        },
    )
}

#[test]
fn a_follow_up_is_due_when_it_was_before() -> Result<(), GoldenError> {
    check(
        cases!("mentions/follow-up-due"),
        |(row, settings, now): Timed| ThreadTiming::from(row).is_follow_up_due(settings, now.0),
    )
}

#[test]
fn a_thread_reads_as_not_answered_when_it_did_before() -> Result<(), GoldenError> {
    check(
        cases!("mentions/reads-as-no-answer"),
        |(row, settings, now): Timed| ThreadTiming::from(row).reads_as_no_answer(settings, now.0),
    )
}

#[test]
fn threads_are_looked_for_from_the_moment_they_were_before() -> Result<(), GoldenError> {
    check(
        cases!("mentions/follow-up-cutoff"),
        |(settings, now): (FollowUpSettings, Moment)| Moment(follow_up_cutoff(settings, now.0)),
    )
}

#[test]
fn a_follow_up_is_refused_as_before() -> Result<(), GoldenError> {
    check(
        cases!("mentions/follow-up-refusal"),
        |(row, settings, now): Timed| follow_up_refusal(&row.into(), settings, now.0),
    )
}

#[derive(Deserialize)]
struct Stated {
    state: ThreadState,
}

#[test]
fn an_answer_is_refused_as_before() -> Result<(), GoldenError> {
    check(cases!("mentions/answer-refusal"), |(row,): (Stated,)| {
        answer_refusal(row.state)
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Written {
    last_outgoing_at: Option<Moment>,
    last_incoming_at: Option<Moment>,
}

#[test]
fn a_reply_is_the_latest_when_it_was_before() -> Result<(), GoldenError> {
    check(
        cases!("mentions/reply-is-latest"),
        |(thread, received): (Written, Moment)| {
            let outgoing = thread.last_outgoing_at.map(|at| at.0);
            let incoming = thread.last_incoming_at.map(|at| at.0);
            is_latest(outgoing, incoming, received.0)
        },
    )
}

#[test]
fn the_later_moment_is_kept_as_before() -> Result<(), GoldenError> {
    check(
        cases!("mentions/later"),
        |(known, next): (Option<Moment>, Moment)| Moment(later(known.map(|at| at.0), next.0)),
    )
}

#[test]
fn a_day_is_written_as_before() -> Result<(), GoldenError> {
    check(cases!("mentions/day"), |(moment,): (Moment,)| day(moment.0))
}

#[test]
fn a_page_is_looked_at_as_often_as_before() -> Result<(), GoldenError> {
    check(
        cases!("mentions/placement-check-hours"),
        |(setting,): (Option<String>,)| check_hours(setting.as_deref()),
    )
}

#[test]
fn a_page_waits_the_hours_of_the_setting() {
    assert_eq!(check_delay(None), Duration::hours(24));
    assert_eq!(check_delay(Some("0.25")), Duration::minutes(15));
    assert_eq!(check_delay(Some("1e300")), Duration::MAX);
    assert_eq!(check_delay(Some("0x+5")), Duration::hours(24));
}
