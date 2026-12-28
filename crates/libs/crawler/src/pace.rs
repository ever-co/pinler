// SPDX-License-Identifier: Apache-2.0
//! How fast a crawl asks one host: so many requests at once, and a pause between two.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

/// The time of the caller. A crawl never reads a clock of its own, so a test decides how time passes.
#[async_trait]
pub trait Clock: Send + Sync {
    /// The time since some start. It never goes back.
    fn now(&self) -> Duration;

    /// Waits so long.
    async fn sleep(&self, how_long: Duration);
}

/// The longest pause between two requests a site can ask for. A site that asks for more is read at this speed.
pub const LONGEST_PAUSE: Duration = Duration::from_secs(60);
/// How often a crawl looks again whether a place to ask is free.
const LOOK_AGAIN: Duration = Duration::from_millis(20);

/// How fast a crawl may ask one host.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Speed {
    /// Requests at the same time, at least one.
    pub parallel: u8,
    /// The pause between the start of two requests, in milliseconds.
    pub pause_ms: u32,
}

impl Speed {
    /// One request at a time, one a second.
    pub const GENTLE: Self = Self {
        parallel: 1,
        pause_ms: 1_000,
    };
}

#[derive(Debug, Clone, Copy)]
struct Host {
    running: u8,
    next: Duration,
    pause: Duration,
}

/// The pace of every host of one crawl.
pub struct Pace {
    clock: Arc<dyn Clock>,
    speed: Speed,
    hosts: Arc<Mutex<HashMap<String, Host>>>,
}

/// A place to ask a host. The next request waits for the pause, and the place is free again when this goes.
pub struct Turn {
    origin: String,
    hosts: Arc<Mutex<HashMap<String, Host>>>,
}

impl Drop for Turn {
    fn drop(&mut self) {
        let mut hosts = self.hosts.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(host) = hosts.get_mut(&self.origin) {
            host.running = host.running.saturating_sub(1);
        }
    }
}

impl Pace {
    /// The pace of a new crawl.
    #[must_use]
    pub fn new(clock: Arc<dyn Clock>, speed: Speed) -> Self {
        Self {
            clock,
            speed,
            hosts: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// How fast each host is asked at most.
    #[must_use]
    pub fn speed(&self) -> Speed {
        self.speed
    }

    /// The time of the crawl.
    #[must_use]
    pub fn clock(&self) -> &Arc<dyn Clock> {
        &self.clock
    }

    fn with_host<T>(&self, origin: &str, change: impl FnOnce(&mut Host) -> T) -> T {
        let mut hosts = self.hosts.lock().unwrap_or_else(PoisonError::into_inner);
        let pause = Duration::from_millis(self.speed.pause_ms.into());
        let host = hosts.entry(origin.to_owned()).or_insert(Host {
            running: 0,
            next: Duration::ZERO,
            pause: pause.min(LONGEST_PAUSE),
        });
        change(host)
    }

    /// Makes the pause of a host at least so long, because the site asked for it.
    pub fn ask_pause(&self, origin: &str, pause: Duration) {
        self.with_host(origin, |host| {
            host.pause = host.pause.max(pause.min(LONGEST_PAUSE));
        });
    }

    /// Waits so long before the next request to a host, and doubles its pause, because it said it is busy.
    pub fn slow_down(&self, origin: &str, wait: Duration) {
        let now = self.clock.now();
        self.with_host(origin, |host| {
            host.next = host.next.max(now + wait.min(LONGEST_PAUSE));
            let doubled = host.pause.max(Duration::from_millis(500)) * 2;
            host.pause = doubled.min(LONGEST_PAUSE);
        });
    }

    /// The pause of a host now.
    #[must_use]
    pub fn pause_of(&self, origin: &str) -> Duration {
        self.with_host(origin, |host| host.pause)
    }

    /// Waits for a place to ask a host.
    pub async fn turn(&self, origin: &str) -> Turn {
        let parallel = self.speed.parallel.max(1);
        loop {
            let now = self.clock.now();
            let wait = self.with_host(origin, |host| {
                let is_free = host.running < parallel;
                if is_free && now >= host.next {
                    host.running += 1;
                    host.next = now + host.pause;
                    return None;
                }
                let until_next = host.next.saturating_sub(now);
                Some(if is_free { until_next } else { LOOK_AGAIN })
            });
            let Some(wait) = wait else {
                return Turn {
                    origin: origin.to_owned(),
                    hosts: self.hosts.clone(),
                };
            };
            self.clock.sleep(wait.max(Duration::from_millis(1))).await;
        }
    }
}
