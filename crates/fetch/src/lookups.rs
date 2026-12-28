// SPDX-License-Identifier: Apache-2.0
//! Waiting for name servers. A lookup cannot be broken off, and a name server that never answers holds its place for many
//! seconds, so calls that name one gate share a few places and hold up nobody else.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use ever_pinler_plugin_api::outbound::{LookupGate, OutboundError, Reason};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio::time::{Instant, timeout_at};

use crate::Resolver;

/// The places of all calls that name no gate. Each is a thread that waits, and a workspace may take one in eight.
pub(crate) const SHARED_PLACES: usize = 128;

pub(crate) struct Lookups {
    resolver: Arc<dyn Resolver>,
    shared: Arc<Semaphore>,
    gates: Mutex<HashMap<(String, u16), Arc<Semaphore>>>,
}

impl Lookups {
    pub(crate) fn new(resolver: Arc<dyn Resolver>) -> Self {
        Self {
            resolver,
            shared: Arc::new(Semaphore::new(SHARED_PLACES)),
            gates: Mutex::default(),
        }
    }

    /// Every address of a name. `own` are the places of whoever asks, beside the ones everybody shares. Who stops waiting
    /// leaves the queue; a lookup that runs keeps its places to its end.
    pub(crate) async fn addresses(
        &self,
        name: &str,
        gate: Option<&LookupGate>,
        own: Option<Arc<Semaphore>>,
        deadline: Instant,
    ) -> Result<Vec<IpAddr>, OutboundError> {
        let shared = gate.map_or_else(|| self.shared.clone(), |gate| self.places(gate));
        // Who has a share of its own can go over it, and then the name server is not to blame.
        let too_late: fn(&str) -> OutboundError =
            if own.is_some() { no_place } else { not_in_time };
        // The own place comes first, so who waits for one holds no place of the others.
        let queues = own.into_iter().chain([shared]).collect();
        let patience = gate.map(|gate| Duration::from_millis(gate.wait_ms));
        let patience = patience.and_then(|patience| Instant::now().checked_add(patience));
        let until = patience.map_or(deadline, |patience| patience.min(deadline));
        let places = timeout_at(until, places_in(queues)).await;
        let places = places.map_err(|_| too_late(name))?;
        let places = places.ok_or_else(|| broken(name))?;
        let found = timeout_at(until, self.look_up(name, places)).await;
        found.unwrap_or_else(|_| Err(not_in_time(name)))
    }

    async fn look_up(
        &self,
        name: &str,
        places: Vec<OwnedSemaphorePermit>,
    ) -> Result<Vec<IpAddr>, OutboundError> {
        let resolver = self.resolver.clone();
        let asked = name.to_owned();
        let running = tokio::spawn(async move {
            let found = resolver.addresses(&asked).await;
            drop(places);
            found
        });
        running.await.map_err(|_| broken(name))?
    }

    fn places(&self, gate: &LookupGate) -> Arc<Semaphore> {
        let mut gates = self.gates.lock().unwrap_or_else(PoisonError::into_inner);
        let places = usize::from(gate.places.max(1));
        let key = (gate.name.clone(), gate.places);
        let known = gates.entry(key);
        known
            .or_insert_with(|| Arc::new(Semaphore::new(places)))
            .clone()
    }
}

/// A place in each of these, one after the other. None when one of them was closed.
async fn places_in(queues: Vec<Arc<Semaphore>>) -> Option<Vec<OwnedSemaphorePermit>> {
    let mut places = Vec::new();
    for queue in queues {
        places.push(queue.acquire_owned().await.ok()?);
    }
    Some(places)
}

fn no_place(name: &str) -> OutboundError {
    let log = format!("{name}: no place was left to look this name up");
    OutboundError::new(Reason::NoPlace, log)
}

fn not_in_time(name: &str) -> OutboundError {
    let log = format!("{name}: The host name could not be resolved in time.");
    OutboundError::new(Reason::NameNotResolved, log)
}

fn broken(name: &str) -> OutboundError {
    OutboundError::new(Reason::NameNotResolved, format!("{name}: no lookup"))
}

#[cfg(test)]
mod tests {
    use std::net::Ipv4Addr;
    use std::sync::atomic::{AtomicU32, Ordering};

    use ever_pinler_core::async_trait;
    use ever_pinler_core::id::WorkspaceId;
    use futures_util::future::join_all;
    use uuid::Uuid;

    use super::*;
    use crate::shares::Shares;

    /// A name server that never answers for names below `silent.test`, takes its time for names below `slow.test` and falls
    /// over names below `broken.test`. It counts what it was asked.
    #[derive(Default)]
    struct Silent(AtomicU32);

