// SPDX-License-Identifier: Apache-2.0
//! Places in a text. Suppliers and the readers of a result count UTF-16 units, or characters, and this language counts
//! bytes.

use std::ops::Range;

/// One mark for this many characters keeps every count short without holding the place of each character.
const STEP: usize = 256;

/// A text whose places are counted in more than one way.
#[derive(Debug)]
pub(crate) struct Places<'a> {
    text: &'a str,
    /// Every [`STEP`] characters: the place in bytes and in UTF-16 units.
    marks: Vec<(usize, usize)>,
}

impl<'a> Places<'a> {
    pub(crate) fn new(text: &'a str) -> Self {
        let mut marks = Vec::new();
        let mut units = 0;
        for (number, (byte, character)) in text.char_indices().enumerate() {
            if number.is_multiple_of(STEP) {
                marks.push((byte, units));
            }
            units += character.len_utf16();
        }
        Self { text, marks }
    }

    pub(crate) const fn text(&self) -> &'a str {
        self.text
    }

    /// The place in UTF-16 units of a place in bytes.
    pub(crate) fn units(&self, byte: usize) -> usize {
        let before = self.marks.partition_point(|(mark, _)| *mark <= byte);
        let (start, units) = self.mark_before(before);
        let between = self.text.get(start..byte).unwrap_or_default();
        units + between.encode_utf16().count()
    }

    /// The place in bytes of a place in UTF-16 units. There is none inside a character and none behind the end.
    pub(crate) fn byte(&self, units: usize) -> Option<usize> {
        let before = self.marks.partition_point(|(_, mark)| *mark <= units);
        let (start, mut counted) = self.mark_before(before);
        for (byte, character) in self.text.get(start..)?.char_indices() {
            if counted >= units {
                return (counted == units).then_some(start + byte);
            }
            counted += character.len_utf16();
        }
        (counted == units).then_some(self.text.len())
    }

    /// The place in bytes of a place in characters, the end of the text included.
    pub(crate) fn byte_of_character(&self, number: usize) -> Option<usize> {
        let last = self.marks.len().saturating_sub(1);
        let step = last.min(number / STEP);
        let (byte, _) = self.marks.get(step).copied().unwrap_or_default();
        let rest = self.text.get(byte..)?;
        let ends = std::iter::once(rest.len());
        let starts = rest.char_indices().map(|(start, _)| start);
        let place = starts.chain(ends).nth(number - step * STEP);
        place.map(|place| byte + place)
    }

    /// A range of bytes, or nothing when it holds no more than spaces.
    pub(crate) fn span(&self, start: Option<usize>, end: Option<usize>) -> Option<Range<usize>> {
        let span = start?..end?;
        let said = self.text.get(span.clone())?;
        let is_blank = ever_pinler_text_rules::characters::trim(said).is_empty();
        (!is_blank).then_some(span)
    }

    fn mark_before(&self, count: usize) -> (usize, usize) {
        let place = count.checked_sub(1);
        place
            .and_then(|place| self.marks.get(place))
            .copied()
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_place_is_found_both_ways() {
        let text = "a\u{1f600}\u{e9}\u{4e00}".repeat(300);
        let places = Places::new(&text);
        let mut units = 0;
        for (number, (byte, character)) in text.char_indices().enumerate() {
            assert_eq!(places.units(byte), units);
            assert_eq!(places.byte(units), Some(byte));
            assert_eq!(places.byte_of_character(number), Some(byte));
            if character.len_utf16() == 2 {
                assert_eq!(places.byte(units + 1), None);
            }
            units += character.len_utf16();
        }
        assert_eq!(places.byte(units), Some(text.len()));
        assert_eq!(places.byte(units + 1), None);
        assert_eq!(places.byte_of_character(1200), Some(text.len()));
        assert_eq!(places.byte_of_character(1201), None);
        assert_eq!(places.units(text.len()), units);
    }

    #[test]
    fn a_text_whose_characters_fill_the_last_step_has_its_end() {
        let text = "a".repeat(STEP);
        let places = Places::new(&text);
        assert_eq!(places.byte_of_character(STEP), Some(STEP));
        assert_eq!(places.byte_of_character(STEP + 1), None);
        assert_eq!(places.byte_of_character(4 * STEP), None);
        assert_eq!(places.byte(STEP), Some(STEP));
        assert_eq!(Places::new("").byte_of_character(0), Some(0));
    }

    #[test]
    fn a_span_says_something() {
        let places = Places::new("ab  cd");
        assert_eq!(places.span(Some(0), Some(2)), Some(0..2));
        assert_eq!(places.span(Some(2), Some(4)), None);
        assert_eq!(places.span(Some(2), Some(2)), None);
        assert_eq!(places.span(Some(4), Some(2)), None);
        assert_eq!(places.span(None, Some(2)), None);
    }
}
