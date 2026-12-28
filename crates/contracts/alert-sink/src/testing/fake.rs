// SPDX-License-Identifier: Apache-2.0
//! An alert channel kept in memory, for tests of everything that delivers alerts.
//!
//! [`FakeSink`] takes an alert the way a channel does: it refuses what the contract refuses, keeps one receipt for each
//! alert however often it comes, and answers a test's [`NextAnswer`] once. What it took stays in [`FakeSink::received`].
//! It sends nothing anywhere.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use ever_pinler_core::async_trait;
use ever_pinler_core::clock::Clock;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use uuid::Uuid;

use crate::failure::codes;
use crate::{AlertDelivery, AlertSink, Receipt, SinkAbout};

/// The id rules give the fake.
pub const ID: &str = "fake";

/// What the made-up other end does with the next alert.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NextAnswer {
    /// Busy: try later.
    Busy,
    /// Busy, and it says after how many seconds to come back.
    AskedToWait(u64),
    /// Refused for good.
    Refuse,
    /// Taken, and the answer never comes.
    Silent,
    /// Taken for all recipients but this one.
    TakenWithout(&'static str),
}

/// One alert the fake holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Received {
    /// The id of the alert.
    pub id: Uuid,
    /// The bytes it came as.
    pub bytes: String,
}

#[derive(Default)]
struct State {
    received: Vec<Received>,
    next: Option<NextAnswer>,
    refused_settings: Option<String>,
}

struct Inner {
    clock: Arc<dyn Clock>,
    state: Mutex<State>,
}

/// A channel in memory. A copy shares the same alerts.
#[derive(Clone)]
pub struct FakeSink(Arc<Inner>);

impl FakeSink {
    /// A channel that holds nothing yet, on this clock, which decides whether a caller still waits.
    #[must_use]
    pub fn new(clock: Arc<dyn Clock>) -> Self {
        Self(Arc::new(Inner {
            clock,
            state: Mutex::new(State::default()),
        }))
    }

    /// Every alert it holds, once each, in the order they first came.
    #[must_use]
    pub fn received(&self) -> Vec<Received> {
        self.state().received.clone()
    }

    /// What the other end does with the next alert. After it, every alert is taken again.
    pub fn answer_next(&self, answer: NextAnswer) {
        self.state().next = Some(answer);
    }

    /// From now on its settings do not hold, for this reason.
    pub fn refuse_settings(&self, sentence: &str) {
        self.state().refused_settings = Some(sentence.to_owned());
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[async_trait]
impl AlertSink for FakeSink {
    async fn deliver(&self, call: &Call, delivery: AlertDelivery) -> Answer<Receipt> {
        delivery.check()?;
        if call.deadline <= self.0.clock.now() {
            let log = "the caller stopped waiting before anything was sent";
            return Err(CallError::retry(codes::DEADLINE_PASSED, log));
        }
        let mut state = self.state();
        let busy = || CallError::retry(codes::BUSY, "the made-up channel is busy");
        let refused = match state.next.take() {
            Some(NextAnswer::Busy) => return Err(busy()),
            Some(NextAnswer::AskedToWait(seconds)) => return Err(busy().wait(seconds)),
            Some(NextAnswer::Refuse) => {
                let log = "the made-up channel refused the alert";
                return Err(CallError::permanent(codes::REFUSED, log));
            }
            Some(NextAnswer::Silent) => {
                let log = "the made-up channel did not answer";
                return Err(CallError::retry(codes::NO_ANSWER, log));
            }
            Some(NextAnswer::TakenWithout(recipient)) => vec![recipient.to_owned()],
            None => Vec::new(),
        };
        let id = delivery.event.id;
        if !state.received.iter().any(|held| held.id == id) {
            let bytes = delivery.bytes;
            state.received.push(Received { id, bytes });
        }
        Ok(Receipt { refused })
    }

    async fn about(&self, _: &Call, _: Nothing) -> Answer<SinkAbout> {
        Ok(SinkAbout {
            id: ID.to_owned(),
            name: "Made-up channel".to_owned(),
        })
    }

    async fn check_settings(&self, _: &Call, _: Nothing) -> Answer<Nothing> {
        match self.state().refused_settings.clone() {
            None => Ok(Nothing {}),
            Some(sentence) => {
                Err(CallError::halt(codes::SETTINGS, sentence.clone()).person(sentence))
            }
        }
    }
}
