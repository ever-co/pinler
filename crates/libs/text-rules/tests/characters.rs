// SPDX-License-Identifier: Apache-2.0
//! Every character the old server knew is of the same class here and changes the same way.
//!
//! It knew Unicode 17. The tables of this crate are newer and know more characters, which is the only difference.

use ever_pinler_golden_cases::{GoldenError, cases, check};
use ever_pinler_text_rules::characters::{is_letter, is_letter_or_number, is_space};
use serde_json::json;
use sha2::{Digest, Sha256};
use unicode_normalization::UnicodeNormalization;

fn ranges_of(characters: &[char], belongs: impl Fn(char) -> bool) -> Vec<[u32; 2]> {
    let mut ranges: Vec<[u32; 2]> = Vec::new();
    for code in characters
        .iter()
        .filter(|one| belongs(**one))
        .map(|one| u32::from(*one))
    {
        match ranges.last_mut() {
            Some(last) if last[1] + 1 == code => last[1] = code,
            _ => ranges.push([code, code]),
        }
    }
    ranges
}

fn hash_of(characters: &[char], change: impl Fn(char) -> String) -> String {
    let changed: Vec<String> = characters
        .iter()
        .map(|one| format!(" {} ", change(*one)))
        .collect();
    let digest = Sha256::digest(changed.concat().as_bytes());
    let bytes: Vec<String> = digest
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect();
    bytes.concat()
}

#[test]
fn every_character_is_taken_for_the_same() -> Result<(), GoldenError> {
    check(
        cases!("text-rules/characters"),
        |(known,): (Vec<[u32; 2]>,)| {
            let codes = known.iter().flat_map(|[first, last]| *first..=*last);
            let characters: Vec<char> = codes.filter_map(char::from_u32).collect();
            json!({
                "letters": ranges_of(&characters, is_letter),
                "numbers": ranges_of(&characters, |one| is_letter_or_number(one) && !is_letter(one)),
                "spaces": ranges_of(&characters, is_space),
                "lower": hash_of(&characters, |one| one.to_string().to_lowercase()),
                "nfkc": hash_of(&characters, |one| one.to_string().nfkc().collect()),
                "nfkd": hash_of(&characters, |one| one.to_string().nfkd().collect()),
            })
        },
    )
}
