// SPDX-License-Identifier: Apache-2.0
//! How a keyword is ranked as a headline to write.

/// The kind of a keyword a competitor ranks for and the project does not.
pub const GAP: &str = "keyword-gap";

/// Searches a month of a keyword whose supplier names none.
const UNKNOWN_VOLUME: f64 = 10.0;
/// Difficulty, from 0 to 100, of a keyword whose supplier names none.
const UNKNOWN_DIFFICULTY: f64 = 50.0;
/// Keeps an easy keyword with few searches from standing above everything.
const BASE_DIFFICULTY: f64 = 10.0;
const GAP_WEIGHT: f64 = 1.5;

/// Searches a month against difficulty. A gap counts half again.
///
/// ```
/// use ever_pinler_keyword_score::{GAP, score};
/// assert!(score(GAP, Some(100.0), Some(40.0)) > score("keyword", Some(100.0), Some(40.0)));
/// ```
pub fn score(kind: &str, volume: Option<f64>, difficulty: Option<f64>) -> f64 {
    let volume = volume.unwrap_or(UNKNOWN_VOLUME);
    let difficulty = difficulty.unwrap_or(UNKNOWN_DIFFICULTY);
    let weight = if kind == GAP { GAP_WEIGHT } else { 1.0 };
    volume / (difficulty + BASE_DIFFICULTY) * weight
}
