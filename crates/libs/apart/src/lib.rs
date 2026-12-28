// SPDX-License-Identifier: Apache-2.0
//! Rules of plugins, asked so that one of them costs nobody but itself.
//!
//! Every rule that is installed is asked about every page and after every run, and by then a supplier may have been
//! paid. A rule that hangs, calculates without an end or panics must not take the run with it. [`Apart`] stands around
//! the rules of one plugin and fills the same contract: each call has a thread of its own and ends after its time, and
//! what went wrong comes back as an error like any other.

use std::any::Any;
use std::future::Future;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_page_rule_api::{Inspected, Inspection, PageRuleList, PageRules};
use ever_pinler_recommendation_rule_api::{Added, Evaluation, RecommendationRules};
use tokio::runtime::Handle;
use tokio::task::spawn_blocking;
use tokio::time::timeout;

/// The code of rules that did not answer in their time.
pub const TIMED_OUT: &str = "timed_out";
/// The code of rules that panicked.
pub const PANICKED: &str = "panicked";

/// The rules of a plugin, with a thread and a time for each call.
///
/// Rules that wait are stopped when their time is over. Rules that calculate cannot be stopped from outside: only their
/// answer is not waited for. So whoever ran out of time once is not asked again, and at most one thread is lost to it.
pub struct Apart<R: ?Sized> {
    rules: Arc<R>,
    limit: Duration,
    ran_out: AtomicBool,
}

impl<R: ?Sized> std::fmt::Debug for Apart<R> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut shown = formatter.debug_struct("Apart");
        let shown = shown.field("limit", &self.limit);
        shown
            .field("ran_out", &self.ran_out)
            .finish_non_exhaustive()
    }
}

/// How a call ended that has no answer.
enum Ended {
    OutOfTime,
    Panicked(String),
    /// The machine had no thread for it.
    NotBegun(std::io::Error),
}

impl<R: ?Sized + Send + Sync + 'static> Apart<R> {
    /// These rules, with this time for each call.
    #[must_use]
    pub const fn new(rules: Arc<R>, limit: Duration) -> Self {
        Self {
            rules,
            limit,
            ran_out: AtomicBool::new(false),
        }
    }

    async fn ask<T, F>(&self, asked: impl FnOnce(Arc<R>) -> F + Send) -> Answer<T>
    where
        T: Send + 'static,
        F: Future<Output = Answer<T>> + Send + 'static,
    {
        let out_of_time = || {
            let log = format!("no answer within {} ms", self.limit.as_millis());
            CallError::permanent(TIMED_OUT, log)
        };
        if self.ran_out.load(Ordering::Relaxed) {
            return Err(out_of_time());
        }
        let ended = on_a_thread(self.limit, asked(Arc::clone(&self.rules))).await;
        ended.unwrap_or_else(|ended| {
            Err(match ended {
                Ended::OutOfTime => {
                    self.ran_out.store(true, Ordering::Relaxed);
                    out_of_time()
                }
                Ended::Panicked(words) => CallError::permanent(PANICKED, words),
                Ended::NotBegun(error) => CallError::permanent("no_thread", error.to_string()),
            })
        })
    }
}

/// Does the work on a new thread and waits for it no longer than its time, which is counted by the clock of the machine.
///
/// It is no thread of the runtime: a server that stops waits for those, and it would wait for one that calculates
/// without an end as well.
async fn on_a_thread<T: Send + 'static>(
    limit: Duration,
    work: impl Future<Output = T> + Send + 'static,
) -> Result<T, Ended> {
    let here = Handle::current();
    let (tell, told) = mpsc::channel();
    let thread = thread::Builder::new().name("rule".to_owned());
    let begun = thread.spawn(move || {
        let done = catch_unwind(AssertUnwindSafe(|| {
            here.block_on(async { timeout(limit, work).await.ok() })
        }));
        // Nobody listens any more when the time was over before.
        let _ = tell.send(done);
    });
    begun.map_err(Ended::NotBegun)?;
    match spawn_blocking(move || told.recv_timeout(limit)).await {
        Ok(Ok(Ok(Some(done)))) => Ok(done),
        Ok(Ok(Err(panic))) => Err(Ended::Panicked(words_of(&*panic))),
        Ok(Ok(Ok(None)) | Err(_)) | Err(_) => Err(Ended::OutOfTime),
    }
}

/// What a panic said, for the log.
fn words_of(panic: &(dyn Any + Send)) -> String {
    let text = panic.downcast_ref::<&str>().copied();
    let text = text.or_else(|| panic.downcast_ref::<String>().map(String::as_str));
    text.unwrap_or("it panicked without a word").to_owned()
}

#[async_trait]
impl PageRules for Apart<dyn PageRules> {
    async fn rules(&self, call: &Call, nothing: Nothing) -> Answer<PageRuleList> {
        let call = call.clone();
        self.ask(|rules| async move { rules.rules(&call, nothing).await })
            .await
    }

    async fn inspect(&self, call: &Call, inspection: Inspection) -> Answer<Inspected> {
        let call = call.clone();
        self.ask(|rules| async move { rules.inspect(&call, inspection).await })
            .await
    }
}

#[async_trait]
impl RecommendationRules for Apart<dyn RecommendationRules> {
    async fn evaluate(&self, call: &Call, evaluation: Evaluation) -> Answer<Added> {
        let call = call.clone();
        self.ask(|rules| async move { rules.evaluate(&call, evaluation).await })
            .await
    }
}
