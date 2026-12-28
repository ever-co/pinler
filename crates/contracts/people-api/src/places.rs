// SPDX-License-Identifier: Apache-2.0
//! Places in a sentence, such as `{value}`, and what goes into them.

/// The names of the places in a text, or nothing when a bracket has no other one.
pub(crate) fn places_of(text: &str) -> Option<Vec<&str>> {
    let mut places = Vec::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('{') {
        let (place, behind) = after.split_once('}')?;
        if before.contains('}') || place.contains('{') {
            return None;
        }
        places.push(place);
        rest = behind;
    }
    (!rest.contains('}')).then_some(places)
}

/// The text with every place filled in one go, so that a title that looks like a place stays a title. A place nobody knows
/// stays as it stands.
pub(crate) fn filled(text: &str, what: impl Fn(&str) -> Option<String>) -> String {
    let mut words = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('{') {
        let Some((place, behind)) = after.split_once('}') else {
            break;
        };
        words.push_str(before);
        words.push_str(&what(place).unwrap_or_else(|| format!("{{{place}}}")));
        rest = behind;
    }
    words.push_str(rest);
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_names_its_places_or_has_a_bracket_too_few() {
        let table = [
            ("", Some(vec![])),
            ("no place", Some(vec![])),
            ("who are {value} to {about}", Some(vec!["value", "about"])),
            ("{value}{value}", Some(vec!["value", "value"])),
            ("with {value", None),
            ("with value}", None),
            ("} with {value}", None),
            ("with {{value}}", None),
        ];
        for (text, places) in table {
            assert_eq!(places_of(text), places, "{text}");
        }
    }

    #[test]
    fn what_goes_into_a_place_is_never_read_as_a_place() {
        let what = |place: &str| match place {
            "value" => Some("{about}".to_owned()),
            "about" => Some("Spring".to_owned()),
            _ => None,
        };
        let words = filled("{value} for {about} at {time}, {", what);
        assert_eq!(words, "{about} for Spring at {time}, {");
    }
}