    #[async_trait]
    impl Resolver for Silent {
        async fn addresses(&self, name: &str) -> Result<Vec<IpAddr>, OutboundError> {
            self.0.fetch_add(1, Ordering::SeqCst);
            if name.ends_with("slow.test") {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            if name.ends_with("silent.test") {
                std::future::pending::<()>().await;
            }
            assert!(
                !name.ends_with("broken.test"),
                "a name server that falls over"
            );
            Ok(vec![IpAddr::V4(Ipv4Addr::LOCALHOST)])
        }

        async fn text_records(&self, _: &str) -> Result<Vec<String>, OutboundError> {
            Ok(Vec::new())
        }
    }

    fn gate(wait_ms: u64) -> LookupGate {
        LookupGate {
            name: "page checks".into(),
            places: 2,
            wait_ms,
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_silent_name_server_holds_the_places_of_its_gate_and_no_others() {
        let silent = Arc::new(Silent::default());
        let lookups = Lookups::new(silent.clone());
        let deadline = Instant::now() + Duration::from_mins(1);
        let gate = gate(10_000);
        let started = Instant::now();
        let ask = |name| lookups.addresses(name, Some(&gate), None, deadline);
        let (first, second, third) =
            tokio::join!(ask("a.silent.test"), ask("b.silent.test"), ask("c.test"));
        for late in [first, second, third] {
            let late = late.expect_err("no place is free");
            assert_eq!(late.reason, Reason::NameNotResolved);
            assert!(late.log.contains("could not be resolved in time."));
        }
        assert_eq!(started.elapsed(), Duration::from_secs(10));
        // The two that were never answered keep their places, and the third never ran.
        assert_eq!(silent.0.load(Ordering::SeqCst), 2);
        assert!(ask("d.test").await.is_err());
        assert_eq!(silent.0.load(Ordering::SeqCst), 2);

        let beside = lookups.addresses("d.test", None, None, deadline).await;
        assert_eq!(beside.expect("an address").len(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn who_asks_a_silent_name_server_holds_up_only_their_own_work() {
        let silent = Arc::new(Silent::default());
        let lookups = Lookups::new(silent.clone());
        let deadline = Instant::now() + Duration::from_mins(1);
        let gate = LookupGate {
            places: 3,
            ..gate(10_000)
        };
        let share = || Arc::new(Semaphore::new(2));
        let (own, other) = (share(), share());
        let ask = |name| lookups.addresses(name, Some(&gate), Some(own.clone()), deadline);
        let (first, second, third) = tokio::join!(
            ask("a.silent.test"),
            ask("b.silent.test"),
            ask("c.silent.test")
        );
        let reasons = [first, second, third].map(|late| late.expect_err("no answer").reason);
        let expected = [
            Reason::NameNotResolved,
            Reason::NameNotResolved,
            Reason::NoPlace,
        ];
        assert_eq!(reasons, expected);
        assert_eq!(silent.0.load(Ordering::SeqCst), 2, "the third never ran");
        let found = lookups.addresses("d.test", Some(&gate), Some(other), deadline);
        assert_eq!(found.await.expect("an address").len(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn a_workspace_that_asks_fifty_services_at_once_waits_for_four_answers() {
        let lookups = Lookups::new(Arc::new(Silent::default()));
        let shares = Shares::default();
        let [busy, other] = [1, 2].map(|nth| WorkspaceId(Uuid::from_u128(nth)));
        let started = Instant::now();
        let deadline = started + Duration::from_secs(30);
        let ask = async |workspace, name: String| {
            let own = shares.lookups(workspace, None);
            let found = lookups.addresses(&name, None, Some(own), deadline).await;
            assert_eq!(found.expect("an address").len(), 1);
            started.elapsed().as_millis()
        };
        let services = (0..50).map(|nth| ask(busy, format!("{nth}.slow.test")));
        let (last, beside) = tokio::join!(join_all(services), ask(other, "a.slow.test".to_owned()));
        assert_eq!(last.into_iter().max(), Some(400));
        assert_eq!(beside, 100, "the other workspace waits for nobody");
    }

    #[tokio::test(start_paused = true)]
    async fn a_look_up_that_falls_over_gives_its_places_back() {
        let lookups = Lookups::new(Arc::new(Silent::default()));
        let deadline = Instant::now() + Duration::from_mins(1);
        let (gate, own) = (gate(10_000), Arc::new(Semaphore::new(1)));
        for _ in 0..3 {
            let ask = lookups.addresses("a.broken.test", Some(&gate), Some(own.clone()), deadline);
            let failed = ask.await.expect_err("no answer");
            assert_eq!(failed.reason, Reason::NameNotResolved);
        }
        assert_eq!(own.available_permits(), 1);
        assert_eq!(lookups.places(&gate).available_permits(), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn the_time_of_the_call_ends_the_wait_too() {
        let lookups = Lookups::new(Arc::new(Silent::default()));
        let started = Instant::now();
        let deadline = started + Duration::from_secs(3);
        let gate = gate(10_000);
        let late = lookups.addresses("a.silent.test", Some(&gate), None, deadline);
        let late = late.await.expect_err("too late");
        assert_eq!(late.reason, Reason::NameNotResolved);
        assert_eq!(started.elapsed(), Duration::from_secs(3));
    }
}
