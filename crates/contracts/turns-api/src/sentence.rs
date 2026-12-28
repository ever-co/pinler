// SPDX-License-Identifier: Apache-2.0
//! A sentence with places, such as `{name} asks: {question}`, and the values that stand in them.

use std::collections::{BTreeMap, BTreeSet};

/// How many places a sentence has at most.
pub const MAX_VALUES: usize = 4;

/// The longest value, in characters.
pub const VALUE_LENGTH: usize = 120;

/// A piece of a sentence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Piece<'a> {
    Text(&'a str),
    Place(&'a str),
}

/// The pieces in their order, or what is wrong with the sentence.
fn pieces(sentence: &str) -> Result<Vec<Piece<'_>>, String> {
    let mut pieces = Vec::new();
    let mut rest = sentence;
    while let Some((text, after)) = rest.split_once('{') {
        let Some((place, after)) = after.split_once('}') else {
            return Err("has a place that never ends".to_owned());
        };
        if !is_place(place) {
            return Err(format!("has a place without a plain name: {{{place}}}"));
        }
        pieces.push(Piece::Text(text));
        pieces.push(Piece::Place(place));
        rest = after;
    }
    pieces.push(Piece::Text(rest));
    let ends_nothing = |piece: &Piece<'_>| matches!(piece, Piece::Text(text) if text.contains('}'));
    if pieces.iter().any(ends_nothing) {
        return Err("ends a place that never began".to_owned());
    }
    Ok(pieces)
}

fn is_place(name: &str) -> bool {
    let is_letter = |byte: u8| byte.is_ascii_lowercase() || byte == b'_';
    !name.is_empty() && name.bytes().all(is_letter)
}

/// The names of the places, each once.
pub(crate) fn places(sentence: &str) -> Result<BTreeSet<&str>, String> {
    let named = pieces(sentence)?
        .into_iter()
        .filter_map(|piece| match piece {
            Piece::Place(name) => Some(name),
            Piece::Text(_) => None,
        });
    Ok(named.collect())
}

/// The sentence with its values. A value is put in as it is, so braces in one are no place. A place without a value
/// stays empty.
#[cfg_attr(
    not(any(test, feature = "testing")),
    expect(
        dead_code,
        reason = "only the fake fills a sentence here; the module has its own"
    )
)]
pub(crate) fn filled(sentence: &str, values: &BTreeMap<String, String>) -> String {
    let Ok(pieces) = pieces(sentence) else {
        return sentence.to_owned();
    };
    let texts = pieces.into_iter().map(|piece| match piece {
        Piece::Text(text) => text,
        Piece::Place(name) => values.get(name).map_or("", String::as_str),
    });
    texts.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        let owned = pairs
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()));
        owned.collect()
    }

    #[test]
    fn a_value_is_put_in_as_it_is() {
        let values = values(&[("name", "{question}"), ("question", "How much?")]);
        let sentence = "{name} asks: {question}";
        assert_eq!(filled(sentence, &values), "{question} asks: How much?");
        assert_eq!(filled("{name}{name}!", &values), "{question}{question}!");
        assert_eq!(filled("Nothing to fill", &values), "Nothing to fill");
        assert_eq!(filled("{other} waits", &values), " waits");
    }

    #[test]
    fn the_places_of_a_sentence_are_found_once_each() {
        let found = places("{name} asks {name}: {what_for}").expect("a sentence");
        assert_eq!(found.into_iter().collect::<Vec<_>>(), ["name", "what_for"]);
        for wrong in [
            "{name asks",
            "name} asks",
            "{Name} asks",
            "{} asks",
            "{a{b}} asks",
        ] {
            assert!(places(wrong).is_err(), "{wrong}");
        }
    }
}
