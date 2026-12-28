// SPDX-License-Identifier: Apache-2.0
//! Who gets a job, and when.

use std::collections::BTreeSet;
use std::sync::Arc;

use ever_pinler_core::name::JobKind;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_jobs::{JobQueue, NewJob, RetrySchedule};
use ever_pinler_test_utils::{CountedIds, two_workspaces};
use time::Duration;

use crate::support::*;

#[tokio::test(flavor = "multi_thread")]
async fn three_servers_do_every_job_once() {
    let bench = Bench::new().await;
    let records: BTreeSet<_> = (1..=40).map(CountedIds::nth).collect();
    for record in &records {
        bench.add(NewJob::about(PUBLISH, *record)).await;
    }
    let diary = Arc::<Diary>::default();
    let kinds = || vec![diary.kind(Act::Work)];
    let one = bench.server(kinds()).await;
    let two = bench.server(kinds()).await;
    let three = bench.server(kinds()).await;
    let (one, two, three) = tokio::join!(
        tokio::spawn(async move { one.run_due_jobs().await }),
        tokio::spawn(async move { two.run_due_jobs().await }),
        tokio::spawn(async move { three.run_due_jobs().await }),
    );
    let counts = [one, two, three].map(|ran| ran.expect("no panic").expect("an answer"));

    assert_eq!(counts.iter().sum::<usize>(), 40, "{counts:?}");
    let calls = diary.calls.lock().expect("the calls").clone();
    assert_eq!(calls.len(), 40);
    let called: BTreeSet<_> = calls.into_iter().flatten().collect();
    assert_eq!(called, records);
    assert_eq!(bench.rows().await.len(), 0);
}

#[tokio::test]
async fn a_job_is_there_exactly_when_the_change_is() {
    let bench = Bench::new().await;
    let txn = bench.db.plain_txn().await.expect("a transaction");
    let table = bench.table().await;
    let added = table.add(&txn, &PINS, NewJob::new(PUBLISH)).await;
    added.expect("the table answers").expect("a new job");
    txn.rollback().await.expect("the change is gone");
    assert_eq!(bench.rows().await.len(), 0);
}

#[tokio::test]
async fn a_key_lets_one_job_in_until_it_is_over() {
    let bench = Bench::new().await;
    let job = || NewJob::new(PUBLISH).key("board-7");
    let first = bench.add(job()).await;
    assert!(first.is_some());
    assert_eq!(bench.add(job()).await, None);
    let other_key = bench.add(NewJob::new(PUBLISH).key("board-8")).await;
    assert!(other_key.is_some());
    let other_workspace = bench.add_for(1, job()).await;
    assert!(other_workspace.is_some());

    let diary = Arc::<Diary>::default();
    let server = bench.server(vec![diary.kind(Act::Work)]).await;
    assert_eq!(server.run_due_jobs().await, Ok(3));
    let after_the_first = bench.add(job()).await;
    assert!(after_the_first.is_some());

    // One that failed for good is kept, and its key is free.
    let never = diary.kind(Act::Panic).retry(RetrySchedule::NEVER);
    let server = bench.server(vec![never]).await;
    assert_eq!(server.run_due_jobs().await, Ok(1));
    assert_eq!(bench.only_row().await.state, "ended");
    let after_the_failed = bench.add(job()).await;
    assert!(after_the_failed.is_some());
}

#[tokio::test]
async fn a_job_waits_for_its_time() {
    let bench = Bench::new().await;
    let at_noon = bench.now() + Duration::hours(3);
    bench.add(NewJob::new(PUBLISH).at(at_noon)).await;
    let diary = Arc::<Diary>::default();
    let server = bench.server(vec![diary.kind(Act::Work)]).await;
    bench.clock.advance(Duration::minutes(179));
    assert_eq!(server.run_due_jobs().await, Ok(0));
    bench.clock.advance(Duration::minutes(1));
    assert_eq!(server.run_due_jobs().await, Ok(1));
}

