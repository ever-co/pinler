// SPDX-License-Identifier: Apache-2.0
//! The jobs of a module that is off.

use std::sync::Arc;

use ever_pinler_jobs::{JobEnd, JobError, NewJob, WaitingFor};
use time::Duration;

use crate::support::*;

#[tokio::test]
async fn the_jobs_of_a_module_that_is_off_wait() {
    let bench = Bench::new().await;
    let diary = Arc::<Diary>::default();
    bench.add(NewJob::new(PUBLISH)).await;
    bench.off.switch(&PINS, false);
    let server = bench.server(vec![diary.kind(Act::Work)]).await;
    for _ in 0..5 {
        assert_eq!(server.run_due_jobs().await, Ok(1));
        let row = bench.only_row().await;
        assert_eq!((row.state.as_str(), row.attempt), ("queued", 0));
        bench.clock.advance(Duration::days(1));
    }
    assert_eq!(diary.count(), 0);
    bench.off.switch(&PINS, true);
    assert_eq!(server.run_due_jobs().await, Ok(1));
    assert_eq!(diary.attempts(), [1]);
    assert_eq!(bench.rows().await.len(), 0);
}

#[tokio::test]
async fn they_are_cancelled_after_seven_days_in_a_row() {
    let bench = Bench::new().await;
    let diary = Arc::<Diary>::default();
    bench.add(NewJob::new(PUBLISH)).await;
    let waits = Act::Fail(JobError::Waiting(WaitingFor::Model));
    let server = bench.server(vec![diary.kind(waits)]).await;

    // Six days off, on for a moment, off again: the seven days begin anew.
    for (is_on, days) in [(false, 6), (true, 1), (false, 2)] {
        bench.off.switch(&PINS, is_on);
        assert_eq!(server.run_due_jobs().await, Ok(1));
        bench.clock.advance(Duration::days(days));
    }
    assert_eq!(server.run_due_jobs().await, Ok(1));
    assert_eq!(diary.ends(), []);

    bench.clock.advance(Duration::days(5));
    assert_eq!(server.run_due_jobs().await, Ok(1));
    assert_eq!(diary.ends(), [JobEnd::Cancelled]);
    let row = bench.only_row().await;
    let end = (row.state.as_str(), row.ending.as_deref());
    assert_eq!(end, ("ended", Some("cancelled")));
}

#[tokio::test]
async fn a_kind_that_is_not_made_up_for_is_left_out() {
    let bench = Bench::new().await;
    let diary = Arc::<Diary>::default();
    bench.add(NewJob::new(PUBLISH)).await;
    bench.off.switch(&PINS, false);
    let kind = diary.kind(Act::Work).skipped_while_off();
    let server = bench.server(vec![kind]).await;
    assert_eq!(server.run_due_jobs().await, Ok(1));
    let row = bench.only_row().await;
    let end = (row.state.as_str(), row.ending.as_deref());
    assert_eq!(end, ("ended", Some("skipped")));
    assert_eq!((diary.count(), diary.ends()), (0, vec![]));
}
