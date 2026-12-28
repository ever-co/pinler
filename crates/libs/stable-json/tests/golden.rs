// SPDX-License-Identifier: Apache-2.0
//! The canonical form is the one the old functions wrote, digit by digit.

use ever_pinler_golden_cases::{GoldenError, cases, check};
use ever_pinler_stable_json::{canonical, sha256};
use serde_json::{Value, json};

#[test]
fn writes_and_hashes_what_the_old_functions_did() -> Result<(), GoldenError> {
    check(cases!("stable-json/canonical"), |(text,): (String,)| {
        let value: Value = serde_json::from_str(&text).unwrap();
        json!({ "text": canonical(&value), "sha256": sha256(&value) })
    })
}

#[test]
fn a_canonical_text_is_its_own_canonical_form() -> Result<(), GoldenError> {
    check(cases!("stable-json/canonical"), |(text,): (String,)| {
        let value: Value = serde_json::from_str(&text).unwrap();
        let again: Value = serde_json::from_str(&canonical(&value)).unwrap();
        json!({ "text": canonical(&again), "sha256": sha256(&again) })
    })
}
