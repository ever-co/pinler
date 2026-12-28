// SPDX-License-Identifier: Apache-2.0
//! The country of a search.

/// Whether a text has the form of a country code: two letters of ASCII, large or small.
#[must_use]
pub fn is_country(text: &str) -> bool {
    text.len() == 2 && text.bytes().all(|byte| byte.is_ascii_alphabetic())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_country_is_a_code_of_two_letters() {
        for code in ["GB", "es", "Pt"] {
            assert!(is_country(code), "{code}");
        }
        for other in ["", "E", "ESP", "Spain", "é", "E5", " ES"] {
            assert!(!is_country(other), "{other}");
        }
    }
}
