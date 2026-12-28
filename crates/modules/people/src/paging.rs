// SPDX-License-Identifier: Apache-2.0
//! A sorted list, a page at a time, and the words it is searched for.

use ever_pinler_audience_rule::compared;
use sea_orm::Condition;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{ExprTrait as _, LikeExpr};
use time::OffsetDateTime;

/// How many words of a search count. More than these narrow nothing down.
const MOST_WORDS: usize = 10;

/// Where something stands in a sorted list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Stands {
    Text(String),
    Moment(OffsetDateTime),
}

/// The last one of a page. The next page starts behind it, also when it changed or went away since. What has nothing there
/// comes last, whichever way the list goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Place {
    pub(crate) id: Uuid,
    pub(crate) stands: Option<Stands>,
}

impl Place {
    /// The place as a text. It can hold a name, so it goes into the body of a request and never into an address.
    pub(crate) fn text(&self) -> String {
        match &self.stands {
            None => self.id.to_string(),
            Some(Stands::Text(text)) => format!("{}.{text}", self.id),
            Some(Stands::Moment(at)) => {
                format!("{}.{}", self.id, at.unix_timestamp_nanos() / 1_000)
            }
        }
    }

    /// The place a text names in a list that is sorted by moments or by texts, or nothing when it names none.
    pub(crate) fn read(by_moments: bool, text: &str) -> Option<Self> {
        let (id, stands) = match text.split_once('.') {
            Some((id, stands)) => (id, Some(stands)),
            None => (text, None),
        };
        let stands = match stands {
            None => None,
            Some(text) if by_moments => {
                let micros: i64 = text.parse().ok()?;
                let nanos = i128::from(micros) * 1_000;
                let at = OffsetDateTime::from_unix_timestamp_nanos(nanos).ok()?;
                Some(Stands::Moment(at))
            }
            Some(text) => Some(Stands::Text(text.to_owned())),
        };
        let id = Uuid::try_parse(id).ok()?;
        Some(Self { id, stands })
    }

    /// Everything behind this place, in a list sorted by the first and then by the id. `here` is what stands at this place,
    /// the way the database compares it.
    pub(crate) fn onward(
        &self,
        by: &Expr,
        id: impl ColumnTrait,
        here: impl Fn(&Stands) -> Expr,
        downward: bool,
    ) -> Condition {
        let later = id.gt(self.id);
        let Some(stands) = &self.stands else {
            return Condition::all().add(by.clone().is_null()).add(later);
        };
        let here = here(stands);
        let is_behind = if downward {
            by.clone().lt(here.clone())
        } else {
            by.clone().gt(here.clone())
        };
        let beside = Condition::all().add(by.clone().eq(here)).add(later);
        Condition::any()
            .add(is_behind)
            .add(beside)
            .add(by.clone().is_null())
    }
}

/// A text in which the signs of a pattern mean themselves.
fn literal(text: &str) -> String {
    let mut literal = String::with_capacity(text.len());
    for letter in text.chars() {
        if matches!(letter, '%' | '_' | '!') {
            literal.push('!');
        }
        literal.push(letter);
    }
    literal
}

/// Whether every word of a search is somewhere in this column, however it is written.
pub(crate) fn holds_each_word(column: impl ColumnTrait, search: &str) -> Condition {
    let search = compared(search);
    let words = search.split_whitespace().take(MOST_WORDS);
    words.fold(Condition::all(), |all, word| {
        let pattern = LikeExpr::new(format!("%{}%", literal(word))).escape('!');
        all.add(Expr::col(column).like(pattern))
    })
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    #[test]
    fn a_place_is_read_back_as_it_was_written() {
        let id = Uuid::from_u128(7);
        let at = datetime!(2026-12-01 09:00:00.123456 UTC);
        for (by_moments, stands) in [
            (false, Some(Stands::Text("j. berg".to_owned()))),
            (false, Some(Stands::Text(String::new()))),
            (true, Some(Stands::Moment(at))),
            (true, None),
        ] {
            let place = Place { id, stands };
            assert_eq!(Place::read(by_moments, &place.text()), Some(place));
        }
        for text in ["", "mia", "7", "7.7", &format!("{id}.yesterday")] {
            assert_eq!(Place::read(true, text), None, "{text:?}");
        }
    }

    #[test]
    fn the_signs_of_a_pattern_mean_themselves() {
        assert_eq!(literal("50%_off!"), "50!%!_off!!");
    }
}
