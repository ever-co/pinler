// SPDX-License-Identifier: Apache-2.0
//! The time of the machine, for work that really waits.

use std::time::Duration;

use ever_pinler_core::async_trait;
use ever_pinler_crawler::Clock;
use tokio::time::Instant;

/// Real time, counted from when it was made.
#[derive(Debug, Clone, Copy)]
pub struct Waits(Instant);

impl Waits {
    /// A clock that starts now.
    #[must_use]
    pub fn from_now() -> Self {
        Self(Instant::now())
    }
}

#[async_trait]
impl Clock for Waits {
    fn now(&self) -> Duration {
        self.0.elapsed()
    }

    async fn sleep(&self, how_long: Duration) {
        tokio::time::sleep(how_long).await;
    }
}
