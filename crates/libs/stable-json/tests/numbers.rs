// SPDX-License-Identifier: Apache-2.0
//! A number on its own is written as it is inside of a canonical text.

use ever_pinler_stable_json::{number, number_text};
use serde_json::Value;

#[test]
fn a_number_is_written_as_the_canonical_text_writes_it() {
    let numbers = [(12.0, "12"), (-0.5, "-0.5"), (1e21, "1e+21"), (0.1, "0.1")];
    for (value, written) in numbers {
        assert_eq!(number_text(value), written);
    }
}

#[test]
fn a_whole_number_is_a_whole_json_number() {
    assert_eq!(number(12.0).to_string(), "12");
    assert_eq!(number(2.5).to_string(), "2.5");
    assert_eq!(number(f64::NAN), Value::Null);
}
