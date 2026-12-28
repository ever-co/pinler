// SPDX-License-Identifier: Apache-2.0
//! Where the name of somebody still stands after they are gone: in the name or the site of a company, or in a note.

use std::collections::{BTreeMap, BTreeSet};

use crate::companies::words::{LEGAL_FORMS, labels, words};

/// Whether a company has the name of somebody, may only still say who they were, or neither.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Carries {
    Nothing,
    /// Its name holds the one of the person and more, or its site reads like it. Or it has a name that may be the one of the
    /// person: a part of it, one they have in another project, or one of which only the first or the last name is known.
    Part,
    /// Its name is the first and last name of the person, and nothing else but a legal form.
    Whole,
}

/// The names somebody has and had.
#[derive(Debug, Default)]
pub(super) struct Names {
    /// Those they have in one project, first and last name together.
    whole: BTreeSet<(String, String)>,
    /// The only name one project knows.
    only: BTreeSet<String>,
    first: BTreeSet<String>,
    last: BTreeSet<String>,
}

/// How much of the name of somebody a few words are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Is {
    /// Half of it, or without a second first name. Others can have it too.
    Half,
    /// A first and a last name they have or had, one written as a whole in one field, or all that is known of it.
    Full,
    /// The first and the last name they have in one project.
    Whole,
}

/// How much of a name the parts of a site are: apart, joined with hyphens, or written as one word in either order.
fn in_site(
    site: &str,
    name: &[String],
    theirs: &BTreeSet<String>,
    compare: impl Fn(&BTreeSet<String>) -> Carries,
) -> Carries {
    let as_one = name.concat();
    let turned: String = name.iter().rev().map(String::as_str).collect();
    let parts = |label: &str| label.split('-').map(str::to_owned).collect::<Vec<_>>();
    let every = labels(site).flat_map(parts).collect();
    let mut most = compare(&every);
    for label in labels(site) {
        let plain = label.replace('-', "");
        let holds = plain.contains(&as_one) || plain.contains(&turned);
        let is_long = name.len() > 1 || plain == as_one;
        most = most.max(compare(&told_apart(&parts(label), theirs)));
        if holds && is_long {
            most = most.max(Carries::Part);
        }
    }
    most
}

/// The words of a name without its legal form. That stands at the end, after other words, and is no name of the person:
/// Maria Sá is not a company called Maria.
fn told_apart(words: &[String], theirs: &BTreeSet<String>) -> BTreeSet<String> {
    let mut own = words;
    while let [before @ .., last] = own {
        let is_form = LEGAL_FORMS.contains(&last.as_str()) && !theirs.contains(last);
        if before.is_empty() || !is_form {
            break;
        }
        own = before;
    }
    own.iter().cloned().collect()
}

impl Names {
    /// Adds the name somebody has in one project.
    pub(super) fn add(&mut self, first: Option<&str>, last: Option<&str>) {
        self.had(first, last);
        if let (Some(first), Some(last)) = (first, last) {
            self.whole.insert((first.to_owned(), last.to_owned()));
        } else {
            self.only.extend(first.or(last).map(str::to_owned));
        }
    }

    /// Adds a first or a last name they had once.
    pub(super) fn had(&mut self, first: Option<&str>, last: Option<&str>) {
        self.first.extend(first.map(str::to_owned));
        self.last.extend(last.map(str::to_owned));
    }

    /// Every name in words, in both ways to write an umlaut, once more with the first of several first names, and what stands
    /// in one field alone. Each says how much of the name it is, so that nothing goes because of half a name.
    pub(super) fn spelled(&self) -> Spelled {
        let mut names: BTreeMap<Vec<String>, Is> = BTreeMap::new();
        let mut add = |words: Vec<String>, is: Is| {
            if !words.is_empty() {
                let known = names.entry(words).or_insert(is);
                *known = is.max(*known);
            }
        };
        for umlauts in [false, true] {
            let read = |texts: &BTreeSet<String>| -> Vec<Vec<String>> {
                let read = texts.iter().map(|text| words(text, umlauts));
                read.filter(|words| !words.is_empty()).collect()
            };
            for (first, last) in &self.whole {
                let (first, last) = (words(first, umlauts), words(last, umlauts));
                let has_both = !first.is_empty() && !last.is_empty();
                let is = if has_both { Is::Whole } else { Is::Full };
                add([first, last].concat(), is);
            }
            let (first, last) = (read(&self.first), read(&self.last));
            let is_pair = !first.is_empty() && !last.is_empty();
            let halves = self.whole.iter().flat_map(|(first, last)| [first, last]);
            let halves: BTreeSet<Vec<String>> = halves.map(|half| words(half, umlauts)).collect();
            for only in read(&self.only) {
                // More is known elsewhere, so one word is half of it, and so is what another project has as the first name.
                let is_all = !is_pair || (only.len() > 1 && !halves.contains(&only));
                add(only, if is_all { Is::Full } else { Is::Half });
            }
            for first in &first {
                for last in &last {
                    add([first.as_slice(), last].concat(), Is::Full);
                    add([&first[..1], last].concat(), Is::Half);
                }
            }
            for words in first.into_iter().chain(last) {
                if !is_pair || words.len() > 1 {
                    add(words, Is::Half);
                }
            }
        }
        let words = names.keys().flatten().cloned().collect();
        Spelled { names, words }
    }
}

