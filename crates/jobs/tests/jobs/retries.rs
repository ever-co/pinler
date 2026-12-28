// SPDX-License-Identifier: Apache-2.0
//! When a job comes back, and when it does not.

use std::sync::Arc;
use std::time::Duration as StdDuration;

use ever_pinler_db::DbErr;
use ever_pinler_jobs::{JobEnd, JobError, NewJob, WaitingFor};
use time::Duration;

use crate::support::*;

#[tokio::test]
async fn a_failing_job_gets_six_attempts_on_the_schedule() {
    let bench = Bench::new().await;
    let diary = Arc::<Diary>::default();
    bench.add(NewJob::new(PUBLISH)).await;
    let failing = diary.kind(Act::Fail(JobError::retry("the site is away")));
    let server = bench.server(vec![failing]).await;
    assert_eq!(server.run_due_jobs().await, Ok(1));
    for (attempt, minutes) in (2..).zip([1, 5, 30, 120, 720]) {
        let row = bench.only_row().await;
        let wait = Duration::minutes(minutes);
        assert_eq!(row.log.as_deref(), Some("the site is away"));
        assert_eq!(row.available_at, bench.now() + wait);
        bench.clock.advance(wait - Duration::seconds(1));
        assert_eq!(server.run_due_jobs().await, Ok(0), "attempt {attempt}");
        bench.clock.advance(Duration::seconds(1));
        assert_eq!(server.run_due_jobs().await, Ok(1), "attempt {attempt}");
        assert_eq!(diary.attempts().last(), Some(&attempt));
    }
    let log = "the site is away".to_owned();
    assert_eq!(diary.ends(), [JobEnd::Failed { log }]);
    let row = bench.only_row().await;
    let end = (row.state.as_str(), row.ending.as_deref());
    assert_eq!(end, ("ended", Some("failed")));
}

#[tokio::test]
async fn waiting_uses_up_no_attempt() {
    let not_now = JobError::NotNow {
        why: "the account rests".to_owned(),
        wait: StdDuration::from_mins(20),
    };
    let model = JobError::Waiting(WaitingFor::Model);
    let internet = JobError::Waiting(WaitingFor::Internet);
    for (error, minutes, waits_for, log) in [
        (not_now, 20, None, Some("the account rests")),
        (model, 1, Some("model"), None),
        (internet, 1, Some("internet"), None),
    ] {
        for is_paid in [false, true] {
            let label = format!("{error:?}, paid: {is_paid}");
            let bench = Bench::new().await;
            let diary = Arc::<Diary>::default();
            bench.add(NewJob::new(PUBLISH)).await;
            let waiting = diary.priced(Act::Fail(error.clone()), is_paid);
            let server = bench.server(vec![waiting]).await;
            for _ in 0..8 {
                assert_eq!(server.run_due_jobs().await, Ok(1), "{label}");
                let row = bench.only_row().await;
                let next = (row.state.as_str(), row.attempt);
                assert_eq!(next, ("queued", 0), "{label}");
                assert_eq!(row.waits_for.as_deref(), waits_for, "{label}");
                assert_eq!(row.log.as_deref(), log, "{label}");
                bench.clock.advance(Duration::minutes(minutes));
            }
            assert_eq!(diary.attempts(), [1; 8], "{label}");
        }
    }
}

#[tokio::test]
async fn a_paid_job_that_could_not_save_its_result_is_not_paid_again() {
    let away = DbErr::Custom("the database is away".to_owned());
    let unsaved = JobError::from(away.clone());
    for (act, log) in [
        (Act::Fail(unsaved), away.to_string()),
        (Act::Panic, "the handler panicked".to_owned()),
    ] {
        let end = JobEnd::Failed { log };
        for (is_paid, calls, ends) in [(false, 2, vec![]), (true, 1, vec![end])] {
            let label = format!("{act:?}, paid: {is_paid}");
            let bench = Bench::new().await;
            let diary = Arc::<Diary>::default();
            bench.add(NewJob::new(PUBLISH)).await;
            let kind = diary.priced(act.clone(), is_paid);
            let server = bench.server(vec![kind]).await;
            for _ in 0..2 {
                server.run_due_jobs().await.expect("an answer");
                bench.clock.advance(Duration::minutes(1));
            }
            assert_eq!(diary.count(), calls, "{label}");
            assert_eq!(diary.ends(), ends, "{label}");
        }
    }
}

#[tokio::test]
async fn an_attempt_past_its_limit_is_cut_off() {
    let past_limit = vec![JobEnd::PastLimit];
    for (is_paid, state, ends) in [(false, "queued", vec![]), (true, "ended", past_limit)] {
        let bench = Bench::new().await;
        let diary = Arc::<Diary>::default();
        bench.add(NewJob::new(PUBLISH)).await;
        let slow = diary.priced(Act::HangAfterTheCall, is_paid);
        let slow = slow.limit(StdDuration::from_millis(50));
        let server = bench.server(vec![slow]).await;
        assert_eq!(server.run_due_jobs().await, Ok(1));
        assert_eq!(bench.only_row().await.state, state);
        assert_eq!(diary.ends(), ends);
    }
}
