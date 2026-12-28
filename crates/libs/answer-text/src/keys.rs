// SPDX-License-Identifier: Apache-2.0
//! Names and queries as they are compared. Two names with the same key are one name to the module: they differ only in
//! case, accents, the way a character is written, or what stands between the words.

use ever_pinler_text_rules::words::words;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// The key of a company name: its words in small letters without accents, one space between them.
pub fn name_key(name: &str) -> String {
    let unmarked: String = name
        .nfkd()
        .filter(|character| !is_combining_mark(*character))
        .collect();
    words(&unmarked)
}

/// The key of a search an engine ran: the same rule as for names, so the same search written twice counts once.
pub fn query_key(query: &str) -> String {
    name_key(query)
}

/// Whether a text holds a name as whole words, compared by their keys: `Acme` is in `is ACME good?`, not in `acmes`.
pub fn holds_name(text: &str, name: &str) -> bool {
    let name = name_key(name);
    if name.is_empty() {
        return false;
    }
    let text = format!(" {} ", name_key(text));
    text.contains(&format!(" {name} "))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each line: a name as a person may write it, and its key.
    const NAME_KEYS: [(&str, &str); 14] = [
        ("Acme Booking", "acme booking"),
        ("  ACME   booking ", "acme booking"),
        ("Acme-Booking", "acme booking"),
        ("acme.booking", "acme booking"),
        ("Crème Brûlée Café", "creme brulee cafe"),
        ("Cre\u{300}me", "creme"),
        ("ＡＣＭＥ", "acme"),
        ("Ærø Salon", "ærø salon"),
        ("Straße", "straße"),
        ("Birch & Co.", "birch co"),
        ("Cedar 2026", "cedar 2026"),
        ("Ünïcödé", "unicode"),
        ("Café", "cafe"),
        ("", ""),
    ];

    #[test]
    fn a_name_has_the_key_of_its_words_without_accents() {
        for (name, key) in NAME_KEYS {
            assert_eq!(name_key(name), key, "{name:?}");
        }
    }

    #[test]
    fn a_name_is_held_only_as_whole_words() {
        assert!(holds_name("Is ACME Booking any good?", "acme booking"));
        assert!(holds_name("Crème brûlée café near me", "Creme Brulee"));
        assert!(!holds_name("acmes and booking", "acme"));
        assert!(!holds_name("anything", "&&"));
    }

    #[test]
    fn a_search_is_keyed_as_a_name() {
        assert_eq!(
            query_key("Best SALON booking-app?"),
            "best salon booking app"
        );
    }
}