/// The names in words, made once for everything they are looked for in.
#[derive(Debug)]
pub(super) struct Spelled {
    names: BTreeMap<Vec<String>, Is>,
    /// Every word of them.
    words: BTreeSet<String>,
}

impl Spelled {
    /// Whether a company has one of these names, whatever the order of its words, or may still say who it was.
    pub(super) fn in_company(&self, name: Option<&str>, site: Option<&str>) -> Carries {
        let mut most = Carries::Nothing;
        // Rose & Wood are two people.
        let name = name.map(|name| name.replace(['&', '+'], " and "));
        let said = [false, true].map(|umlauts| {
            let words = name.as_deref().map(|name| words(name, umlauts));
            words.map(|words| told_apart(&words, &self.words))
        });
        for (own, is) in &self.names {
            let theirs: BTreeSet<String> = own.iter().cloned().collect();
            // "Maria SA" can be Maria Sá, and it can be a company called Maria.
            let has_form = own.iter().any(|word| LEGAL_FORMS.contains(&word.as_str()));
            let is = if has_form { Is::Half } else { *is };
            let compare = |said: &BTreeSet<String>| {
                let found = if *said == theirs {
                    Carries::Whole
                } else if theirs.is_subset(said) {
                    Carries::Part
                } else {
                    Carries::Nothing
                };
                // One word can be a first name, a place or a trade.
                match found {
                    Carries::Whole if theirs.len() == 1 || is != Is::Whole => Carries::Part,
                    Carries::Part if theirs.len() == 1 => Carries::Nothing,
                    found => found,
                }
            };
            for said in said.iter().flatten() {
                most = most.max(compare(said));
            }
            if let Some(site) = site {
                // Many sites read like a name and are none: `rosewood.example` is no word of a person.
                most = most.max(Carries::Part.min(in_site(site, own, &self.words, compare)));
            }
        }
        most
    }

    /// Whether a text is a full name and nothing else.
    pub(super) fn are(&self, text: &str) -> bool {
        let said = [words(text, false), words(text, true)];
        let mut found = said.iter().filter_map(|words| self.names.get(words));
        found.any(|is| *is >= Is::Full)
    }

    /// Whether a text is one word of their names, as others can have it too.
    pub(super) fn is_one_of(&self, text: &str) -> bool {
        let said = [words(text, false), words(text, true)];
        let mut alone = said.iter().filter(|words| words.len() == 1);
        !self.are(text) && alone.any(|words| self.words.contains(&words[0]))
    }

    /// Whether a text holds a full name, its words beside each other in either order.
    pub(super) fn are_in(&self, text: &str) -> bool {
        let said = [words(text, false), words(text, true)];
        self.names.keys().any(|own| {
            let turned: Vec<String> = own.iter().rev().cloned().collect();
            let mut every = said.iter().flat_map(|said| said.windows(own.len()));
            own.len() > 1 && every.any(|near| near == own.as_slice() || near == turned.as_slice())
        })
    }

    pub(super) fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn called(first: &str, last: &str) -> Spelled {
        named(first, last).spelled()
    }

    fn named(first: &str, last: &str) -> Names {
        let mut names = Names::default();
        let given = |text: &str| (!text.is_empty()).then(|| text.to_owned());
        names.add(given(first).as_deref(), given(last).as_deref());
        names
    }

