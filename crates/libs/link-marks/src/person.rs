// SPDX-License-Identifier: Apache-2.0
//! Whether a mark holds somebody.

/// A mail address is sometimes encoded once more by each program that passes it on.
const MOST_ENCODINGS: usize = 3;
/// A telephone number has at least so many digits, and a shorter number stands for few things that matter.
const DIGITS_OF_PERSON: usize = 7;
/// An id has at least so many letters and digits in a row.
const SIGNS_OF_ID: usize = 20;
const HEX_SIGNS_OF_ID: usize = 16;
/// The lengths of the parts of a UUID.
const UUID: [usize; 5] = [8, 4, 4, 4, 12];
/// How often letters and digits take turns in an id. In a name of a campaign they do so once or twice.
const TURNS_OF_ID: usize = 5;
/// A program that sends mail writes something of the person in place of these.
const FIELDS: [&str; 6] = ["{", "}", "[[", "*|", "%%", "<%"];
/// Fullwidth and small forms of `@` are read as one.
const AT: [char; 3] = ['@', '\u{ff20}', '\u{fe6b}'];
/// A number behind one of these words is the number of somebody.
const LABELS: [&str; 24] = [
    "id",
    "uid",
    "user",
    "userid",
    "contact",
    "contactid",
    "person",
    "personid",
    "people",
    "customer",
    "customerid",
    "client",
    "clientid",
    "lead",
    "leadid",
    "subscriber",
    "member",
    "memberid",
    "recipient",
    "patient",
    "employee",
    "kunde",
    "kundennummer",
    "mitglied",
];

/// Whether a mark holds a mail address, a telephone number, another number that stands for somebody, an id, or a field
/// that is filled in for each person.
///
/// A name of a person cannot be told from another word, so it passes. Days, years and round numbers pass too.
pub fn names_person(mark: &str) -> bool {
    let mut text = mark.to_owned();
    for _ in 0..=MOST_ENCODINGS {
        if text.contains(AT)
            || FIELDS.iter().any(|field| text.contains(field))
            || holds_number(&text)
            || holds_id(&text)
        {
            return true;
        }
        let decoded = decoded(&text);
        if decoded == text {
            return false;
        }
        text = decoded;
    }
    // Nobody encodes the word for a place so often.
    true
}

/// `%40` as `@`.
fn decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut place = 0;
    while let Some(byte) = bytes.get(place) {
        let code = text
            .get(place + 1..place + 3)
            .filter(|code| *byte == b'%' && code.bytes().all(|sign| sign.is_ascii_hexdigit()))
            .and_then(|code| u8::from_str_radix(code, 16).ok());
        decoded.push(code.unwrap_or(*byte));
        place += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

fn holds_number(text: &str) -> bool {
    let belongs = |sign: char| sign.is_ascii_digit() || " -.()/+\u{a0}".contains(sign);
    text.split(|sign| !belongs(sign)).any(is_number_of_person)
}

/// Digits with the signs that people write between them.
fn is_number_of_person(text: &str) -> bool {
    let groups = text.split(|sign: char| !sign.is_ascii_digit());
    let groups: Vec<&str> = groups.filter(|group| !group.is_empty()).collect();
    // `1000000` counts people and stands for none.
    if matches!(groups.as_slice(), [one] if is_round(one)) {
        return false;
    }
    let mut rest = groups.as_slice();
    let mut digits = 0;
    while let Some(first) = rest.first() {
        let days = day_length(rest);
        if days == 0 {
            digits += first.len();
        }
        rest = rest.get(days.max(1)..).unwrap_or_default();
    }
    digits >= DIGITS_OF_PERSON
}

/// How many of these numbers make a day, a month or a year. 0: they make none.
fn day_length(groups: &[&str]) -> usize {
    let is_day = |text: &str| is_between(text, 1, 31);
    let is_month = |text: &str| is_between(text, 1, 12);
    match groups {
        [year, month, day, ..] if is_year(year) && is_month(month) && is_day(day) => 3,
        [day, month, year, ..]
            if is_year(year)
                && ((is_day(day) && is_month(month)) || (is_month(day) && is_day(month))) =>
        {
            3
        }
        [year, month, ..] | [month, year, ..] if is_year(year) && is_month(month) => 2,
        [one, ..] if is_year(one) || is_day_in_one(one) => 1,
        _ => 0,
    }
}

fn is_year(text: &str) -> bool {
    text.len() == 4 && (text.starts_with("19") || text.starts_with("20"))
}

/// `20270326`, `26032027` or `202703`.
fn is_day_in_one(text: &str) -> bool {
    let parts = |at: &[usize]| {
        let mut from = 0;
        let parts = at.iter().map(|to| {
            let part = text.get(from..*to).unwrap_or_default();
            from = *to;
            part
        });
        parts.collect::<Vec<_>>()
    };
    match text.len() {
        8 => day_length(&parts(&[4, 6, 8])) == 3 || day_length(&parts(&[2, 4, 8])) == 3,
        6 => day_length(&parts(&[4, 6])) == 2,
        _ => false,
    }
}

fn is_between(text: &str, least: u8, most: u8) -> bool {
    let is_short = (1..=2).contains(&text.len());
    is_short
        && text
            .parse::<u8>()
            .is_ok_and(|number| (least..=most).contains(&number))
}

fn is_round(text: &str) -> bool {
    !text.starts_with('0') && text.trim_end_matches('0').len() <= 2
}

fn holds_id(text: &str) -> bool {
    let words: Vec<&str> = text
        .split(|sign: char| !sign.is_ascii_alphanumeric())
        .collect();
    let is_hex = |word: &str| word.bytes().all(|sign| sign.is_ascii_hexdigit());
    let is_uuid = words.windows(UUID.len()).any(|words| {
        let mut parts = words.iter().zip(UUID);
        parts.all(|(word, length)| word.len() == length && is_hex(word))
    });
    let is_long = |word: &str| {
        let turns = turns(word);
        (word.len() >= HEX_SIGNS_OF_ID && is_hex(word) && turns > 0)
            || (word.len() >= SIGNS_OF_ID && turns >= TURNS_OF_ID)
    };
    is_uuid || words.iter().any(|word| is_long(word)) || is_labelled(text)
}

/// How often a letter follows a digit or a digit a letter.
fn turns(word: &str) -> usize {
    let signs = word.as_bytes().windows(2);
    signs
        .filter(|pair| pair[0].is_ascii_digit() != pair[1].is_ascii_digit())
        .count()
}

/// `customer-4711`, `user4711`.
fn is_labelled(text: &str) -> bool {
    let text = text.to_ascii_lowercase();
    let mut label = "";
    let mut rest = text.as_str();
    while let Some(first) = rest.chars().next() {
        let is_kind: fn(char) -> bool = if first.is_ascii_digit() {
            |sign| sign.is_ascii_digit()
        } else if first.is_alphabetic() {
            char::is_alphabetic
        } else {
            |sign| !sign.is_ascii_digit() && !sign.is_alphabetic()
        };
        let end = rest.find(|sign| !is_kind(sign)).unwrap_or(rest.len());
        let (piece, after) = rest.split_at(end);
        rest = after;
        if first.is_ascii_digit() {
            if LABELS.contains(&label) && !is_year(piece) {
                return true;
            }
            label = "";
        } else if first.is_alphabetic() {
            label = piece;
        }
    }
    false
}
