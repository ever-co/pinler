// SPDX-License-Identifier: Apache-2.0
//! The last part of the address of an article, for a headline in any script.

use std::fmt::Write as _;

use deunicode::deunicode;
use ever_pinler_text_rules::words::{slug, text_key};
use sha2::{Digest as _, Sha256};

/// How many bytes of the hash of a headline stand in a slug that has no letters of its own.
const HASHED: usize = 4;

/// The slug of a headline that has words. Latin letters and digits stay as they always were. Only a headline that leaves
/// nothing this way is written in Latin letters first, and one that still gives nothing is named by its hash.
pub(crate) fn slug_for(headline: &str) -> String {
    let own = slug(headline);
    if !own.is_empty() {
        return own;
    }
    let in_latin_letters = slug(&deunicode(headline));
    if !in_latin_letters.is_empty() {
        return in_latin_letters;
    }
    let hash = Sha256::digest(text_key(headline));
    let mut named = "article-".to_owned();
    for byte in hash.iter().take(HASHED) {
        let _ = write!(named, "{byte:02x}");
    }
    named
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gate::is_slug;

    #[test]
    fn latin_letters_and_digits_stay_as_they_were() {
        for (headline, slug) in [
            (
                "How to cut no-shows at a salon",
                "how-to-cut-no-shows-at-a-salon",
            ),
            ("Crème brûlée & café", "creme-brulee-cafe"),
            ("2026 год", "2026"),
        ] {
            assert_eq!(slug_for(headline), slug);
        }
    }

    #[test]
    fn a_headline_in_another_script_gets_a_slug_people_can_read() {
        for (headline, slug) in [
            ("Как выбрать кофемашину", "kak-vybrat-kofemashinu"),
            ("Πώς να διαλέξετε καφέ", "pos-na-dialexete-kaphe"),
            ("北京咖啡", "bei-jing-ka-pei"),
            ("커피 추천", "keopi-cuceon"),
        ] {
            assert_eq!(slug_for(headline), slug);
        }
        for headline in ["كيف تختار القهوة", "איך לבחור קפה", "コーヒーの選び方"]
        {
            let slug = slug_for(headline);
            assert!(is_slug(&slug), "{headline}: {slug}");
            assert!(!slug.starts_with("article-"), "{headline}: {slug}");
        }
    }

    #[test]
    fn a_headline_without_latin_form_is_named_by_its_words() {
        // Rare characters the table does not know.
        let slug = slug_for("𫝀𫝁");
        assert!(is_slug(&slug) && slug.len() == 16, "{slug}");
        assert_eq!(slug, slug_for("𫝀𫝁!"), "only its words count");
    }
}
