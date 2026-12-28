// SPDX-License-Identifier: Apache-2.0
//! Companies that answers name and nobody tracks, found without a model. Answers set names apart: in bold, at the start
//! of an item, in the first cell of a table row, in a heading. A heading looks the same, so what stands there is a
//! company only when a site is called like it: one the answers cite, or one a product card leads to.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_answer_text::keys::name_key;
use uuid::Uuid;

const LONGEST: usize = 40;
const MOST_WORDS: usize = 4;
/// A name in fewer answers may be a slip of one engine.
const LEAST_ANSWERS: usize = 2;

/// Small words inside a name.
const LINKS: [&str; 16] = [
    "&", "and", "by", "da", "de", "del", "der", "di", "do", "for", "la", "le", "of", "the", "und",
    "y",
];

/// Words that open an item or a heading and name nothing, as keys, in the languages of the labelled answers.
const PLAIN: &str = "accessibility advantages alternatives alternativas analytics anbieter app apps automation \
    availability avantages benefits best beste blog bottom budget category collaboration community company comparison \
    compliance con conclusion cons considerations contras cost costs cuidado customer customization desvantagens \
    details disadvantages ease ejemplo empfehlung example examples fazit feature features first flexibility free \
    funktionen gratis help highlights hinweis how important inconvenients integration integrations key kosten \
    limitations mejor mejores mobile name nachteile news next note notes onboarding option options other others our \
    overview performance pick plan plans platform precio precios preis preise preco precos price prices pricing \
    privacy prix pro product products produit pros quality quick rating ratings recommendation recommendations \
    references reliability reporting reputation resumen review reviews scalability second security service services \
    setup software source sources speed step steps store strengths suggestion suggestions summary support tarif third \
    tip tipp tips tool tools top uberblick usability use value vantagens vendor ventajas vorteile weaknesses what \
    when where which who why your zusammenfassung";

/// The parts before a country under which names are registered, as in `.co.uk`.
const SHARED: [&str; 10] = [
    "ac", "co", "com", "edu", "gob", "gov", "ne", "net", "or", "org",
];

/// A link's words without its address.
fn unlinked(line: &str) -> String {
    let mut kept = String::new();
    let mut rest = line;
    while let Some(open) = rest.find('[') {
        let Some(middle) = rest[open..].find("](").map(|at| open + at) else {
            break;
        };
        let Some(close) = rest[middle..].find(')').map(|at| middle + at) else {
            break;
        };
        kept.push_str(&rest[..open]);
        kept.push_str(&rest[open + 1..middle]);
        rest = &rest[close + 1..];
    }
    kept.push_str(rest);
    kept
}

/// The words of an item without its mark, or nothing when the line is no item.
fn item(line: &str) -> Option<&str> {
    for mark in ["- ", "* ", "+ ", "• "] {
        if let Some(words) = line.strip_prefix(mark) {
            return Some(words.trim_start());
        }
    }
    let number = line.trim_start_matches(|character: char| character.is_ascii_digit());
    let marked = number.len() < line.len();
    let words = number.strip_prefix(". ").or(number.strip_prefix(") "))?;
    marked.then(|| words.trim_start())
}

/// The start of a line up to the first mark after which it goes on about the name.
fn lead(line: &str) -> &str {
    let ends = [":", "：", " (", ", ", ". ", " - ", " – ", " — "];
    let end = ends.iter().filter_map(|mark| line.find(mark)).min();
    &line[..end.unwrap_or(line.len())]
}

/// The cells of a table row.
fn cells(line: &str) -> Option<Vec<&str>> {
    let inner = line.strip_prefix('|')?;
    Some(
        inner
            .trim_end_matches('|')
            .split('|')
            .map(str::trim)
            .collect(),
    )
}

fn is_rule(line: &str) -> bool {
    line.starts_with('|') && line.contains('-') && line.chars().all(|one| "|-: ".contains(one))
}

