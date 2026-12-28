// SPDX-License-Identifier: Apache-2.0
//! A line that says something else now.

/// A line that says something else now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Changed<'a> {
    /// What it said.
    pub from: &'a str,
    /// What it says.
    pub to: &'a str,
}

/// What stands beside a number and belongs to it.
const UNITS: [&str; 16] = [
    "\u{20ac}", "$", "\u{a3}", "\u{a5}", "%", "EUR", "USD", "GBP", "CHF", "CAD", "AUD", "SEK",
    "NOK", "DKK", "PLN", "JPY",
];

impl<'a> Changed<'a> {
    /// The price that was and the price that is, when nothing else of the line changed.
    #[must_use]
    pub fn price(&self) -> Option<(&'a str, &'a str)> {
        let (from, to) = self.words();
        (is_price(from) && is_price(to)).then_some((from, to))
    }

    /// The words that are others now, such as `49 €` and `59 €`. What both lines begin and end with is left out, apart
    /// from the unit of a number. One of the two is empty when words were only added or taken away.
    #[must_use]
    pub fn words(&self) -> (&'a str, &'a str) {
        let from = Words::of(self.from);
        let to = Words::of(self.to);
        let shorter = from.places.len().min(to.places.len());
        let mut start = (0..shorter)
            .take_while(|place| from.get(*place) == to.get(*place))
            .count();
        let mut end = (0..shorter - start)
            .take_while(|place| from.at_end(*place) == to.at_end(*place))
            .count();
        let is_number = |words: &Words<'a>| {
            let words = words.between(start, end);
            !words.is_empty()
                && words
                    .chars()
                    .all(|sign| sign.is_numeric() || ".,'\u{2019}\u{a0}".contains(sign))
        };
        if is_number(&from) && is_number(&to) {
            if end > 0 && UNITS.contains(&from.at_end(end - 1)) {
                end -= 1;
            } else if start > 0 && UNITS.contains(&from.get(start - 1)) {
                start -= 1;
            }
        }
        (from.between(start, end), to.between(start, end))
    }
}

/// Whether this is one number with the sign or the short name of a currency beside it, such as `49 €` or `$1,200`.
fn is_price(text: &str) -> bool {
    let is_amount = |sign: char| sign.is_ascii_digit() || ".,'\u{2019}".contains(sign);
    let from = text.find(|sign: char| sign.is_ascii_digit());
    let Some(from) = from else {
        return false;
    };
    let to = text[from..].find(|sign| !is_amount(sign));
    let to = from + to.unwrap_or(text.len() - from);
    let currency = |side: &str| side != "%" && UNITS.contains(&side);
    let before = text[..from].trim();
    // `$49/mo` and `49 €/month` have the time behind a stroke.
    let after = text[to..].split('/').next().unwrap_or_default().trim();
    (currency(before) && after.is_empty()) || (before.is_empty() && currency(after))
}

struct Words<'a> {
    line: &'a str,
    /// Where each word begins and ends.
    places: Vec<(usize, usize)>,
}

impl<'a> Words<'a> {
    fn of(line: &'a str) -> Self {
        let start = line.as_ptr() as usize;
        let places = line.split_whitespace().map(|word| {
            let from = word.as_ptr() as usize - start;
            (from, from + word.len())
        });
        Self {
            line,
            places: places.collect(),
        }
    }

    fn get(&self, place: usize) -> &'a str {
        let place = self.places.get(place);
        place.map_or("", |(from, to)| &self.line[*from..*to])
    }

    fn at_end(&self, place: usize) -> &'a str {
        let place = self.places.len().checked_sub(place + 1);
        place.map_or("", |place| self.get(place))
    }

    /// The words from `start` on, without the last ones.
    fn between(&self, start: usize, end: usize) -> &'a str {
        let last = self.places.len() - end;
        if start >= last {
            return "";
        }
        &self.line[self.places[start].0..self.places[last - 1].1]
    }
}
