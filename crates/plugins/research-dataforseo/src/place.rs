// SPDX-License-Identifier: Apache-2.0
//! Where a question is asked.

use ever_pinler_text_rules::characters::trim;

use crate::regions::region_name;

/// The sentence for a question without a place.
pub(crate) const NO_PLACE: &str = "A market or supplier location code is required.";

/// The sentence for a question without a language.
pub(crate) const NO_LANGUAGE: &str = "A language is required.";

/// The place the supplier knows a market by: the English name for a code of two letters, any other text as it is
/// written. An empty market has none.
pub(crate) fn place_of(market: &str) -> Option<String> {
    let market = trim(market);
    let is_code = market.len() == 2 && market.bytes().all(|byte| byte.is_ascii_alphabetic());
    let place = if is_code {
        region_name(&market.to_ascii_uppercase()).to_owned()
    } else {
        market.to_owned()
    };
    (!place.is_empty()).then_some(place)
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    const NAMES: &str = include_str!("../../../../tests/golden/supplier-regions/names.json");

    #[test]
    fn every_code_of_two_letters_has_the_name_the_old_app_gave_it() {
        let old: Value = serde_json::from_str(NAMES).expect("the recording");
        let mut named = 0;
        for first in 'A'..='Z' {
            for second in 'A'..='Z' {
                let code = format!("{first}{second}");
                let expected = old["named"][&code].as_str().unwrap_or(&code);
                assert_eq!(place_of(&code).as_deref(), Some(expected), "{code}");
                named += usize::from(expected != code);
            }
        }
        assert_eq!(
            Some(named),
            old["named"].as_object().map(serde_json::Map::len)
        );
    }

    #[test]
    fn a_market_in_words_stays_as_it_is_written() {
        let old: Value = serde_json::from_str(NAMES).expect("the recording");
        for pair in old["asWritten"].as_array().expect("the pairs") {
            let market = pair[0].as_str().expect("a market");
            assert_eq!(json!(place_of(market)), pair[1], "{market:?}");
        }
        assert_eq!(place_of(" \u{feff}"), None);
    }
}
