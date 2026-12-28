// SPDX-License-Identifier: Apache-2.0
//! How a person can be reached: addresses, handles, links to a profile, numbers of phones and streets.

use std::ops::Range;

/// Parts of a web address behind which the name of a member stands.
const MEMBERS: &[&str] = &[
    "in", "u", "user", "users", "profile", "profiles", "member", "members", "author", "authors",
];
/// Places where the name of a member stands directly behind the host.
const MEMBER_HOSTS: &[&str] = &[
    "instagram.com",
    "facebook.com",
    "twitter.com",
    "x.com",
    "tiktok.com",
    "github.com",
    "gitlab.com",
    "t.me",
    "twitch.tv",
];
/// Of these only an address without a second part: with one it is a repository.
const CODE_HOSTS: &[&str] = &["github.com", "gitlab.com"];
/// `issue#1234` is no person.
const NUMBERED: &[&str] = &[
    "issue",
    "ticket",
    "bug",
    "order",
    "pr",
    "nr",
    "no",
    "bestellung",
    "pedido",
];
const AT: &[&str] = &["at", "\u{e4}t", "arroba"];
const DOT: &[&str] = &["dot", "punkt", "punto"];
/// Before a number of a phone.
const CALLS: &[&str] = &[
    "call",
    "phone",
    "tel",
    "telephone",
    "mobile",
    "cell",
    "landline",
    "text",
    "whatsapp",
    "telefon",
    "telefonnummer",
    "handy",
    "mobil",
    "festnetz",
    "anrufen",
    "ruf",
    "ruft",
    "llama",
    "llamad",
    "tel\u{e9}fono",
    "telefono",
    "m\u{f3}vil",
    "movil",
    "fijo",
    "fax",
    "liga",
    "ligue",
    "liguem",
    "telemovel",
    "telem\u{f3}vel",
    "telefone",
    "ll\u{e1}mame",
    "ligar",
    "llamar",
];
const STREET_ENDS: &[&str] = &[
    "stra\u{df}e",
    "strasse",
    "str",
    "gasse",
    "weg",
    "platz",
    "allee",
    "ufer",
    "damm",
];
/// `Am M\u{fc}hlbach 3`: a street when the number ends the phrase.
const AT_STREETS: &[&str] = &[
    "am", "im", "zum", "zur", "auf der", "an der", "in der", "auf dem",
];
/// Behind the same words these are a day.
const DAYS: &[&str] = &[
    "januar",
    "februar",
    "m\u{e4}rz",
    "april",
    "mai",
    "juni",
    "juli",
    "august",
    "september",
    "oktober",
    "november",
    "dezember",
    "montag",
    "dienstag",
    "mittwoch",
    "donnerstag",
    "freitag",
    "samstag",
    "sonntag",
];
const STREETS: &[&str] = &[
    "street",
    "st",
    "road",
    "rd",
    "lane",
    "ln",
    "avenue",
    "ave",
    "drive",
    "court",
    "close",
    "square",
    "way",
    "row",
    "terrace",
    "boulevard",
    "blvd",
    "crescent",
    "grove",
    "mews",
];
const STREETS_BEFORE: &[&str] = &[
    "calle",
    "c/",
    "avenida",
    "avda",
    "av",
    "plaza",
    "paseo",
    "camino",
    "ronda",
    "rua",
    "r\u{fa}a",
    "travessa",
    "pra\u{e7}a",
    "largo",
    "estrada",
];

/// A spelled address has at most so many dots.
const MOST_DOTS: usize = 5;
/// How far before a number the word stands that asks to call it, in signs.
const CALL_STANDS_NEAR: usize = 60;

/// A part of the text between two spaces, without the signs around it.
struct Chunk<'a> {
    text: &'a str,
    from: usize,
    to: usize,
}

pub(super) fn find(text: &str) -> Vec<Range<usize>> {
    let chunks = chunks(text);
    let mut cuts = phones(text);
    for (place, chunk) in chunks.iter().enumerate() {
        let addresses = addresses(chunk.text).into_iter();
        cuts.extend(addresses.map(|part| chunk.from + part.start..chunk.from + part.end));
        cuts.extend(spelled_address(&chunks, place));
        cuts.extend(street(&chunks, place));
        cuts.extend(street_at(text, &chunks, place));
    }
    cuts
}

