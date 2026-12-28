// SPDX-License-Identifier: Apache-2.0
//! What a server that dies leaves behind. A crash is the work of a server dropped in the middle: nothing is written after
//! it, as when the process is killed.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration as StdDuration;

use ever_pinler_core::name::JobKind;
use ever_pinler_jobs::{JobDecl, JobEnd, NewJob, Worker, WorkerSettings};
use time::Duration;

use crate::support::*;

/// Longer than a server that gives no sign keeps its jobs.
const HOLD_IS_OVER: Duration = Duration::seconds(61);

async fn crash(bench: &Bench, diary: &Arc<Diary>, kind: JobDecl<()>) {
    let server = bench.server(vec![kind]).await;
    let running = tokio::spawn(server.run(std::future::pending()));
    diary.reached.notified().await;
    running.abort();
    let ended = running.await.expect_err("the server is dead");
    assert!(ended.is_cancelled());
}

#[tokio::test]
async fn a_crash_costs_a_usual_job_an_attempt_and_a_paid_one_is_never_paid_twice() {
    let past_limit = || vec![JobEnd::PastLimit];
    for (act, is_paid, calls, ends) in [
        (Act::HangBeforeTheCall, false, 1, vec![]),
        (Act::HangAfterTheCall, false, 2, vec![]),
        (Act::HangBeforeTheCall, true, 0, past_limit()),
        (Act::HangAfterTheCall, true, 1, past_limit()),
    ] {
        let label = format!("{act:?}, paid: {is_paid}");
        let bench = Bench::new().await;
        let diary = Arc::<Diary>::default();
        bench.add(NewJob::new(PUBLISH)).await;
        crash(&bench, &diary, diary.priced(act, is_paid)).await;

        let survivor = bench.server(vec![diary.priced(Act::Work, is_paid)]).await;
        assert_eq!(survivor.run_due_jobs().await, Ok(0), "{label}: still held");
        bench.clock.advance(HOLD_IS_OVER);
        assert_eq!(survivor.run_due_jobs().await, Ok(1), "{label}");
        assert_eq!(diary.count(), calls, "{label}");
        assert_eq!(diary.ends(), ends, "{label}");
        let attempts = if is_paid { vec![1] } else { vec![1, 2] };
        assert_eq!(diary.attempts(), attempts, "{label}");
        bench.clock.advance(Duration::days(2));
        assert_eq!(survivor.run_due_jobs().await, Ok(0), "{label}: it is over");
    }
}

#[tokio::test]
async fn a_job_that_takes_every_server_along_ends_after_its_last_attempt() {
    let bench = Bench::new().await;
    let diary = Arc::<Diary>::default();
    bench.add(NewJob::new(PUBLISH)).await;
    for _ in 0..6 {
        crash(&bench, &diary, diary.kind(Act::HangBeforeTheCall)).await;
        bench.clock.advance(HOLD_IS_OVER);
    }
    let survivor = bench.server(vec![diary.kind(Act::Work)]).await;
    assert_eq!(survivor.run_due_jobs().await, Ok(1));
    assert_eq!(diary.attempts(), [1, 2, 3, 4, 5, 6]);
    assert_eq!(diary.count(), 0);
    let log = "the server stopped while it worked on the last attempt".to_owned();
    assert_eq!(diary.ends(), [JobEnd::Failed { log }]);
}

#[tokio::test]
async fn a_module_hears_of_the_end_although_it_could_not_listen_at_first() {
    let bench = Bench::new().await;
    let diary = Arc::<Diary>::default();
    *diary.deaf.lock().expect("the number") = 2;
    bench.add(NewJob::new(PUBLISH)).await;
    let paid = || vec![diary.priced(Act::Panic, true)];
    let server = bench.server(paid()).await;
    assert_eq!(server.run_due_jobs().await, Ok(1));
    assert_eq!(bench.only_row().await.state, "ending");

    // The server that tells it later is another one, after the same times as a failed job.
    let server = bench.server(paid()).await;
    for (minutes, told) in [(1, 2), (5, 3)] {
        assert_eq!(server.run_due_jobs().await, Ok(0));
        assert_eq!(diary.ends(), []);
        bench.clock.advance(Duration::minutes(minutes));
        assert_eq!(server.run_due_jobs().await, Ok(1));
        assert_eq!(bench.only_row().await.told, told);
    }
    let log = "the handler panicked".to_owned();
    assert_eq!(diary.ends(), [JobEnd::Failed { log }]);
    assert_eq!(bench.only_row().await.state, "ended");
    assert_eq!(diary.count(), 1);
}