    #[test]
    fn a_company_can_be_the_person() {
        let whole = Carries::Whole;
        let part = Carries::Part;
        let none = Carries::Nothing;
        for (first, last, name, site, carries) in [
            ("Ada", "Lovelace", "Ada Lovelace Ltd", "", whole),
            ("Ada", "Lovelace", "LOVELACE, Ada", "", whole),
            ("Ada", "Lovelace", "The Ada Lovelace SRL", "", part),
            ("Ada Augusta", "Lovelace", "Lovelace Ada Augusta", "", whole),
            ("Ada Augusta", "Lovelace", "Ada Lovelace", "", part),
            // Half a name is the name of somebody else too.
            ("Eva", "Berg-Holm", "Berg & Holm GmbH", "", part),
            ("Eva", "Berg-Holm", "Berg-Holm GmbH", "", part),
            ("Maria", "Santos Silva", "Santos Silva", "", part),
            ("Anna Maria", "Berg", "Anna Maria Ltd", "", part),
            ("Ada Lovelace", "", "Ada Lovelace Ltd", "", part),
            // So is a name with a word more, and one of two people.
            ("Rose", "Wood", "Rose Wood Group", "", part),
            ("Rose", "Wood", "Rose Wood Software", "", part),
            ("Rose", "Wood", "Rose & Wood", "", part),
            // A surname that is written like a legal form.
            ("Maria", "Sá", "Maria Sá", "", part),
            ("Maria", "Sá", "Maria Sá Lda", "", part),
            ("Maria", "Sá", "Maria Sá Ltd", "", part),
            ("Maria", "Sá", "Birch Boats SA", "", none),
            ("Ada", "Lovelace", "SA Ada Lovelace", "", part),
            ("Ada", "Lovelace", "Ada Lovelace Co. Ltd", "", whole),
            ("Jörg", "Müller", "Joerg Mueller GmbH", "", whole),
            ("Inès", "Marti", "Ines Marti", "", whole),
            ("Ada", "Lovelace", "", "ada-lovelace.example.com", part),
            ("Ada", "Lovelace", "", "adalovelace.example", part),
            ("Ada", "Lovelace", "", "lovelace-ada.example", part),
            ("Ada", "Lovelace", "", "ada.lovelace.example", part),
            ("Ada", "Lovelace", "Ada Lovelace Boats", "", part),
            (
                "Ada",
                "Lovelace",
                "",
                "ada-lovelace-boats.example",
                Carries::Part,
            ),
            ("Rose", "Wood", "Rosewood Hotels", "rosewood.example", part),
            ("Rose", "Wood", "Birch Boats", "wood.example", none),
            ("Ada", "", "", "ada.example", part),
            ("Ada", "", "Ada", "", part),
            ("Ada", "", "Ada Boats", "", none),
            ("Ada", "Lovelace", "Lovelace Boats", "", none),
            ("Ada", "Lovelace", "Birch Boats", "birch.example.com", none),
            ("", "", "Birch Boats", "birch.example.com", none),
        ] {
            let given = |text: &'static str| (!text.is_empty()).then_some(text);
            let found = called(first, last).in_company(given(name), given(site));
            assert_eq!(found, carries, "{first} {last}: {name} {site}");
        }
    }

    #[test]
    fn a_note_holds_a_full_name_or_none() {
        let ada = called("Ada", "Lovelace");
        for text in [
            "Met Ada Lovelace at the fair.",
            "see LOVELACE, ADA",
            "Ada\nLovelace's colleague",
        ] {
            assert!(ada.are_in(text), "{text}");
        }
        for text in ["Ada called", "Ada Berg and Tom Lovelace", ""] {
            assert!(!ada.are_in(text), "{text}");
        }
        assert!(!called("Ada", "").are_in("Ada called"));
        // One project has it all in one field, another one in two.
        let mut twice = named("Ada Lovelace", "");
        twice.add(Some("Ada"), Some("Berg"));
        let twice = twice.spelled();
        assert!(twice.are_in("Met Ada Lovelace"));
        assert!(twice.are_in("Met Ada Berg"));
        assert!(!twice.are_in("Met Ada"));
        // Nobody was ever called this: the first name is from one project and the last name from another one.
        let mut apart = named("Ada", "Lovelace");
        apart.add(Some("Tom"), Some("Berg"));
        let apart = apart.spelled();
        assert_eq!(apart.in_company(Some("Ada Berg"), None), Carries::Part);
        assert_eq!(apart.in_company(Some("Tom Berg"), None), Carries::Whole);
    }

    #[test]
    fn a_text_is_a_name_or_more_than_that() {
        let mut ada = named("Ada Augusta", "Lovelace");
        ada.had(None, Some("Müller"));
        let ada = ada.spelled();
        for text in [
            "Ada Augusta Lovelace",
            " ADA  AUGUSTA LOVELACE",
            "Áda Augusta Lovelace",
            "Ada Augusta Mueller",
            "Ada Augusta Müller",
        ] {
            assert!(ada.are(text), "{text}");
        }
        for text in [
            "Ada",
            "Ada Augusta",
            "Ada Lovelace",
            "Ada Augusta Lovelace of the fair",
            "",
        ] {
            assert!(!ada.are(text), "{text}");
        }
        // Somebody else's page says "introduced by Ada", and that can be another Ada as soon as more is known.
        let mut merged = named("Ada", "");
        merged.add(Some("Ada"), Some("Lovelace"));
        let merged = merged.spelled();
        assert!(!merged.are("Ada"));
        assert!(merged.are("Ada Lovelace"));
        let mut twice = named("Anna Maria", "");
        twice.add(Some("Anna Maria"), Some("Berg"));
        assert!(!twice.spelled().are("Anna Maria"));
        let mut elsewhere = named("Ada Lovelace", "");
        elsewhere.add(Some("Ada"), Some("Berg"));
        assert!(elsewhere.spelled().are("Ada Lovelace"));
        assert!(called("Ada", "").are("ada"));
        assert!(called("Ada Lovelace", "").are("Ada Lovelace"));
        assert!(!called("", "").are(""));
        assert!(!called("Eva", "Berg-Holm").are("Berg Holm"));
    }
}
