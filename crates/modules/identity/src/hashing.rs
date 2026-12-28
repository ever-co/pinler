// SPDX-License-Identifier: Apache-2.0
//! Password hashes run beside the threads that answer requests, as many at once as the server has cores; the others
//! wait their turn. Each takes about 32 MB, so a burst of sign-ins cannot use up the memory of the server.

use std::num::NonZero;
use std::sync::{Arc, LazyLock};
use std::thread::available_parallelism;

use ever_pinler_http::{ApiError, ApiResult};
use tokio::sync::Semaphore;

use crate::formats::{hash_password, password_fits};

/// The turns of the whole process.
static TURNS: LazyLock<Arc<Semaphore>> = LazyLock::new(|| Arc::new(Semaphore::new(cores())));

fn cores() -> usize {
    available_parallelism().map_or(1, NonZero::get)
}

/// The hash of a new password.
pub(crate) async fn hashed(password: String) -> ApiResult<String> {
    let made = in_turn(&TURNS, move || hash_password(&password)).await?;
    made.map_err(ApiError::internal)
}

/// Whether a password fits its hash. Without one a hash is made all the same, so an address nobody has takes as long
/// as a known one.
pub(crate) async fn fits(password: String, stored: Option<String>) -> ApiResult<bool> {
    in_turn(&TURNS, move || {
        let Some(stored) = stored else {
            let _spent = hash_password(&password);
            return false;
        };
        password_fits(&password, &stored)
    })
    .await
}

/// Runs the work on a blocking thread once a turn is free. The turn goes with the work, so a request that is dropped
/// meanwhile still holds it until the hash is done.
async fn in_turn<T: Send + 'static>(
    turns: &Arc<Semaphore>,
    work: impl FnOnce() -> T + Send + 'static,
) -> ApiResult<T> {
    let turn = Arc::clone(turns).acquire_owned().await;
    let turn = turn.map_err(ApiError::internal)?;
    let done = tokio::task::spawn_blocking(move || {
        let made = work();
        drop(turn);
        made
    });
    done.await.map_err(ApiError::internal)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use super::*;

    /// Eight hashes with two turns: never more than two at once.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn no_more_run_at_once_than_there_are_turns() {
        let turns = Arc::new(Semaphore::new(2));
        let running = Arc::new(AtomicUsize::new(0));
        let most = Arc::new(AtomicUsize::new(0));
        let works = (0..8).map(|_| {
            let running = Arc::clone(&running);
            let most = Arc::clone(&most);
            let turns = Arc::clone(&turns);
            async move {
                let work = move || {
                    let now = running.fetch_add(1, Ordering::SeqCst) + 1;
                    most.fetch_max(now, Ordering::SeqCst);
                    std::thread::sleep(Duration::from_millis(30));
                    running.fetch_sub(1, Ordering::SeqCst);
                };
                in_turn(&turns, work).await
            }
        });
        let done = futures_util::future::join_all(works).await;
        assert!(done.iter().all(Result::is_ok));
        assert_eq!(most.load(Ordering::SeqCst), 2);
    }

    /// A request that is dropped while its hash runs gives the turn back only when the hash is done.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_dropped_request_keeps_its_turn_until_the_hash_ends() {
        let turns = Arc::new(Semaphore::new(1));
        let work = || std::thread::sleep(Duration::from_millis(200));
        let waited = tokio::time::timeout(Duration::from_millis(20), in_turn(&turns, work)).await;
        assert!(waited.is_err(), "the hash outlasts the request");
        assert_eq!(turns.available_permits(), 0);
        tokio::time::sleep(Duration::from_millis(400)).await;
        assert_eq!(turns.available_permits(), 1);
    }

    #[test]
    fn there_is_a_turn_for_every_core() {
        assert!(cores() >= 1);
        assert_eq!(TURNS.available_permits(), cores());
    }
}
