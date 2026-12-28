// SPDX-License-Identifier: Apache-2.0
//! The figures a pitch claims: shares, amounts of money and large numbers.

use std::sync::LazyLock;

use ever_pinler_text_rules::passages::says_number;
use regex::Regex;

use crate::domain::text::{first_match, matches, pattern};

const NUMBER: &str = r"\d+(?:[.,]\d+)?";

static FIGURE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    let large = "(?:percent|thousand|million|billion)";
    pattern(&format!(
        r"{NUMBER}\s?%|[$€£¥]\s?{NUMBER}|\b{NUMBER}\s?{large}\b"
    ))
});
static VALUE: LazyLock<Option<Regex>> = LazyLock::new(|| pattern(NUMBER));

/// The first figure of a text whose number `known` does not say.
pub(crate) fn unsupported_figure<'t>(text: &'t str, known: &str) -> Option<&'t str> {
    let figures = matches(FIGURE.as_ref(), text);
    figures.into_iter().find(|figure| {
        let value = first_match(VALUE.as_ref(), figure);
        value.is_some_and(|value| !says_number(known, value))
    })
}