fn chunks(text: &str) -> Vec<Chunk<'_>> {
    let start = text.as_ptr() as usize;
    let around = |sign: char| !sign.is_alphanumeric() && !"@/~_+".contains(sign);
    text.split_whitespace()
        .map(|whole| {
            let core = whole.trim_start_matches(around);
            let from = core.as_ptr() as usize - start;
            let core = core.trim_end_matches(|sign| around(sign) || "@/~+".contains(sign));
            Chunk {
                text: core,
                from,
                to: from + core.len(),
            }
        })
        .collect()
}

/// The e-mail addresses, handles and names of members in a chunk.
fn addresses(chunk: &str) -> Vec<Range<usize>> {
    let is_link = chunk.contains("://") || chunk.starts_with("www.") || is_host_with_path(chunk);
    let mut found = around_at_signs(chunk, is_link);
    if is_link {
        found.extend(member_of_link(chunk));
    } else if is_spelled_at(chunk) || is_member(chunk) || is_numbered_name(chunk) {
        found.push(0..chunk.len());
    }
    found
}

/// What stands around each `@`, up to a sign that is part of no address.
fn around_at_signs(chunk: &str, is_link: bool) -> Vec<Range<usize>> {
    let ends = |sign: char| ",;:()<>\"=/?&#[]{}|".contains(sign);
    let mut found = Vec::new();
    let (mut from, mut to) = (0, 0);
    for (at, _) in chunk.match_indices(['@', '\u{ff20}']) {
        // Another one in the same address.
        if at < to {
            continue;
        }
        from = chunk[to..at]
            .rfind(ends)
            .map_or(from, |place| to + place + 1);
        let behind = &chunk[at..];
        let end = behind.find(|sign| ends(sign) || matches!(sign, '\'' | '\u{2019}'));
        to = at + end.unwrap_or(behind.len());
        let is_name = chunk[at..to].contains(char::is_alphabetic);
        // `@ovens/control` is a package.
        let after = chunk[to..].strip_prefix('/');
        let is_package = !is_link
            && from == at
            && after.is_some_and(|name| name.starts_with(char::is_alphanumeric));
        if is_name && !is_package {
            found.push(from..to);
        }
    }
    found
}

/// `ovens.example/prices`
fn is_host_with_path(chunk: &str) -> bool {
    let host = chunk.split_once('/').map(|(host, _)| host);
    host.is_some_and(|host| host.contains('.') && !host.contains('@') && !host.ends_with('.'))
}

/// `anna(at)example.com`
fn is_spelled_at(chunk: &str) -> bool {
    let lower = chunk.to_lowercase();
    ["(at)", "[at]", "{at}", "%40"]
        .iter()
        .any(|at| lower.contains(at))
}

/// `u/anna`
fn is_member(chunk: &str) -> bool {
    let name = chunk.strip_prefix('/').unwrap_or(chunk).strip_prefix("u/");
    name.is_some_and(|name| name.len() > 2 && !name.contains('/'))
}

/// `anna#4821`
fn is_numbered_name(chunk: &str) -> bool {
    chunk.split_once('#').is_some_and(|(name, number)| {
        let is_number = number.len() == 4 && number.chars().all(|sign| sign.is_ascii_digit());
        let is_name = name.len() > 1 && name.contains(char::is_alphabetic);
        is_number && is_name && !NUMBERED.contains(&name.to_lowercase().as_str())
    })
}

