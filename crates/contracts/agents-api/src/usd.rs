// SPDX-License-Identifier: Apache-2.0
//! Money in a file.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Millionths in one dollar.
const MILLION: f64 = 1_000_000.0;

/// The largest amount a file may name, in dollars.
const LARGEST: f64 = 1_000.0;

/// An amount in US dollars as somebody writes it into a file: `0.30`. It is counted in millionths of a dollar, so that
/// sums are exact.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    JsonSchema,
)]
#[serde(try_from = "f64", into = "f64")]
#[schemars(extend("minimum" = 0, "maximum" = 1000))]
pub struct Usd(u64);

/// A number that is no amount.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoUsd;

impl std::fmt::Display for NoUsd {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("must be US dollars from 0 to 1000 with at most 6 decimals")
    }
}

impl std::error::Error for NoUsd {}

impl Usd {
    /// So many millionths of a dollar.
    #[must_use]
    pub const fn from_micros(micros: u64) -> Self {
        Self(micros)
    }

    /// The millionths of a dollar.
    #[must_use]
    pub const fn micros(self) -> u64 {
        self.0
    }
}

impl TryFrom<f64> for Usd {
    type Error = NoUsd;

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a whole number from 0 to a thousand million"
    )]
    fn try_from(dollars: f64) -> Result<Self, NoUsd> {
        if !(0.0..=LARGEST).contains(&dollars) {
            return Err(NoUsd);
        }
        let micros = dollars * MILLION;
        // The number of the file is the nearest one a computer has, so it can lie a little beside the millionth.
        let is_whole = (micros - micros.round()).abs() < 0.001;
        is_whole.then_some(Self(micros.round() as u64)).ok_or(NoUsd)
    }
}

impl From<Usd> for f64 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "the largest amount of a file has far fewer digits than the number holds"
    )]
    fn from(usd: Usd) -> Self {
        usd.0 as Self / MILLION
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_amount_is_exact_to_the_millionth() {
        let table = [
            ("0.3", 300_000),
            ("1", 1_000_000),
            ("0.000001", 1),
            ("0", 0),
            ("19.99", 19_990_000),
            ("1000", 1_000_000_000),
        ];
        for (written, micros) in table {
            let usd: Usd = serde_json::from_str(written).expect("an amount");
            assert_eq!(usd.micros(), micros, "{written}");
            let again = serde_json::to_string(&usd).expect("JSON");
            let back: Usd = serde_json::from_str(&again).expect("an amount");
            assert_eq!(back, usd, "{written}");
        }
        for wrong in ["-0.1", "1000.01", "0.0000001", "\"0.3\"", "null"] {
            assert!(serde_json::from_str::<Usd>(wrong).is_err(), "{wrong}");
        }
        assert_eq!(Usd::try_from(f64::NAN), Err(NoUsd));
    }
}
