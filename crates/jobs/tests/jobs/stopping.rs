// SPDX-License-Identifier: Apache-2.0
//! A server that is told to stop.

use std::sync::Arc;

use ever_pinler_jobs::{JobEnd, NewJob};

use crate::support::*;

#[tokio::test]
async fn running_work_ends_and_nothing_new_begins() {
    let bench = Bench::new().await;
    let diary = Arc::<Diary>::default();
    bench.add(NewJob::new(PUBLISH)).await;
    let one_at_a_time = diary.kind(Act::WaitAfterTheCall).parallel(1);
    let server = bench.server(vec![one_at_a_time]).await;
    let (stop, running) = start(server);
    diary.reached.notified().await;
    bench.add(NewJob::new(PUBLISH)).await;
    stop.send(()).expect("it listens");
    tokio::task::yield_now().await;
    diary.go_on.notify_one();
    running.await.expect("it stops");
    assert_eq!(diary.count(), 1);
    let row = bench.only_row().await;
    assert_eq!((row.state.as_str(), row.attempt), ("queued", 0));
}

#[tokio::test]
async fn work_that_takes_too_long_goes_to_another_server_unless_it_is_paid() {
    let past_limit = vec![JobEnd::PastLimit];
    for (is_paid, ran, attempts, ends) in [
        (false, 1, vec![1, 1], vec![]),
        (true, 0, vec![1], past_limit),
    ] {
        let bench = Bench::new().await;
        let diary = Arc::<Diary>::default();
        bench.add(NewJob::new(PUBLISH)).await;
        let slow = diary.priced(Act::HangAfterTheCall, is_paid);
        let (stop, running) = start(bench.server(vec![slow]).await);
        diary.reached.notified().await;
        stop.send(()).expect("it listens");
        running.await.expect("it stops");

        // Right after the stop: nobody waits for the hold to run out, and the attempt does not count.
        let other = diary.priced(Act::Work, is_paid);
        let other = bench.server(vec![other]).await;
        assert_eq!(other.run_due_jobs().await, Ok(ran), "paid: {is_paid}");
        assert_eq!(diary.attempts(), attempts, "paid: {is_paid}");
        assert_eq!(diary.ends(), ends, "paid: {is_paid}");
    }
}
