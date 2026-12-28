// SPDX-License-Identifier: Apache-2.0
//! What runs beside the answers to requests: the job runner, the delivery of events, tasks on a clock.

use std::sync::Arc;
use std::time::Duration;

pub use async_trait::async_trait;
use tokio::task::JoinSet;
pub use tokio_util::sync::CancellationToken;
use tokio_util::task::AbortOnDropHandle;

/// The pause before a part that failed is started again, the first time and at most.
const PAUSE: (Duration, Duration) = (Duration::from_secs(1), Duration::from_secs(60));

/// A part of the server that runs until the server stops.
#[async_trait]
pub trait Background: Send + Sync + 'static {
    /// Its name in the log.
    fn name(&self) -> &'static str;

    /// Runs until `stop` is cancelled, then finishes what it has begun. When it ends before that, it is started again.
    async fn run(&self, stop: CancellationToken) -> Result<(), String>;
}

/// The running parts. They end with this value.
#[derive(Debug)]
pub struct Worker {
    running: JoinSet<()>,
    stop: CancellationToken,
}

impl Worker {
    /// Starts every part.
    #[must_use]
    pub fn start(parts: Vec<Arc<dyn Background>>, stop: &CancellationToken) -> Self {
        let mut running = JoinSet::new();
        for part in parts {
            running.spawn(keep_running(part, stop.child_token()));
        }
        Self {
            running,
            stop: stop.clone(),
        }
    }

    /// Asks every part to finish, and waits for them. False when some had not finished after `patience`: those are
    /// broken off.
    pub async fn stop(mut self, patience: Duration) -> bool {
        self.stop.cancel();
        let finished = async { while self.running.join_next().await.is_some() {} };
        tokio::time::timeout(patience, finished).await.is_ok()
    }
}

async fn keep_running(part: Arc<dyn Background>, stop: CancellationToken) {
    let mut pause = PAUSE.0;
    while !stop.is_cancelled() {
        let name = part.name();
        let run = AbortOnDropHandle::new(tokio::spawn({
            let (part, stop) = (part.clone(), stop.clone());
            async move { part.run(stop).await }
        }));
        let ended = match run.await {
            Ok(Ok(())) => "it ended".to_owned(),
            Ok(Err(reason)) => reason,
            Err(panic) => panic.to_string(),
        };
        if stop.is_cancelled() {
            return;
        }
        tracing::error!(part = name, reason = ended, "a background part stopped");
        tokio::select! {
            () = tokio::time::sleep(pause) => {}
            () = stop.cancelled() => {}
        }
        pause = (pause * 2).min(PAUSE.1);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;

    /// Fails twice, then runs until it is stopped.
    #[derive(Default)]
    struct Unsteady {
        starts: AtomicU32,
        finished: AtomicU32,
    }

    #[async_trait]
    impl Background for Unsteady {
        fn name(&self) -> &'static str {
            "unsteady"
        }

        async fn run(&self, stop: CancellationToken) -> Result<(), String> {
            match self.starts.fetch_add(1, Ordering::SeqCst) {
                0 => Err("no connection".to_owned()),
                1 => panic!("a mistake"),
                _ => {
                    stop.cancelled().await;
                    self.finished.fetch_add(1, Ordering::SeqCst);
                    Ok(())
                }
            }
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_part_that_fails_is_started_again_and_one_that_is_stopped_finishes() {
        let part = Arc::new(Unsteady::default());
        let stop = CancellationToken::new();
        let worker = Worker::start(vec![part.clone()], &stop);
        tokio::time::sleep(Duration::from_secs(10)).await;
        assert_eq!(part.starts.load(Ordering::SeqCst), 3);
        assert!(worker.stop(Duration::from_secs(5)).await);
        assert_eq!(part.finished.load(Ordering::SeqCst), 1);
    }

    struct Deaf(Arc<AtomicU32>);

    #[async_trait]
    impl Background for Deaf {
        fn name(&self) -> &'static str {
            "deaf"
        }

        async fn run(&self, _: CancellationToken) -> Result<(), String> {
            loop {
                self.0.fetch_add(1, Ordering::SeqCst);
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_part_that_does_not_finish_is_broken_off() {
        let turns = Arc::new(AtomicU32::default());
        let parts: Vec<Arc<dyn Background>> = vec![Arc::new(Deaf(turns.clone()))];
        let worker = Worker::start(parts, &CancellationToken::new());
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert!(!worker.stop(Duration::from_secs(5)).await);
        tokio::task::yield_now().await;
        let until_then = turns.load(Ordering::SeqCst);
        assert!(until_then > 1);
        tokio::time::sleep(Duration::from_secs(60)).await;
        assert_eq!(turns.load(Ordering::SeqCst), until_then);
    }
}
