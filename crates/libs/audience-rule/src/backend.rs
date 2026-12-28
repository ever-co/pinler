// SPDX-License-Identifier: Apache-2.0
//! What answers a rule: people in memory here, a query in the module `people`.
//!
//! The library puts the groups together once. A backend answers one condition at a time, and says how it joins answers. So
//! the two sides can only differ in the 16 single tests, and the file of cases asks both of them the same.

use ever_pinler_core::id::ContactId;
use time::{Date, Duration, OffsetDateTime, UtcOffset};
use unicode_normalization::UnicodeNormalization;

use crate::checked::Asked;
use crate::own::{AnsweredRule, Node};

/// Something that answers the conditions of a rule.
///
/// A value that is not known fails every test but "is not known", and [`not`](Backend::not) turns that no into a yes. A
/// third answer, such as the `NULL` of a database, must not come out of [`ask`](Backend::ask).
pub trait Backend {
    /// What it answers with: yes or no, or a piece of a query.
    type Part;

    /// Answers one condition. When a field has several values, one of them is enough. For "is none of" and "not in the last
    /// days" there has to be a value, and none of them may be named or lie in that time.
    ///
    /// A field that a module answers for itself never comes here.
    fn ask(&self, asked: &Asked<'_>) -> Self::Part;

    /// Whether one of these is somebody, by any id they have or had. The ids are in order, each once. A module that answers
    /// for a field of its own named them, and it may name people who are not in the project any more.
    fn held(&self, ids: &[ContactId]) -> Self::Part;

    /// Every one of these holds. There is at least one.
    fn all(&self, parts: Vec<Self::Part>) -> Self::Part;

    /// At least one of these holds. There is at least one.
    fn any(&self, parts: Vec<Self::Part>) -> Self::Part;

    /// This does not hold.
    fn not(&self, part: Self::Part) -> Self::Part;
}

impl AnsweredRule<'_> {
    /// What a backend makes of the whole rule.
    pub fn ask<B: Backend>(&self, backend: &B) -> B::Part {
        answer(&self.whole, backend)
    }
}

pub(crate) fn answer<B: Backend>(node: &Node<'_>, backend: &B) -> B::Part {
    match node {
        Node::All(parts) => backend.all(answers(parts, backend)),
        Node::Any(parts) => backend.any(answers(parts, backend)),
        Node::Not(part) => backend.not(answer(part, backend)),
        Node::Ask(asked) => backend.ask(asked),
        Node::Held(ids) => backend.held(ids),
    }
}

fn answers<B: Backend>(parts: &[Node<'_>], backend: &B) -> Vec<B::Part> {
    parts.iter().map(|part| answer(part, backend)).collect()
}

/// The form in which texts are compared: one way to write each character, lower case, one space between words. Whoever
/// stores a text a rule can ask stores this form beside it, so that a database never folds a letter itself.
#[must_use]
pub fn compared(text: &str) -> String {
    compared_part(text).trim().to_owned()
}

/// The same form for what a text contains or starts with. A space at either end counts, so that " AG" is not found in
/// "Magazin". A stored text has none there.
#[must_use]
pub fn compared_part(text: &str) -> String {
    let one_way: String = text.nfkc().collect();
    // A small letter can go together with its accent where the capital one could not. The sigma at the end of a word is
    // the same letter as the one within.
    let small = one_way.to_lowercase().replace('ς', "σ");
    let small: String = small.nfkc().collect();
    let mut form = String::with_capacity(small.len());
    for letter in small.chars() {
        let letter = if letter.is_whitespace() { ' ' } else { letter };
        if letter != ' ' || !form.ends_with(' ') {
            form.push(letter);
        }
    }
    form
}

/// The first and the last day of "in the last so many days". A day is 24 hours, and a moment counts by its day in UTC.
#[must_use]
pub fn last_days(now: OffsetDateTime, days: u32) -> (Date, Date) {
    let now = now.to_offset(UtcOffset::UTC);
    let first = now.checked_sub(Duration::days(i64::from(days)));
    (first.map_or(Date::MIN, OffsetDateTime::date), now.date())
}

#[cfg(test)]
mod tests {
    use time::macros::{date, datetime};

    use super::*;

    #[test]
    fn texts_are_alike_that_a_person_reads_alike() {
        for text in [
            "Café Morgenrot",
            "Cafe\u{301} Morgenrot",
            " CAFÉ\u{a0} morgenrot ",
        ] {
            assert_eq!(compared(text), "café morgenrot", "{text:?}");
        }
        assert_ne!(compared("Cafe Morgenrot"), "café morgenrot");
        assert_eq!(compared("H\u{331}anna"), "\u{1e96}anna");
        assert_eq!(compared("J\u{30c}akob"), "\u{1f0}akob");
        assert_eq!(compared("ΝΑΥΣ"), compared("ναυς"));
    }

    #[test]
    fn a_form_is_its_own_form() {
        for letter in '\0'..='\u{2ffff}' {
            let once = compared(&letter.to_string());
            assert_eq!(compared(&once), once, "{letter:?}");
        }
        for text in ["İstanbul", "Straße", "ﬁne", "Ⅳ", "H\u{331}", "J\u{30c}"] {
            let once = compared_part(text);
            assert_eq!(compared_part(&once), once, "{text:?}");
        }
    }

    #[test]
    fn a_space_at_the_end_of_a_part_counts_once() {
        assert_eq!(compared_part(" \u{a0}AG"), " ag");
        assert_eq!(compared_part("Mar\t "), "mar ");
        assert_eq!(compared_part("Mar  y\nSol"), "mar y sol");
        assert!(compared("Segel AG").contains(&compared_part(" AG")));
        assert!(!compared("Magazin Verlag").contains(&compared_part(" AG")));
        assert!(compared("ΝΑΥΣΙΣ").contains(&compared_part("ΝΑΥΣ")));
    }

    #[test]
    fn a_day_is_24_hours_wherever_somebody_asks_from() {
        let now = datetime!(2026-12-01 09:00 UTC);
        let week = (date!(2026 - 11 - 24), date!(2026 - 12 - 01));
        assert_eq!(last_days(now, 7), week);
        let late = datetime!(2026-12-01 23:30 -02:00);
        let day = (date!(2026 - 12 - 01), date!(2026 - 12 - 02));
        assert_eq!(last_days(late, 1), day);
    }
}
