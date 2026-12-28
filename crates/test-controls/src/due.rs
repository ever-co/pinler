// SPDX-License-Identifier: Apache-2.0
//! Runs what is due, until nothing is.

use std::collections::BTreeMap;
use std::sync::Arc;

use ever_pinler_core::async_trait;
use tokio::sync::Mutex;

/// So often the parts are asked again. Work that is still found then makes itself, and would never end.
const ROUNDS: u32 = 100;

/// A part of the server whose work waits for its time, such as the jobs.
#[async_trait]
pub trait DueWork: Send + Sync {
    /// Its name in the answer.
    fn name(&self) -> &'static str;

    /// Runs what is due now and returns when that has ended, with the name of each piece it ran. What a piece itself
    /// came to is not an error here.
    async fn run_due(&self) -> Result<Vec<String>, String>;
}

/// How many pieces each part ran.
pub(crate) type Ran = BTreeMap<&'static str, usize>;

/// The names of the pieces each part ran, in the order it ran them.
pub(crate) type Named = BTreeMap<&'static str, Vec<String>>;

/// What a run did.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Done {
    pub(crate) ran: Ran,
    pub(crate) names: Named,
}

/// The parts of a server with work that waits, in the order in which they are asked.
#[derive(Clone, Default)]
pub(crate) struct DueParts {
    parts: Vec<Arc<dyn DueWork>>,
    /// Held while work runs, so whoever asks second gets an answer when everything has ended.
    turn: Arc<Mutex<()>>,
}

impl DueParts {
    /// Adds a part.
    pub(crate) fn add(&mut self, part: Arc<dyn DueWork>) {
        self.parts.push(part);
    }

    /// Runs everything that is due, and what becomes due because of it.
    pub(crate) async fn run(&self) -> Result<Done, String> {
        let _turn = self.turn.lock().await;
        let mut done = Done::default();
        for part in &self.parts {
            done.ran.insert(part.name(), 0);
            done.names.insert(part.name(), Vec::new());
        }
        for _ in 0..ROUNDS {
            let mut found = 0;
            for part in &self.parts {
                let name = part.name();
                let pieces = part.run_due().await;
                let pieces = pieces.map_err(|reason| format!("{name}: {reason}"))?;
                *done.ran.entry(name).or_default() += pieces.len();
                found += pieces.len();
                done.names.entry(name).or_default().extend(pieces);
            }
            if found == 0 {
                return Ok(done);
            }
        }
        let ran = done.ran;
        Err(format!(
            "After {ROUNDS} rounds there is still work: {ran:?}"
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    /// Runs what another part left for it, and leaves as much for the next one.
    struct Handing {
        name: &'static str,
        waiting: Arc<AtomicUsize>,
        next: Arc<AtomicUsize>,
    }

    #[async_trait]
    impl DueWork for Handing {
        fn name(&self) -> &'static str {
            self.name
        }

        async fn run_due(&self) -> Result<Vec<String>, String> {
            let count = self.waiting.swap(0, Ordering::SeqCst);
            self.next.fetch_add(count, Ordering::SeqCst);
            Ok(vec![format!("{} piece", self.name); count])
        }
    }

    struct Broken;

    #[async_trait]
    impl DueWork for Broken {
        fn name(&self) -> &'static str {
            "events"
        }

        async fn run_due(&self) -> Result<Vec<String>, String> {
            Err("the database is away".to_owned())
        }
    }

    fn handing(
        name: &'static str,
        waiting: &Arc<AtomicUsize>,
        next: &Arc<AtomicUsize>,
    ) -> Arc<dyn DueWork> {
        let (waiting, next) = (waiting.clone(), next.clone());
        Arc::new(Handing {
            name,
            waiting,
            next,
        })
    }

    fn parts_of(parts: Vec<Arc<dyn DueWork>>) -> DueParts {
        let mut all = DueParts::default();
        for part in parts {
            all.add(part);
        }
        all
    }

    #[tokio::test]
    async fn work_that_makes_work_for_an_earlier_part_is_done_as_well() {
        let [first, second, end] = [0, 3, 0].map(|count| Arc::new(AtomicUsize::new(count)));
        let parts = parts_of(vec![
            handing("jobs", &first, &end),
            handing("tasks", &second, &first),
        ]);
        let done = parts.run().await.expect("an end");
        assert_eq!(done.ran, Ran::from([("jobs", 3), ("tasks", 3)]));
        let three = |name: &str| vec![format!("{name} piece"); 3];
        let named = Named::from([("jobs", three("jobs")), ("tasks", three("tasks"))]);
        assert_eq!(done.names, named);
        let again = parts.run().await.expect("an end");
        assert_eq!(again.ran, Ran::from([("jobs", 0), ("tasks", 0)]));
    }

    #[tokio::test]
    async fn work_that_never_ends_is_given_up() {
        let always = Arc::new(AtomicUsize::new(1));
        let parts = parts_of(vec![handing("jobs", &always, &always)]);
        let given_up = parts.run().await.expect_err("no end");
        assert!(given_up.contains("jobs"), "{given_up}");
    }

    #[tokio::test]
    async fn a_part_that_fails_is_named() {
        let parts = parts_of(vec![Arc::new(Broken)]);
        let failed = parts.run().await.expect_err("a failure");
        assert_eq!(failed, "events: the database is away");
    }
}