#[tokio::test]
async fn a_server_leaves_kinds_it_does_not_know() {
    let bench = Bench::new().await;
    let newer = JobKind::from_static("from-a-newer-version");
    bench.add(NewJob::new(newer)).await;
    let diary = Arc::<Diary>::default();
    let server = bench.server(vec![diary.kind(Act::Work)]).await;
    assert_eq!(server.run_due_jobs().await, Ok(0));
    let row = bench.only_row().await;
    assert_eq!((row.state.as_str(), row.attempt), ("queued", 0));
}

#[tokio::test]
async fn only_jobs_that_did_not_start_are_withdrawn() {
    let bench = Bench::new().await;
    let record = CountedIds::nth(1);
    bench.add(NewJob::about(PUBLISH, record)).await;
    let diary = Arc::<Diary>::default();
    let server = bench.server(vec![diary.kind(Act::HangAfterTheCall)]).await;
    let running = tokio::spawn(server.run(std::future::pending()));
    diary.reached.notified().await;
    let later = bench.now() + Duration::hours(1);
    for record in [record, CountedIds::nth(2)] {
        bench.add(NewJob::about(PUBLISH, record).at(later)).await;
    }

    let table = bench.table().await;
    for (workspace, withdrawn) in [(1, 0), (0, 1), (0, 0)] {
        let scope = TenantScope::for_workspace(two_workspaces()[workspace].id);
        let txn = bench.db.tenant_txn(&scope).await.expect("a transaction");
        let count = table.withdraw(&txn, &PINS, &PUBLISH, record).await;
        assert_eq!(count, Ok(withdrawn), "workspace {workspace}");
        txn.commit().await.expect("they are gone");
    }
    assert_eq!(bench.rows().await.len(), 2);
    running.abort();
}

#[tokio::test]
async fn a_kind_with_a_limit_leaves_room_for_the_others() {
    let bench = Bench::new().await;
    let light = JobKind::from_static("light");
    let heavy = Arc::<Diary>::default();
    let quick = Arc::<Diary>::default();
    for _ in 0..3 {
        bench.add(NewJob::new(PUBLISH)).await;
    }
    bench.add(NewJob::new(light.clone())).await;
    let mut other = quick.kind(Act::HangAfterTheCall);
    other.kind = light;
    let one_at_a_time = heavy.kind(Act::WaitAfterTheCall).parallel(1);
    let server = bench.server(vec![one_at_a_time, other]).await;
    let running = tokio::spawn(server.run(std::future::pending()));

    quick.reached.notified().await;
    for count in 1..=3 {
        heavy.reached.notified().await;
        assert_eq!(heavy.count(), count);
        heavy.go_on.notify_one();
    }
    running.abort();
}

#[tokio::test]
async fn a_workspace_with_slow_jobs_leaves_room_for_the_others() {
    let bench = Bench::new().await;
    let slow = Arc::<Diary>::default();
    let kinds = || vec![slow.kind(Act::WaitAfterTheCall).in_a_workspace(2)];
    for number in 1..=5 {
        bench
            .add(NewJob::about(PUBLISH, CountedIds::nth(number)))
            .await;
    }
    let of_the_other = CountedIds::nth(6);
    bench.add_for(1, NewJob::about(PUBLISH, of_the_other)).await;
    let first = bench.server(kinds()).await;
    let second = bench.server(kinds()).await;
    let first = tokio::spawn(first.run(std::future::pending()));
    while slow.count() < 3 {
        slow.reached.notified().await;
    }
    let calls = slow.calls.lock().expect("the calls").clone();
    assert!(calls.contains(&Some(of_the_other)), "{calls:?}");
    let ran = second.run_due_jobs().await;
    assert_eq!(ran, Ok(0), "the places count on all servers together");

    slow.go_on.notify_one();
    while slow.count() < 4 {
        slow.reached.notified().await;
    }
    first.abort();
}
