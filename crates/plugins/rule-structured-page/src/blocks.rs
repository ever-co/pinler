// SPDX-License-Identifier: Apache-2.0
//! The JSON-LD blocks of a page.

use ever_pinler_page_reader::html::{ElementRef, Tree, attribute, own_text};
use ever_pinler_text_rules::characters::trim;
use ever_pinler_text_rules::json::with_whole_characters;
use serde::de::IgnoredAny;
use serde_json::Value;

/// The most values a block may hold to be read. In memory a short value takes a hundred times its place in the page.
const VALUES: usize = 10_000;

/// One block.
pub(crate) enum Block {
    /// What it holds.
    Data(Value),
    /// It is JSON, but nested deeper than any reader follows.
    TooDeep,
    /// It holds too many values to be read.
    TooLarge,
    /// It is no JSON.
    Broken,
    /// It stands in a file of its own, which nobody reads.
    Elsewhere,
}

/// The scripts that are blocks, in the order of the page.
pub(crate) fn scripts(tree: &Tree) -> impl Iterator<Item = ElementRef<'_>> {
    let scripts = tree.named(&["script"]);
    scripts.filter(|script| {
        let kind = attribute(script.value(), "type");
        let kind = kind.split(';').next().unwrap_or_default();
        trim(kind).to_lowercase() == "application/ld+json"
    })
}

/// What a script holds.
pub(crate) fn read(script: ElementRef<'_>) -> Block {
    if script.attr("src").is_some() {
        return Block::Elsewhere;
    }
    let text = own_text(script);
    if values_in(&text) > VALUES {
        return Block::TooLarge;
    }
    let text = with_whole_characters(&text);
    match serde_json::from_str(&text) {
        Ok(data) => Block::Data(data),
        Err(_) if serde_json::from_str::<IgnoredAny>(&text).is_ok() => Block::TooDeep,
        Err(_) => Block::Broken,
    }
}

/// How many values a text of JSON holds at most: each one but the first stands behind a comma or in a bracket.
fn values_in(json: &str) -> usize {
    let mut values = 1;
    let mut is_text = false;
    let mut is_escaped = false;
    for sign in json.bytes() {
        match sign {
            _ if is_escaped => is_escaped = false,
            b'\\' => is_escaped = is_text,
            b'"' => is_text = !is_text,
            b',' | b'[' | b'{' if !is_text => values += 1,
            _ => {}
        }
    }
    values
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_counts_the_values_and_not_the_signs_inside_texts() {
        assert_eq!(values_in("7"), 1);
        assert_eq!(values_in(r#"{"a":[1,2,3],"b":{}}"#), 7);
        assert_eq!(values_in(r#"["one, [two], \"three, {four}\\", 5]"#), 3);
    }
}