/// What an answer sets apart, as it is written.
fn set_apart(text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let mut found = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        let heads_table = lines.get(at + 1).is_some_and(|next| is_rule(next));
        if is_rule(line) || (heads_table && line.starts_with('|')) {
            continue;
        }
        let line = unlinked(line);
        for (place, part) in line.split("**").enumerate() {
            if place % 2 == 1 {
                found.push(part.to_owned());
            }
        }
        let plain = line.replace("**", "").replace('`', "");
        let first = cells(&plain).and_then(|cells| cells.first().map(|cell| (*cell).to_owned()));
        let heading = plain
            .strip_prefix('#')
            .map(|words| words.trim_start_matches('#').trim_start().to_owned());
        found.extend(first);
        found.extend(heading.map(|words| item(&words).unwrap_or(&words).to_owned()));
        found.extend(item(&plain).map(|words| lead(words).to_owned()));
    }
    found
}

/// Whether words are written like the name of a company.
fn is_name(words: &str) -> bool {
    let parts: Vec<&str> = words.split_whitespace().collect();
    let fits = (1..=MOST_WORDS).contains(&parts.len()) && words.chars().count() <= LONGEST;
    let has_letter = words.chars().any(char::is_alphabetic);
    let capital = |part: &str| {
        let first = part.chars().next();
        first.is_some_and(|first| first.is_uppercase() || first.is_ascii_digit())
    };
    let written = parts.iter().enumerate().all(|(at, part)| {
        capital(part) || (at > 0 && LINKS.contains(&part.to_lowercase().as_str()))
    });
    let key = name_key(words);
    let first = key.split(' ').next().unwrap_or_default();
    let last = key.rsplit(' ').next().unwrap_or_default();
    let plain = |word: &str| PLAIN.split_whitespace().any(|one| one == word);
    // `Best Tools` and `Top Pick` name nothing; `Best Cuts` may.
    fits && has_letter && written && !(plain(first) && (plain(last) || parts.len() == 1))
}

/// The names an answer sets apart, as keys. Whether a company is called so is not asked here.
pub(crate) fn names_in(text: &str) -> BTreeSet<String> {
    let found = set_apart(text);
    let names = found.iter().map(|words| {
        let kept = |one: char| !one.is_alphanumeric() && !"&!+".contains(one);
        words.trim_matches(kept).trim()
    });
    names.filter(|name| is_name(name)).map(name_key).collect()
}

/// An answer to look for names in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Told {
    pub(crate) answer: Uuid,
    pub(crate) prompt: Uuid,
    pub(crate) text: String,
}

/// A company that answers name and nobody tracks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Named {
    /// As the latest answer writes it.
    pub(crate) name: String,
    /// The site called the same.
    pub(crate) site: String,
    pub(crate) answers: usize,
    pub(crate) prompts: usize,
    /// The latest answer that names it.
    pub(crate) answer: Uuid,
}

/// The letters of a name without spaces, as a domain would hold them.
fn letters(key: &str) -> String {
    key.split(' ').collect()
}

/// The domain a host stands below, and the label its owner chose: `cedar-suite.co.uk` and `cedar-suite` for
/// `help.cedar-suite.co.uk`.
fn registered(host: &str) -> Option<(String, &str)> {
    let parts: Vec<&str> = host.split('.').collect();
    let (end, before) = parts.split_last()?;
    let shared = end.len() == 2 && before.last().is_some_and(|part| SHARED.contains(part));
    let own = parts.get(parts.len().checked_sub(if shared { 3 } else { 2 })?..)?;
    Some((own.join("."), *own.first()?))
}

/// The sites a company may have, by the name their owner registered. A part in front of it, as in
/// `support.example.com`, names no company.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Sites(BTreeMap<String, String>);

impl Sites {
    /// Of the domains these hosts stand below, those that may be a company's.
    pub(crate) fn of<'a>(
        hosts: impl IntoIterator<Item = &'a str>,
        may_be: impl Fn(&str) -> bool,
    ) -> Self {
        let named = hosts.into_iter().filter_map(|host| {
            let (domain, label) = registered(host)?;
            let fits = label.len() > 3 && may_be(&domain);
            fits.then(|| (label.replace('-', ""), domain))
        });
        Self(named.collect())
    }

    /// The site called like the name with this key.
    fn called(&self, key: &str) -> Option<&String> {
        self.0.get(&letters(key))
    }
}

