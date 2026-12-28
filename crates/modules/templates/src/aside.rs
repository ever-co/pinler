// SPDX-License-Identifier: Apache-2.0
//! Work on a long text, away from the threads that answer everybody.

use std::num::NonZero;
use std::sync::LazyLock;
use std::thread::available_parallelism;

use ever_pinler_db::DbErr;
use tokio::sync::Semaphore;
use tokio::task::spawn_blocking;

/// Half of the processor at most, so whoever asks for something else is answered meanwhile.
static PLACES: LazyLock<Semaphore> = LazyLock::new(|| {
    let cores = available_parallelism().map_or(1, NonZero::get);
    Semaphore::new((cores / 2).max(1))
});

/// Does this work beside the threads that answer requests. The rules need a moment for the largest text.
pub(crate) async fn aside<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, DbErr> {
    // Nobody closes it, so this waits until a place is free. It is taken until the work is done, also when the caller
    // went away.
    let place = PLACES.acquire().await;
    let work = move || {
        let done = work();
        drop(place);
        done
    };
    // The reason could hold words of the text, so it is not passed on.
    let done = spawn_blocking(work).await;
    done.map_err(|_| DbErr::Custom("the work on a text broke off".to_owned()))
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;
    use std::time::Duration;

    use super::*;

    #[tokio::test]
    async fn others_are_answered_while_it_works() {
        let (answer, waits) = channel();
        // The test has one thread. If the work were done on it, nobody would send the word it waits for.
        let work = aside(move || waits.recv_timeout(Duration::from_secs(60)));
        let other = async { answer.send("answered").expect("somebody waits") };
        let (done, ()) = tokio::join!(work, other);
        assert_eq!(done.expect("no break"), Ok("answered"));
    }

    #[tokio::test]
    async fn work_that_breaks_off_says_nothing_of_the_text() {
        let broken = aside(|| assert!(String::new().contains("words"), "Dear Maria")).await;
        let said = broken.expect_err("it broke off").to_string();
        assert!(said.ends_with("the work on a text broke off"), "{said}");
    }
}