/// The name of a member in a web address.
fn member_of_link(link: &str) -> Option<Range<usize>> {
    let host = link.find("://").map_or(0, |place| place + 3);
    let mut parts = Vec::new();
    let mut from = host;
    for part in link[host..].split(['/', '?', '#']) {
        parts.push((from, part));
        from += part.len() + 1;
    }
    let range = |(from, part): (usize, &str)| (!part.is_empty()).then(|| from..from + part.len());
    let name = parts[0].1.to_lowercase();
    let name = name.strip_prefix("www.").unwrap_or(&name);
    let behind_word = parts.windows(2).skip(1);
    let mut behind_word =
        behind_word.filter(|pair| MEMBERS.contains(&pair[0].1.to_lowercase().as_str()));
    if let Some(pair) = behind_word.next() {
        return range(pair[1]);
    }
    if let Some(home) = parts.iter().skip(1).find(|(_, part)| part.starts_with('~')) {
        return range(*home);
    }
    let has_more = parts.get(2).is_some_and(|(_, part)| !part.is_empty());
    let is_member = MEMBER_HOSTS.contains(&name) && !(has_more && CODE_HOSTS.contains(&name));
    parts
        .get(1)
        .filter(|_| is_member)
        .and_then(|part| range(*part))
}

/// `anna (at) example (dot) com` and `anna at example dot com`.
fn spelled_address(chunks: &[Chunk<'_>], place: usize) -> Option<Range<usize>> {
    let is_one_of = |place: usize, words: &[&str]| {
        let chunk = chunks.get(place);
        chunk.is_some_and(|chunk| words.contains(&chunk.text.to_lowercase().as_str()))
    };
    if !is_one_of(place, AT) {
        return None;
    }
    let before = chunks.get(place.checked_sub(1)?)?;
    let after = chunks.get(place + 1)?;
    let is_in_brackets = chunks[place].from > before.to + 1 && after.from > chunks[place].to + 1;
    let mut last = place + 1;
    let most = (place + 1 + 2 * MOST_DOTS).min(chunks.len() - 1);
    while last + 2 <= most && is_one_of(last + 1, DOT) {
        last += 2;
    }
    let is_spelled = last > place + 1 || (is_in_brackets && after.text.contains('.'));
    is_spelled.then(|| before.from..chunks[last].to)
}

/// `Lindenstraße 14`, `14 Mill Lane` or `Calle del Olmo 14`.
fn street(chunks: &[Chunk<'_>], place: usize) -> Option<Range<usize>> {
    let chunk = &chunks[place];
    let lower = chunk.text.to_lowercase();
    let is_capital = |text: &str| text.starts_with(char::is_uppercase);
    let next = |ahead: usize| chunks.get(place + ahead);

    let is_german = STREET_ENDS
        .iter()
        .any(|end| lower.strip_suffix(end).is_some_and(|name| name.len() > 2));
    if is_german && is_capital(chunk.text) {
        let number = next(1).filter(|number| is_house(number.text))?;
        return Some(chunk.from..number.to);
    }
    if is_house(chunk.text) {
        let names =
            (1..=3).take_while(|ahead| next(*ahead).is_some_and(|name| is_capital(name.text)));
        let last = names
            .filter(|ahead| *ahead > 1)
            .filter_map(next)
            .find(|name| STREETS.contains(&name.text.to_lowercase().as_str()))?;
        return Some(chunk.from..last.to);
    }
    if STREETS_BEFORE.contains(&lower.as_str()) && next(1).is_some() {
        let number = (2..=6)
            .filter_map(next)
            .find(|number| is_house(number.text))?;
        return Some(chunk.from..number.to);
    }
    None
}

/// `Am M\u{fc}hlbach 3,` and `An der Alster 12.`
fn street_at(text: &str, chunks: &[Chunk<'_>], place: usize) -> Option<Range<usize>> {
    let from = &chunks[place];
    if !from.text.starts_with(char::is_uppercase) {
        return None;
    }
    let one = from.text.to_lowercase();
    let next = chunks.get(place + 1)?;
    let two = format!("{one} {}", next.text.to_lowercase());
    let name = if AT_STREETS.contains(&one.as_str()) {
        place + 1
    } else if AT_STREETS.contains(&two.as_str()) {
        place + 2
    } else {
        return None;
    };
    let (name, number) = (chunks.get(name)?, chunks.get(name + 1)?);
    let is_name = name.text.starts_with(char::is_uppercase)
        && !DAYS.contains(&name.text.to_lowercase().as_str());
    let behind = text[number.to..].chars().next();
    let ends = behind.is_none_or(|sign| ",.;)\n\r".contains(sign));
    (is_name && is_house(number.text) && ends).then_some(from.from..number.to)
}

/// The number of a house: `14` or `14b`.
fn is_house(text: &str) -> bool {
    let digits = text.trim_end_matches(|sign: char| sign.is_ascii_lowercase());
    let is_number = !digits.is_empty() && digits.chars().all(|sign| sign.is_ascii_digit());
    is_number && digits.len() <= 4 && text.len() - digits.len() <= 1
}

fn phones(text: &str) -> Vec<Range<usize>> {
    let mut phones = Vec::new();
    let mut at = 0;
    while let Some(found) =
        text[at..].find(|sign: char| sign.is_ascii_digit() || "+(".contains(sign))
    {
        let from = at + found;
        let number = Number::read(&text[from..]);
        let to = from + number.length;
        let before = text[..from].chars().next_back();
        let after = text[to..].chars().next();
        let is_part = |sign: Option<char>| {
            sign.is_some_and(|sign| sign.is_alphanumeric() || "_#=".contains(sign))
        };
        if !is_part(before) && !is_part(after) && number.is_phone(&text[..from]) {
            phones.push(from..to);
        }
        at = to;
    }
    phones
}

/// Groups of digits with one or two signs between them.
struct Number<'a> {
    text: &'a str,
    length: usize,
    groups: Vec<&'a str>,
}

impl<'a> Number<'a> {
    fn read(text: &'a str) -> Self {
        let mut groups = Vec::new();
        let mut length = 0;
        let mut signs = text.char_indices().take(3);
        let begins = signs.find(|(_, sign)| !"+(".contains(*sign));
        let mut begins = begins.map_or(text.len(), |(place, _)| place);
        while text[begins..].starts_with(|sign: char| sign.is_ascii_digit()) {
            let rest = &text[begins..];
            let end = rest.find(|sign: char| !sign.is_ascii_digit());
            let end = begins + end.unwrap_or(rest.len());
            groups.push(&text[begins..end]);
            length = end;
            let between = text[end..].char_indices().take(4);
            let digit = between
                .take_while(|(_, sign)| {
                    sign.is_ascii_digit() || " -./()\u{a0}\u{2011}".contains(*sign)
                })
                .find(|(_, sign)| sign.is_ascii_digit());
            let Some((next, _)) = digit else {
                break;
            };
            begins = end + next;
        }
        Self {
            text: &text[..length],
            // At least the sign that was found, so that the search goes on behind it.
            length: length.max(text.chars().next().map_or(0, char::len_utf8)),
            groups,
        }
    }

    fn is_phone(&self, before: &str) -> bool {
        let digits: usize = self.groups.iter().map(|group| group.len()).sum();
        let lengths: Vec<usize> = self.groups.iter().map(|group| group.len()).collect();
        let is_date = matches!(lengths[..], [2, 2, 4 | 2] | [4, 2, 2]);
        if !(6..=15).contains(&digits) || is_date {
            return false;
        }
        let text = self.text;
        if text.starts_with('+') || text.starts_with("(+") {
            return digits >= 8;
        }
        let has_dots = text.contains('.');
        let is_long = digits >= 7;
        if is_long && (text.starts_with('(') || (text.starts_with('0') && !text.starts_with("0.")))
        {
            return true;
        }
        let is_grouped = match lengths[..] {
            [3, 4] => text.contains('-'),
            [3, 3, 4] | [2, 2, 2, 2, 2] | [3, 2, 2, 2] => true,
            // Three groups of three are a large number too, such as 100 000 000 or 123.456.789.
            [3, 3, 3] => !has_dots && self.groups[1..].iter().any(|group| *group != "000"),
            _ => false,
        };
        is_grouped || (!has_dots && follows_call(before))
    }
}

/// Whether one of the last three words before a number asks to call it.
fn follows_call(before: &str) -> bool {
    let near = before.char_indices().rev().take(CALL_STANDS_NEAR).last();
    let near = &before[near.map_or(0, |(place, _)| place)..];
    let words = near.rsplit(|sign: char| !sign.is_alphabetic());
    let mut words = words.filter(|word| !word.is_empty()).take(3);
    words.any(|word| CALLS.contains(&word.to_lowercase().as_str()))
}