/// A server whose jobs are held only for so long.
async fn impatient(bench: &Bench, hold: StdDuration, kind: JobDecl<()>) -> Arc<Worker> {
    let settings = WorkerSettings { hold, ..quick() };
    let bare = bench.bare(settings).await;
    Arc::new(bare.with(&PINS, &(), vec![kind], Vec::new()))
}

#[tokio::test]
async fn a_long_job_keeps_its_hold() {
    let bench = Bench::new().await;
    let diary = Arc::<Diary>::default();
    bench.add(NewJob::new(PUBLISH)).await;
    let hold = StdDuration::from_millis(600);
    let server = impatient(&bench, hold, diary.kind(Act::WaitAfterTheCall)).await;
    let running = tokio::spawn(server.run(std::future::pending()));
    diary.reached.notified().await;

    // The end of the hold moves ahead with the clock.
    for _ in 0..3 {
        bench.clock.advance(Duration::milliseconds(500));
        while bench.only_row().await.available_at != bench.now() + hold {
            tokio::time::sleep(StdDuration::from_millis(20)).await;
        }
    }
    assert_eq!(diary.attempts(), [1]);
    running.abort();
}

#[tokio::test]
async fn a_server_that_slept_goes_on_with_its_paid_job() {
    let bench = Bench::new().await;
    let diary = Arc::<Diary>::default();
    bench.add(NewJob::new(PUBLISH)).await;
    let hold = StdDuration::from_millis(600);
    let paid = diary.priced(Act::WaitAfterTheCall, true);
    let server = impatient(&bench, hold, paid).await;
    let running = tokio::spawn(server.run(std::future::pending()));
    diary.reached.notified().await;

    bench.clock.advance(Duration::hours(8));
    while bench.only_row().await.available_at < bench.now() {
        tokio::time::sleep(StdDuration::from_millis(20)).await;
    }
    diary.go_on.notify_one();
    while !bench.rows().await.is_empty() {
        tokio::time::sleep(StdDuration::from_millis(20)).await;
    }
    assert_eq!((diary.attempts(), diary.ends()), (vec![1], vec![]));
    running.abort();
}

/// A job that only one server of the test knows.
const NEXT: JobKind = JobKind::from_static("next");

#[tokio::test]
async fn a_server_that_lost_its_hold_stops_the_work() {
    let bench = Bench::new().await;
    let (diary, next) = (Arc::<Diary>::default(), Arc::<Diary>::default());
    let lost = bench.add(NewJob::new(PUBLISH)).await.expect("it is queued");
    // It has room for one job, so it takes the next one only after it let go of the first.
    let settings = WorkerSettings {
        hold: StdDuration::from_secs(1),
        parallel: 1,
        ..quick()
    };
    let mut afterwards = next.kind(Act::HangAfterTheCall);
    afterwards.kind = NEXT;
    let kinds = vec![diary.kind(Act::HangAfterTheCall), afterwards];
    let bare = bench.bare(settings).await;
    let server = Arc::new(bare.with(&PINS, &(), kinds, Vec::new()));
    let running = tokio::spawn(server.run(std::future::pending()));
    diary.reached.notified().await;

    // The first server slept, and another one is faster than its next sign.
    let faster = Arc::<Diary>::default();
    let other = bench.server(vec![faster.kind(Act::HangAfterTheCall)]).await;
    let taken_over = tokio::spawn(other.run(std::future::pending()));
    // After each jump somebody holds the job again: the other server, or the first one when its sign came earlier. Only then
    // the clock jumps once more, because one jump after the other server took the job would end its hold as well.
    loop {
        bench.clock.advance(Duration::minutes(5));
        let now = bench.now();
        let held = loop {
            let row = bench.only_row().await;
            if row.available_at > now {
                break row;
            }
        };
        if held.attempt > 1 {
            break;
        }
    }
    faster.reached.notified().await;

    // Whoever looks for work gets the job that waits longest. If the first server could have its old job back, it would take
    // that one and not the next.
    bench.add(NewJob::new(NEXT)).await;
    tokio::select! {
        () = next.reached.notified() => {}
        () = diary.reached.notified() => {}
    }
    assert_eq!(diary.attempts(), [1]);
    assert!(diary.was_dropped.load(Ordering::SeqCst));
    let rows = bench.rows().await;
    let row = rows.iter().find(|row| row.id == lost.uuid());
    let row = row.expect("the job of the other server");
    assert_eq!((row.state.as_str(), row.attempt), ("running", 2));
    assert!(!faster.was_dropped.load(Ordering::SeqCst));
    running.abort();
    taken_over.abort();
}
