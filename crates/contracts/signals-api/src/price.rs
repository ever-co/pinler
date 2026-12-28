// SPDX-License-Identifier: Apache-2.0
//! What a watch costs.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// What a watch would cost, before it is started. A person reads this first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WatchPrice {
    /// How many things it looks at now, such as companies.
    pub things: u32,
    /// One look, in millionths of a US dollar. Nothing when no price is known, which is never the same as free.
    pub one_look_micros: Option<u64>,
    /// A month of looks. Nothing as above.
    pub a_month_micros: Option<u64>,
    /// Whether these are the most it can be, because nobody knows before how many rows an answer has.
    pub is_at_most: bool,
    /// What people call the services that are paid. None when the watch is free.
    pub paid_services: Vec<String>,
}

impl WatchPrice {
    /// The price of a watch over so many things that asks nobody who is paid.
    #[must_use]
    pub const fn free(things: u32) -> Self {
        Self {
            things,
            one_look_micros: Some(0),
            a_month_micros: Some(0),
            is_at_most: false,
            paid_services: Vec::new(),
        }
    }

    /// Whether it is known to cost nothing.
    #[must_use]
    pub fn is_free(&self) -> bool {
        self.one_look_micros == Some(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_price_nobody_knows_is_not_free() {
        assert!(WatchPrice::free(20).is_free());
        let unknown = WatchPrice {
            one_look_micros: None,
            a_month_micros: None,
            ..WatchPrice::free(20)
        };
        assert!(!unknown.is_free());
    }
}
