// SPDX-License-Identifier: Apache-2.0
//! How many letters a sender writes in a day at most, from `data/pace.json`.

use std::sync::LazyLock;

use serde::Deserialize;

const FILE: &str = include_str!("../data/pace.json");

/// The ceiling for letters, with its reason.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct LetterPace {
    /// How many letters one sender writes in a day at most, to everybody together.
    pub letters_a_day: u32,
    /// Why, for whoever would like to change it.
    pub why: String,
}

/// The ceiling. When its file does not read, no letter goes out.
static PACE: LazyLock<LetterPace> =
    LazyLock::new(|| serde_json::from_str(FILE).unwrap_or_default());

/// How many letters a sender writes in a day at most. An approval can ask for fewer, never for more.
#[must_use]
pub fn letter_pace() -> &'static LetterPace {
    &PACE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sender_writes_at_most_twenty_letters_a_day() {
        assert_eq!(letter_pace().letters_a_day, 20);
        assert!(letter_pace().why.ends_with('.'));
    }
}
