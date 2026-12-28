// SPDX-License-Identifier: Apache-2.0
//! Persons out of a text that somebody wrote in public: who it is about is nobody's business here.
//!
//! What a rule can find goes: addresses, numbers of phones, handles, links to profiles, streets with a number, and names
//! that stand behind a title, a greeting or a signature or that begin with a known first name, in English, German and
//! Spanish. A rare name in the middle of a sentence can stay, so this is a second net: who wrote a text is a field of
//! its source, and such fields are never kept.

mod contacts;
mod names;

/// What stands in the place of a person.
const GONE: char = '\u{2026}';

/// The text with `…` in the place of each name, address, handle and number of a phone. `known` are names that the source
/// told beside the text, such as its author's. They go wherever they stand.
///
/// ```
/// use ever_pinler_text_rules::persons::without_persons;
///
/// let post = "The door sticks. Ask Emma Clarke, emma@example.com or 555-0187. Thanks, breadhead";
/// assert_eq!(
///     without_persons(post, &["breadhead"]),
///     "The door sticks. Ask …, … or …. Thanks, …",
/// );
/// ```
#[must_use]
pub fn without_persons(text: &str, known: &[&str]) -> String {
    let mut cuts = contacts::find(text);
    cuts.extend(names::find(text, known));
    cuts.sort_unstable_by_key(|cut| (cut.start, cut.end));

    let mut left = String::with_capacity(text.len());
    let mut at = 0;
    for cut in cuts {
        if cut.start >= at {
            left.push_str(&text[at..cut.start]);
            left.push(GONE);
        }
        at = at.max(cut.end);
    }
    left.push_str(&text[at..]);
    left
}
