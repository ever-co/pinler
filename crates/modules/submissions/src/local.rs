// SPDX-License-Identifier: Apache-2.0
//! Whether a listing page of a local directory shows the business as the person keeps it: its name, its address and its
//! phone number. Directories write each in their own way, so each is compared loosely: words in small letters without
//! punctuation, a street by its numbers and its longest word, a phone number by its last nine digits.

use std::sync::LazyLock;

use regex::Regex;

/// The digits of a phone number that are compared: enough to tell numbers apart, few enough to leave out a country code.
const PHONE_DIGITS: usize = 9;
/// The fewest digits a phone number has.
const FEWEST_DIGITS: usize = 6;

/// Runs of characters that may write a phone number.
static PHONE_LIKE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\+?\d[\d\s().\-/]{4,}\d").ok());
/// Tags of a page, left out of its words.
static TAG: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"<[^>]*>").ok());

/// The business as the person keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Business {
    pub(crate) name: String,
    pub(crate) street: String,
    pub(crate) city: String,
    pub(crate) postal_code: Option<String>,
    pub(crate) phone: String,
}

/// What a listing page shows of the business.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Seen {
    pub(crate) name: bool,
    pub(crate) address: bool,
    pub(crate) phone: bool,
}

impl Seen {
    pub(crate) const fn all(self) -> bool {
        self.name && self.address && self.phone
    }
}

/// The few entities pages use in names and addresses.
fn decoded(text: &str) -> String {
    text.replace("&amp;", "&")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&quot;", "\"")
        .replace("&nbsp;", " ")
        .replace("&#160;", " ")
}

/// A text as words in small letters, each between single spaces, so a word is found whole by looking for ` word `.
fn words(text: &str) -> String {
    let small = text.to_lowercase();
    let spaced = small.chars().map(|character| {
        if character.is_alphanumeric() {
            character
        } else {
            ' '
        }
    });
    let joined: String = spaced.collect();
    let each: Vec<&str> = joined.split_whitespace().collect();
    format!(" {} ", each.join(" "))
}

/// Whether the words of a part stand in the words of the page, in the same order.
fn shows(page: &str, part: &str) -> bool {
    let part = words(part);
    part.trim().is_empty() || page.contains(&part)
}

/// Words that name the kind of street, which directories write out or shorten as they like.
const STREET_KINDS: [&str; 26] = [
    "street",
    "st",
    "road",
    "rd",
    "avenue",
    "ave",
    "av",
    "boulevard",
    "blvd",
    "lane",
    "ln",
    "drive",
    "dr",
    "court",
    "ct",
    "place",
    "pl",
    "square",
    "sq",
    "highway",
    "hwy",
    "parkway",
    "pkwy",
    "terrace",
    "way",
    "suite",
];

/// Whether the page shows the street: every word of it but the kind of street, so `Street` and `St` both count.
fn shows_street(page: &str, street: &str) -> bool {
    let street = words(street);
    let named = street
        .split_whitespace()
        .filter(|word| !STREET_KINDS.contains(word));
    named
        .into_iter()
        .all(|word| page.contains(&format!(" {word} ")))
}

/// The last digits of a phone number that are compared, or none when it is too short to be one.
fn phone_key(phone: &str) -> Option<String> {
    let digits: String = phone.chars().filter(char::is_ascii_digit).collect();
    if digits.len() < FEWEST_DIGITS {
        return None;
    }
    let from = digits.len().saturating_sub(PHONE_DIGITS);
    digits.get(from..).map(str::to_owned)
}

/// Whether one of the numbers written on the page ends with the same digits as the phone number.
fn shows_phone(text: &str, phone: &str) -> bool {
    let Some(key) = phone_key(phone) else {
        return false;
    };
    let Some(pattern) = PHONE_LIKE.as_ref() else {
        return false;
    };
    pattern
        .find_iter(text)
        .filter_map(|found| phone_key(found.as_str()))
        .any(|written| written.ends_with(&key) || key.ends_with(&written))
}

/// What the page shows of the business. Its text includes what its tags leave between them and its structured data.
pub(crate) fn seen(html: &str, business: &Business) -> Seen {
    let text = decoded(html);
    let untagged = TAG.as_ref().map_or_else(
        || text.clone(),
        |tag| tag.replace_all(&text, " ").into_owned(),
    );
    let page = format!("{}{}", words(&untagged), words(&text));
    let postal = business.postal_code.as_deref().unwrap_or_default();
    let address = shows_street(&page, &business.street)
        && shows(&page, &business.city)
        && shows(&page, postal);
    Seen {
        name: shows(&page, &business.name),
        address,
        phone: shows_phone(&text, &business.phone),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cafe() -> Business {
        Business {
            name: "Harbor Cafe & Bakery".to_owned(),
            street: "12 Quay Street".to_owned(),
            city: "Example Bay".to_owned(),
            postal_code: Some("EX1 2AB".to_owned()),
            phone: "+44 20 7946 0123".to_owned(),
        }
    }

    #[test]
    fn a_page_that_writes_the_business_its_own_way_shows_it() {
        let html = r#"<h1>Harbor Cafe &amp; Bakery</h1>
            <p>12 Quay St.<br>Example Bay, EX1 2AB</p>
            <a href="tel:02079460123">020 7946 0123</a>"#;
        let seen = seen(html, &cafe());
        assert_eq!(
            seen,
            Seen {
                name: true,
                address: true,
                phone: true
            }
        );
        assert!(seen.all());
    }

    #[test]
    fn another_number_street_or_name_is_told_apart() {
        let html = "<h1>Harbor Cafe</h1><p>14 Quay Street, Example Bay EX1 2AB</p><p>Call 020 7946 0999</p>";
        let seen = seen(html, &cafe());
        assert_eq!(
            seen,
            Seen {
                name: false,
                address: false,
                phone: false
            }
        );
    }

    #[test]
    fn structured_data_counts_and_short_numbers_do_not() {
        let html = r#"<script type="application/ld+json">{"name":"Harbor Cafe & Bakery","telephone":"+44-20-7946-0123",
            "address":{"streetAddress":"12 Quay Street","addressLocality":"Example Bay","postalCode":"EX1 2AB"}}</script>"#;
        assert!(seen(html, &cafe()).all());
        assert_eq!(phone_key("12 34"), None, "too short to be a phone number");
    }
}
