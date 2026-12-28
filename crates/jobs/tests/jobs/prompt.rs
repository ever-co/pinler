// SPDX-License-Identifier: Apache-2.0
//! Jobs that somebody waits for, while long ones hold every place.

use std::sync::Arc;
use std::time::{Duration, Instant};

use ever_pinler_core::name::JobKind;
use ever_pinler_jobs::{JobDecl, NewJob, PROMPT_LIMIT, Worker, WorkerSettings};
use tokio::time::sleep;

use crate::support::*;

const SEND: JobKind = JobKind::from_static("send");

fn prompt(diary: &Arc<Diary>, act: Act) -> JobDecl<()> {
    let mut kind = diary.kind(act).prompt();
    kind.kind = SEND;
    kind
}

/// A server as an operator runs it, apart from the places and the time to stop.
async fn server(bench: &Bench, parallel: usize, kinds: Vec<JobDecl<()>>) -> Arc<Worker> {
    let settings = WorkerSettings {
        parallel,
        grace: Duration::from_millis(200),
        ..WorkerSettings::default()
    };
    Arc::new(
        bench
            .bare(settings)
            .await
            .with(&PINS, &(), kinds, Vec::new()),
    )
}

/// Waits until the other side saw so many calls.
async fn calls(diary: &Diary, count: usize) {
    let start = Instant::now();
    while diary.count() < count {
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "{count} calls never came"
        );
        sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_prompt_job_begins_within_two_seconds_while_long_ones_hold_every_place() {
    for places in [8, 1] {
        let bench = Bench::new().await;
        let (long, sent) = (Arc::<Diary>::default(), Arc::<Diary>::default());
        for _ in 0..=places {
            bench.add(NewJob::new(PUBLISH)).await;
        }
        let kinds = vec![long.kind(Act::HangAfterTheCall), prompt(&sent, Act::Work)];
        let (stop, running) = start(server(&bench, places, kinds).await);
        calls(&long, places).await;

        for turn in 1..=3 {
            bench.add(NewJob::new(SEND)).await;
            let asked = Instant::now();
            calls(&sent, turn).await;
            let waited = asked.elapsed();
            assert!(
                waited < Duration::from_secs(2),
                "{places} places: {waited:?}"
            );
        }
        // The long job that waits did not get the place in between.
        assert_eq!(long.count(), places);
        stop.send(()).expect("it listens");
        running.await.expect("it stops");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_kind_that_is_not_prompt_never_takes_the_place() {
    let bench = Bench::new().await;
    let diary = Arc::<Diary>::default();
    for _ in 0..3 {
        bench.add(NewJob::new(PUBLISH)).await;
    }
    let kinds = vec![diary.kind(Act::WaitAfterTheCall)];
    let (stop, running) = start(server(&bench, 2, kinds).await);
    calls(&diary, 2).await;
    sleep(Duration::from_millis(1500)).await;
    assert_eq!(diary.count(), 2);

    // It gets the place of the one that ends.
    diary.go_on.notify_one();
    calls(&diary, 3).await;
    stop.send(()).expect("it listens");
    running.await.expect("it stops");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_place_holds_one_job_and_takes_none_from_the_others() {
    let bench = Bench::new().await;
    let (long, sent) = (Arc::<Diary>::default(), Arc::<Diary>::default());
    bench.add(NewJob::new(PUBLISH)).await;
    let kinds = vec![
        long.kind(Act::WaitAfterTheCall),
        prompt(&sent, Act::HangAfterTheCall),
    ];
    let (stop, running) = start(server(&bench, 1, kinds).await);
    calls(&long, 1).await;
    bench.add(NewJob::new(SEND)).await;
    calls(&sent, 1).await;
    bench.add(NewJob::new(PUBLISH)).await;
    bench.add(NewJob::new(SEND)).await;
    sleep(Duration::from_millis(1500)).await;
    assert_eq!((long.count(), sent.count()), (1, 1));

    // The normal place is free again while the prompt job goes on, and the job that waits longest gets it.
    long.go_on.notify_one();
    calls(&long, 2).await;
    assert_eq!(sent.count(), 1);
    stop.send(()).expect("it listens");
    running.await.expect("it stops");
}

#[tokio::test]
async fn a_prompt_kind_has_two_minutes_at_most() {
    let bench = Bench::new().await;
    let diary = Arc::<Diary>::default();
    let kind = || prompt(&diary, Act::Work);
    let short = Duration::from_secs(30);
    assert_eq!(kind().limit, PROMPT_LIMIT);
    assert_eq!(diary.kind(Act::Work).limit(short).prompt().limit, short);
    for (limit, problems) in [
        (short, vec![]),
        (PROMPT_LIMIT, vec![]),
        (
            PROMPT_LIMIT + Duration::from_secs(1),
            vec!["pins has the prompt job send with more than 2 minutes"],
        ),
    ] {
        let server = bench.server(vec![kind().limit(limit)]).await;
        assert_eq!(server.problems(), problems, "{limit:?}");
    }
}