/// A company in one answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InAnswer {
    /// As the answer writes it.
    pub(crate) name: String,
    pub(crate) site: String,
}

/// The companies one answer names, by the key of the name: what it sets apart, when a site is called the same.
pub(crate) fn companies_in(text: &str, sites: &Sites) -> BTreeMap<String, InAnswer> {
    let mut found = BTreeMap::new();
    for words in set_apart(text) {
        let words = words
            .trim_matches(|one: char| !one.is_alphanumeric() && !"&!+".contains(one))
            .trim();
        if !is_name(words) {
            continue;
        }
        let key = name_key(words);
        if let Some(site) = sites.called(&key) {
            found.entry(key).or_insert_with(|| InAnswer {
                name: words.to_owned(),
                site: site.clone(),
            });
        }
    }
    found
}

/// The names of the tracked companies, each keyed once.
#[derive(Debug, Clone, Default)]
pub(crate) struct Tracked(BTreeSet<String>);

impl Tracked {
    pub(crate) fn of(names: impl IntoIterator<Item = String>) -> Self {
        let keys = names.into_iter().map(|name| name_key(&name));
        Self(keys.filter(|key| !key.is_empty()).collect())
    }

    /// Whether the name with this key is one of them, holds one, or is held by one, as whole words.
    fn has(&self, key: &str) -> bool {
        let holds = |whole: &str, part: &str| format!(" {whole} ").contains(&format!(" {part} "));
        let same = |one: &String| holds(key, one) || holds(one, key);
        self.0.contains(key) || self.0.iter().any(same)
    }
}

struct Found {
    name: String,
    site: String,
    answers: usize,
    prompts: BTreeSet<Uuid>,
    latest: Uuid,
}

/// Reads answers one after the other, the latest first, and keeps the companies they name.
#[derive(Default)]
pub(crate) struct Finder(BTreeMap<String, Found>);

impl Finder {
    pub(crate) fn read(&mut self, told: &Told, sites: &Sites) {
        for (key, company) in companies_in(&told.text, sites) {
            let row = self.0.entry(key).or_insert_with(|| Found {
                name: company.name,
                site: company.site,
                answers: 0,
                prompts: BTreeSet::new(),
                latest: told.answer,
            });
            row.answers += 1;
            row.prompts.insert(told.prompt);
        }
    }

