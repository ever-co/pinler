// SPDX-License-Identifier: Apache-2.0
//! Tasks that run on a clock.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration as StdDuration;

use ever_pinler_core::async_trait;
use ever_pinler_core::name::TaskName;
use ever_pinler_jobs::{IntervalTask, JobError, TaskHandler, Worker, make_due};
use time::Duration;

use crate::support::*;

const SWEEP: TaskName = TaskName::from_static("sweep");
const HOUR: StdDuration = StdDuration::from_hours(1);

#[derive(Default)]
struct Sweep {
    turns: AtomicUsize,
    fails: bool,
}

impl Sweep {
    fn turns(&self) -> usize {
        self.turns.load(Ordering::SeqCst)
    }
}

struct Sweeper(Arc<Sweep>);

#[async_trait]
impl TaskHandler<()> for Sweeper {
    async fn run(&self, (): &()) -> Result<(), JobError> {
        self.0.turns.fetch_add(1, Ordering::SeqCst);
        if self.0.fails {
            return Err(JobError::retry("the site is away"));
        }
        Ok(())
    }
}

async fn server(bench: &Bench, sweep: &Arc<Sweep>, every: StdDuration) -> Worker {
    let task = IntervalTask::new(SWEEP, every, Sweeper(Arc::clone(sweep)));
    let bare = bench.bare(quick()).await;
    bare.with(&PINS, &(), Vec::new(), vec![task])
}

#[tokio::test(flavor = "multi_thread")]
async fn one_of_three_servers_takes_each_turn() {
    let bench = Bench::new().await;
    let sweep = Arc::<Sweep>::default();
    let one = server(&bench, &sweep, HOUR).await;
    let two = server(&bench, &sweep, HOUR).await;
    let three = server(&bench, &sweep, HOUR).await;
    for turn in 1..=3 {
        let ran = tokio::try_join!(
            one.run_due_tasks(),
            two.run_due_tasks(),
            three.run_due_tasks()
        );
        ran.expect("an answer");
        assert_eq!(sweep.turns(), turn);
        bench.clock.advance(Duration::hours(1));
    }
}

#[tokio::test]
async fn a_server_that_slept_does_not_make_up_for_every_turn() {
    let bench = Bench::new().await;
    let sweep = Arc::<Sweep>::default();
    let server = server(&bench, &sweep, HOUR).await;
    for (sleeps, turns) in [(0, 1), (30 * 60, 2), (0, 2), (59, 2), (1, 3)] {
        bench.clock.advance(Duration::minutes(sleeps));
        server.run_due_tasks().await.expect("an answer");
        assert_eq!(sweep.turns(), turns);
    }
}

#[tokio::test]
async fn a_task_that_failed_comes_back_sooner() {
    let bench = Bench::new().await;
    let sweep = Arc::new(Sweep {
        fails: true,
        ..Sweep::default()
    });
    let server = server(&bench, &sweep, HOUR).await;
    for (minutes, turns) in [(0, 1), (4, 1), (1, 2)] {
        bench.clock.advance(Duration::minutes(minutes));
        server.run_due_tasks().await.expect("an answer");
        assert_eq!(sweep.turns(), turns);
    }
}

#[tokio::test]
async fn a_task_that_runs_more_often_now_does_not_wait_for_the_old_time() {
    let bench = Bench::new().await;
    let sweep = Arc::<Sweep>::default();
    let before = server(&bench, &sweep, 24 * HOUR).await;
    before.run_due_tasks().await.expect("an answer");
    let after = server(&bench, &sweep, HOUR).await;
    for (hours, turns) in [(0, 1), (1, 2)] {
        bench.clock.advance(Duration::hours(hours));
        after.run_due_tasks().await.expect("an answer");
        assert_eq!(sweep.turns(), turns);
    }
}

/// Makes the sweep due in a transaction that is kept or not.
async fn wake(bench: &Bench, is_kept: bool) {
    let txn = bench.db.plain_txn().await.expect("a transaction");
    let woken = make_due(&txn, &PINS, &SWEEP, bench.now()).await;
    woken.expect("a task that is due");
    if is_kept {
        txn.commit().await.expect("a kept transaction");
    }
}

#[tokio::test]
async fn a_task_that_is_made_due_does_not_wait_for_its_clock() {
    let bench = Bench::new().await;
    let sweep = Arc::<Sweep>::default();
    let server = server(&bench, &sweep, HOUR).await;
    for (is_woken, is_kept, turns) in [
        (false, false, 1),
        (false, false, 1),
        (true, false, 1),
        (true, true, 2),
        (false, false, 2),
    ] {
        if is_woken {
            wake(&bench, is_kept).await;
        }
        server.run_due_tasks().await.expect("an answer");
        assert_eq!(sweep.turns(), turns);
    }
    bench.clock.advance(Duration::hours(1));
    server.run_due_tasks().await.expect("an answer");
    assert_eq!(
        sweep.turns(),
        3,
        "its clock goes on from the turn it was woken for"
    );
}

#[tokio::test]
async fn two_tasks_of_one_name_are_a_problem() {
    let bench = Bench::new().await;
    let sweep = Arc::<Sweep>::default();
    let server = server(&bench, &sweep, HOUR).await;
    assert_eq!(server.problems().len(), 0);
    let again = IntervalTask::new(SWEEP, HOUR, Sweeper(sweep));
    let server = server.with(&PINS, &(), Vec::new(), vec![again]);
    assert_eq!(server.problems(), ["pins has two tasks named sweep"]);
}
