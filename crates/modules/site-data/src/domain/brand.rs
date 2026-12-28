// SPDX-License-Identifier: Apache-2.0
//! Which queries name the brand of a project.
//!
//! A term is a word or a few words in lower case with their accents kept. The terms of a project are what an owner
//! saved, or else the words of its name of three letters or more and its domain without the ending. A query is a brand
//! query when it holds a term, or when it holds the term once the spaces of both are taken out, so `exampleshop` and
//! `example shop` meet.

/// The shortest term.
pub(crate) const SHORTEST_TERM: usize = 2;
/// The longest term.
pub(crate) const LONGEST_TERM: usize = 60;
/// The most terms of a project.
pub(crate) const MOST_TERMS: usize = 50;
/// The shortest word of a project name that becomes a term by itself.
const SHORTEST_NAME_WORD: usize = 3;

/// Endings of two parts that are sold under a country, such as `co.uk`: the name of a site comes before them.
const SECOND_LEVEL: [&str; 12] = [
    "co", "com", "net", "org", "gov", "edu", "ac", "or", "ne", "go", "gob", "nic",
];

/// Why a term is refused, as a person reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TermRefused {
    /// Too short or too long.
    Length(String),
    /// More than [`MOST_TERMS`].
    TooMany,
}

impl TermRefused {
    pub(crate) fn sentence(&self) -> String {
        match self {
            Self::Length(term) => format!(
                "A brand term has {SHORTEST_TERM} to {LONGEST_TERM} characters; \"{term}\" does not."
            ),
            Self::TooMany => format!("A project has at most {MOST_TERMS} brand terms."),
        }
    }
}

/// A term as it is kept: in lower case, its spaces folded into one, without spaces at its ends.
#[must_use]
pub(crate) fn term_of(written: &str) -> String {
    let lower = written.to_lowercase();
    lower.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The key that makes two terms one: the term without any space.
#[must_use]
pub(crate) fn key_of(term: &str) -> String {
    term.chars()
        .filter(|letter| !letter.is_whitespace())
        .collect()
}

/// The terms a person saved, kept once each by their key, in the order written; or why they are refused.
pub(crate) fn checked_terms(written: &[String]) -> Result<Vec<String>, TermRefused> {
    let mut kept: Vec<String> = Vec::new();
    for one in written {
        let term = term_of(one);
        let length = term.chars().count();
        if !(SHORTEST_TERM..=LONGEST_TERM).contains(&length) {
            return Err(TermRefused::Length(one.trim().to_owned()));
        }
        if kept.iter().all(|known| key_of(known) != key_of(&term)) {
            kept.push(term);
        }
    }
    if kept.len() > MOST_TERMS {
        return Err(TermRefused::TooMany);
    }
    Ok(kept)
}

/// The name of a site in its domain: `example` from `www.example.co.uk` or `shop.example.com`.
#[must_use]
pub(crate) fn domain_name(domain: &str) -> Option<String> {
    let lower = domain.to_lowercase();
    let labels: Vec<&str> = lower.split('.').filter(|label| !label.is_empty()).collect();
    let [.., before_ending, ending] = labels.as_slice() else {
        return None;
    };
    let country = ending.len() == 2;
    let sold_under_country = country && SECOND_LEVEL.contains(before_ending) && labels.len() >= 3;
    let name = if sold_under_country {
        labels.get(labels.len() - 3).copied()
    } else {
        Some(*before_ending)
    };
    name.filter(|name| name.chars().count() >= SHORTEST_TERM)
        .map(str::to_owned)
}

/// The terms of a project that saved none: the words of its name of three letters or more, then the name in its
/// domain.
#[must_use]
pub(crate) fn default_terms(name: &str, domain: &str) -> Vec<String> {
    let words = term_of(name);
    let words = words
        .split(|letter: char| !letter.is_alphanumeric())
        .filter(|word| word.chars().count() >= SHORTEST_NAME_WORD)
        .map(str::to_owned);
    let mut terms: Vec<String> = Vec::new();
    for term in words.chain(domain_name(domain)) {
        let fits = term.chars().count() <= LONGEST_TERM;
        if fits && terms.iter().all(|known| key_of(known) != key_of(&term)) {
            terms.push(term);
        }
    }
    terms.truncate(MOST_TERMS);
    terms
}

/// Whether a query names the brand.
#[must_use]
pub(crate) fn is_brand(query: &str, terms: &[String]) -> bool {
    let query = term_of(query);
    let squeezed = key_of(&query);
    terms
        .iter()
        .any(|term| query.contains(term.as_str()) || squeezed.contains(&key_of(term)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn terms(list: &[&str]) -> Vec<String> {
        list.iter().map(|term| (*term).to_owned()).collect()
    }

    #[test]
    fn the_default_terms_are_the_name_words_and_the_domain_name() {
        assert_eq!(
            default_terms("Example Shoe Shop", "www.example.co.uk"),
            terms(&["example", "shoe", "shop"])
        );
        assert_eq!(
            default_terms("Ácme & Co", "acme-shoes.example"),
            terms(&["ácme", "acme-shoes"])
        );
        assert_eq!(domain_name("shop.example.com"), Some("example".to_owned()));
        assert_eq!(domain_name("example.de"), Some("example".to_owned()));
        assert_eq!(domain_name("example.com.au"), Some("example".to_owned()));
        assert_eq!(domain_name("localhost"), None);
    }

    #[test]
    fn a_query_is_brand_with_or_without_the_spaces_of_a_term() {
        let ours = terms(&["example shop", "ácme"]);
        let brand = [
            "example shop shoes",
            "Exampleshop login",
            "the example  shop",
            "ácme boots",
        ];
        for query in brand {
            assert!(is_brand(query, &ours), "{query}");
        }
        let other = ["example shoes", "acme boots", "shop example"];
        for query in other {
            assert!(!is_brand(query, &ours), "{query}");
        }
    }

    #[test]
    fn saved_terms_are_folded_and_checked() {
        let written = terms(&["  Example   Shop ", "exampleshop", "Ácme"]);
        assert_eq!(
            checked_terms(&written),
            Ok(terms(&["example shop", "ácme"]))
        );
        let short = terms(&["x"]);
        let refused = checked_terms(&short).expect_err("too short");
        let sentence = "A brand term has 2 to 60 characters; \"x\" does not.";
        assert_eq!(refused.sentence(), sentence);
        let many: Vec<String> = (0..51).map(|count| format!("term {count}")).collect();
        assert_eq!(checked_terms(&many), Err(TermRefused::TooMany));
    }
}