    /// The companies nobody tracks that at least two of the answers name, the ones in most answers first.
    pub(crate) fn untracked(self, tracked: &Tracked) -> Vec<Named> {
        let mut named: Vec<Named> = self
            .0
            .into_iter()
            .filter(|(key, row)| row.answers >= LEAST_ANSWERS && !tracked.has(key))
            .map(|(_, row)| Named {
                name: row.name,
                site: row.site,
                answers: row.answers,
                prompts: row.prompts.len(),
                answer: row.latest,
            })
            .collect();
        named.sort_by(|one, other| {
            let most = other.answers.cmp(&one.answers);
            most.then_with(|| one.name.cmp(&other.name))
        });
        named
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;

    const SET: &str = include_str!("../../../../../tests/judge-set/visibility/set.json");

    fn told(at: u128, prompt: u128, text: &str) -> Told {
        Told {
            answer: Uuid::from_u128(at),
            prompt: Uuid::from_u128(prompt),
            text: text.to_owned(),
        }
    }

    #[test]
    fn names_are_what_an_answer_sets_apart_and_writes_like_a_name() {
        let text = "## Top Tools\n\n1. **Cedar Suite**: a calendar.\n2. [Dune & Sons](https://dune.example) - bookings\n\
                    - Pricing: from 20\n- it has no monthly fee\n\n| Tool | Price |\n| --- | --- |\n| Elm Desk | 20 |\n\n\
                    Written by Someone Else.";
        let mut found = set_apart(text);
        found.retain(|words| is_name(words));
        found.dedup();
        assert_eq!(found, ["Cedar Suite", "Dune & Sons", "Elm Desk"]);
    }

    fn untracked(answers: &[Told], tracked: &[&str], sites: &Sites) -> Vec<Named> {
        let mut finder = Finder::default();
        for told in answers {
            finder.read(told, sites);
        }
        finder.untracked(&Tracked::of(tracked.iter().map(|&name| name.to_owned())))
    }

    #[test]
    fn a_tracked_company_is_left_out_and_so_is_one_without_a_site() {
        let answers = [
            told(
                3,
                1,
                "- Elm Desk: one\n- Acme Booking Pro: two\n- Cedar Suite: three\n- Dune: four",
            ),
            told(2, 1, "- **Elm Desk** is\n- CEDAR Suite\n- Fern\n- Dune"),
            told(1, 2, "- Dune\n- Cedar Suite\n- Acme Booking Pro\n- Fern"),
        ];
        let hosts = [
            "www.cedar-suite.co.uk",
            "dune.example",
            "acmebookingpro.example",
            "fern.example",
        ];
        let sites = Sites::of(hosts, |domain| domain != "fern.example");
        let named = untracked(&answers, &["Acme Booking"], &sites);
        let short: Vec<_> = named
            .iter()
            .map(|one| {
                (
                    one.name.as_str(),
                    one.site.as_str(),
                    one.answers,
                    one.prompts,
                )
            })
            .collect();
        assert_eq!(
            short,
            [
                ("Cedar Suite", "cedar-suite.co.uk", 3, 2),
                ("Dune", "dune.example", 3, 2)
            ],
            "nobody cites a site of Elm Desk, and that of Fern is no company's"
        );
        assert_eq!(
            named[0].answer,
            Uuid::from_u128(3),
            "the latest that names it"
        );
    }

    #[test]
    fn a_heading_is_no_company_whatever_is_cited() {
        let text = "**Ease of Use**: simple.\n**Customer Support**: quick.\n**Security**: fine.\n**Scalability**: grows.\n\
                    ## Mobile Access\n**Support**\n**Community**";
        let answers = [told(2, 1, text), told(1, 1, text)];
        let hosts = [
            "support.example.com",
            "community.example.org",
            "ease.example.com",
            "security.example",
            "access.example",
        ];
        let named = untracked(&answers, &[], &Sites::of(hosts, |_| true));
        assert!(named.is_empty(), "{named:?}");
    }

    #[test]
    fn a_site_is_called_as_its_owner_registered_it() {
        let cases = [
            ("example.com", Some(("example.com", "example"))),
            ("help.example.com", Some(("example.com", "example"))),
            ("a.b.example.co.uk", Some(("example.co.uk", "example"))),
            ("example.uk", Some(("example.uk", "example"))),
            ("co.uk", None),
            ("localhost", None),
        ];
        for (host, own) in cases {
            let own = own.map(|(domain, label)| (domain.to_owned(), label));
            assert_eq!(registered(host), own, "{host}");
        }
    }

    #[test]
    fn on_the_labelled_answers_every_suggestion_is_a_company() {
        let set: Value = serde_json::from_str(SET).expect("the labelled set");
        let companies: BTreeSet<String> = set["companies"]
            .as_object()
            .expect("companies")
            .values()
            .flat_map(|one| one["names"].as_array().cloned().unwrap_or_default())
            .filter_map(|name| name.as_str().map(name_key))
            .collect();
        let sites: Vec<&str> = set["companies"]
            .as_object()
            .expect("companies")
            .values()
            .flat_map(|one| one["domains"].as_array().map_or(&[][..], Vec::as_slice))
            .filter_map(Value::as_str)
            .collect();
        let answers = set["answers"].as_array().expect("answers");
        let answers: Vec<Told> = (1..)
            .zip(answers)
            .map(|(at, one)| told(at, at, one["text"].as_str().unwrap_or_default()))
            .collect();
        let named = untracked(&answers, &["Acme Booking"], &Sites::of(sites, |_| true));
        let wrong: Vec<&str> = named
            .iter()
            .map(|one| one.name.as_str())
            .filter(|name| !companies.contains(&name_key(name)))
            .collect();
        assert_eq!(wrong, [""; 0], "no company");
        assert!(named.len() >= 15, "{} found", named.len());
    }
}
