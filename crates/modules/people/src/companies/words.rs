// SPDX-License-Identifier: Apache-2.0
//! The words in the name of a company and in its site.

/// Words of a name that say what kind of company it is, and nothing about which one.
pub(crate) const KINDS: [&str; 16] = [
    "and",
    "company",
    "corp",
    "gmbh",
    "group",
    "holding",
    "inc",
    "limited",
    "llc",
    "ltd",
    "mbh",
    "sarl",
    "software",
    "solutions",
    "the",
    "und",
];

/// The legal forms of a company. They stand behind a name and are no part of it.
pub(crate) const LEGAL_FORMS: [&str; 30] = [
    "ab",
    "ag",
    "aps",
    "as",
    "bv",
    "co",
    "corp",
    "corporation",
    "doo",
    "eood",
    "gmbh",
    "inc",
    "incorporated",
    "kg",
    "limited",
    "llc",
    "llp",
    "ltd",
    "mbh",
    "nv",
    "ood",
    "oy",
    "plc",
    "pty",
    "sa",
    "sarl",
    "sas",
    "sl",
    "spa",
    "srl",
];

/// The parts of a site a name can be in: all but the last one.
pub(crate) fn labels(site: &str) -> impl Iterator<Item = &str> {
    let own = site.rsplit_once('.').map_or(site, |(own, _)| own);
    own.split('.')
}

/// The words of a name in letters a site can have.
pub(crate) fn words(name: &str, umlauts: bool) -> Vec<String> {
    let mut name = name.to_lowercase();
    if umlauts {
        for (letter, two) in [('ä', "ae"), ('ö', "oe"), ('ü', "ue")] {
            name = name.replace(letter, two);
        }
    }
    let plain = deunicode::deunicode(&name).to_lowercase();
    let words = plain.split(|one: char| !one.is_ascii_alphanumeric());
    let words = words.filter(|word| !word.is_empty());
    words.map(str::to_owned).collect()
}

/// Whether a company of this name can have this site: the site holds one of its words, or its first letters. Somebody with an
/// address of their own can work anywhere, so a name and a site that have nothing in common stay apart.
pub(super) fn can_be_one(name: &str, site: &str) -> bool {
    [false, true].into_iter().any(|umlauts| {
        let words = words(name, umlauts);
        let telling = || {
            let words = words.iter().map(String::as_str);
            words.filter(|word| !KINDS.contains(word))
        };
        let whole: String = words.concat();
        let first: String = telling().filter_map(|word| word.chars().next()).collect();
        labels(site).any(|label| {
            let plain = label.replace('-', "");
            let holds_a_word = telling().any(|word| word.len() >= 3 && plain.contains(word));
            let begins_it = plain.len() >= 3 && whole.starts_with(&plain);
            let is_it = plain == whole;
            let is_short_for_it = first.len() >= 2 && plain == first;
            holds_a_word || begins_it || is_it || is_short_for_it
        })
    })
}

/// This site and every one above it, the nearest first: `eu.example.com` and `example.com`.
pub(crate) fn at_or_above(site: &str) -> impl Iterator<Item = &str> {
    let whole = std::iter::once(site);
    let above = site
        .match_indices('.')
        .filter_map(|(dot, _)| site.get(dot + 1..));
    whole.chain(above).filter(|site| site.contains('.'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_and_a_site_that_have_nothing_in_common_stay_apart() {
        for (name, site) in [
            ("Example Boats", "boats.example"),
            ("Birch Boats Inc.", "birch-boats.example.com"),
            ("Müller Maschinenbau GmbH", "mueller.example"),
            ("Müller Maschinenbau GmbH", "muller.example"),
            ("North Sea Trading Company", "nst.example"),
            ("Dr. Oak", "droak.example"),
            ("3M", "3m.example"),
        ] {
            assert!(can_be_one(name, site), "{name} at {site}");
        }
        for (name, site) in [
            ("Example Boats", "ines-marti.example"),
            ("Acme Inc.", "incredible.example"),
            ("Boats", "tools.boats"),
            ("Birch & Co", "oak.example.com"),
            ("東京", "tools.example"),
            ("Software Company", "company.example"),
        ] {
            assert!(!can_be_one(name, site), "{name} at {site}");
        }
    }

    #[test]
    fn a_site_belongs_to_the_one_above_it() {
        let above = |site| at_or_above(site).collect::<Vec<&str>>();
        assert_eq!(
            above("mail.eu.example.com"),
            ["mail.eu.example.com", "eu.example.com", "example.com"]
        );
        assert_eq!(above("example.com"), ["example.com"]);
    }
}
