// SPDX-License-Identifier: Apache-2.0
//! Until when somebody is away.

use time::Date;

use crate::dates::{Token, Written, date_at, is_word, tokens};

/// An answer of a program says it at its beginning.
const SIGNS_READ: usize = 4000;

/// The day after one of these words is the last one away.
const UNTIL: &[&str] = &[
    "until", "till", "til", "through", "thru", "bis", "jusqu", "hasta", "fino", "tot",
];
/// These name the last day only behind the first one: "from 23 December to 7 January".
const TO: &[&str] = &["to", "a", "au", "al", "all"];
const DASHES: [char; 3] = ['-', '–', '—'];
/// The day after one of these words is the first one away, when another day follows.
const SINCE: &[&str] = &[
    "from", "since", "between", "vom", "von", "seit", "ab", "du", "del", "desde", "dal", "dall",
    "van",
];
/// Somebody is there again.
const BACK: &[&str] = &[
    "back",
    "return",
    "returning",
    "returns",
    "available",
    "again",
    "resume",
    "reachable",
    "zurück",
    "wieder",
    "erreichbar",
    "zurückkehren",
    "rückkehr",
    "retour",
    "reviens",
    "reviendrai",
    "reprends",
    "reprendrai",
    "disponible",
    "nouveau",
    "vuelta",
    "regreso",
    "regresaré",
    "vuelvo",
    "volveré",
    "reincorporo",
    "incorporo",
    "nuevo",
    "ritorno",
    "torno",
    "tornerò",
    "rientro",
    "rientrerò",
    "disponibile",
    "nuovo",
    "terug",
    "weer",
    "bereikbaar",
];
const NOT: &[&str] = &[
    "not",
    "no",
    "nicht",
    "kein",
    "keine",
    "pas",
    "non",
    "ne",
    "niet",
    "geen",
    "without",
    "unavailable",
];
/// They stand between such a word and the date.
const SMALL: &[&str] = &[
    "the",
    "and",
    "including",
    "inclusive",
    "am",
    "zum",
    "zu",
    "einschließlich",
    "und",
    "mit",
    "dem",
    "den",
    "le",
    "el",
    "il",
    "l",
    "de",
    "en",
    "met",
    "on",
];
/// Words only English has. "Office" is one of them, and German has it too, so a single one proves nothing.
const ENGLISH: &[&str] = &[
    "the", "will", "until", "till", "through", "from", "back", "out", "away", "office", "return",
    "and", "my", "january", "february", "march", "june", "july", "october",
];
/// Words another language has and English does not. Words that also stand in names are left out, like "de" and "van".
const NOT_ENGLISH: &[&str] = &[
    "ich", "bin", "wir", "bis", "zum", "vom", "ab", "im", "dem", "und", "nicht", "wieder",
    "zurück", "je", "suis", "jusqu", "au", "nous", "serai", "estoy", "estaré", "hasta", "desde",
    "los", "sono", "sarò", "dal", "dall", "fino", "ik", "tot", "het", "een", "niet",
];
/// "all'8 gennaio": the short word before a number that begins with a vowel.
const SHORTENED: &[&str] = &["all", "dall", "dell", "l"];

/// The last day on which the person who wrote this is away. "Until 7 January" is the 7th, "back on 7 January" the 6th.
///
/// `sent` is the day on which the mail was written. Nothing when no day is named, when it is unclear which one is meant,
/// or when it is over.
pub fn away_until(text: &str, sent: Date) -> Option<Date> {
    let end = text
        .char_indices()
        .nth(SIGNS_READ)
        .map_or(text.len(), |(end, _)| end);
    let tokens = written_out(&tokens(text.get(..end)?));
    let of = |words: &[&str]| {
        tokens
            .iter()
            .filter(|token| is_word(Some(token), words))
            .count()
    };
    let is_english = of(ENGLISH) > of(NOT_ENGLISH);
    let days = named(&tokens, is_english);

    let mut last_days = Vec::new();
    let mut returns = Vec::new();
    for day in &days {
        let date = match day.role {
            Role::Last | Role::Return => day.date.next_from(sent)?,
            Role::Other => continue,
        };
        if day.role == Role::Last {
            last_days.push(date);
        } else {
            returns.push(date.previous_day()?);
        }
    }
    // Who comes back on a Monday is away until the Friday before, so the day of the return says more.
    let (first, others) = returns.split_first().or_else(|| last_days.split_first())?;
    let agree = others.iter().all(|day| day == first);
    let is_after = last_days.iter().all(|day| Some(*day) <= first.next_day());
    (agree && is_after && *first >= sent).then_some(*first)
}

/// The tokens with their short forms in full: Dutch "t/m" and "t.e.m." are "tot", and "all'8" is "all 8".
fn written_out(tokens: &[Token]) -> Vec<Token> {
    let is = |place: usize, word: &str| is_word(tokens.get(place), &[word]);
    let is_sign = |place: usize, sign: char| tokens.get(place) == Some(&Token::Sign(sign));
    let mut written = Vec::with_capacity(tokens.len());
    let mut place = 0;
    while let Some(token) = tokens.get(place) {
        let is_until = is(place, "t") && is_sign(place + 1, '/') && is(place + 2, "m");
        let is_until_and_with = is(place, "t")
            && is_sign(place + 1, '.')
            && is(place + 2, "e")
            && is_sign(place + 3, '.')
            && is(place + 4, "m");
        if is_until || is_until_and_with {
            written.push(Token::Word("tot".to_owned()));
            place += if is_until { 3 } else { 5 };
            place += usize::from(is_until_and_with && is_sign(place, '.'));
            continue;
        }
        written.push(token.clone());
        place += 1;
        let is_apostrophe = is_sign(place, '\'') || is_sign(place, '’');
        let is_before_number = matches!(tokens.get(place + 1), Some(Token::Number(..)));
        place += usize::from(is_word(Some(token), SHORTENED) && is_apostrophe && is_before_number);
    }
    written
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    /// The last day away.
    Last,
    /// The first day back.
    Return,
    Other,
}

struct Named {
    date: Written,
    role: Role,
}

/// The dates of a text and what they say about the absence.
fn named(tokens: &[Token], is_english: bool) -> Vec<Named> {
    let mut named = Vec::new();
    for Sentence { tokens, days } in sentences(tokens, is_english) {
        let is_back = says_back(tokens);
        let since = |place: usize| {
            place
                .checked_sub(1)
                .and_then(|before| days.get(before))
                .map_or(0, |day| day.end)
        };
        let words =
            |place: usize, day: &Day| tokens.get(since(place)..day.start).unwrap_or_default();
        let ends: Vec<_> = days
            .iter()
            .enumerate()
            .map(|(place, day)| is_end(words(place, day), place > 0))
            .collect();
        for (place, day) in days.iter().enumerate() {
            let near = near(words(place, day)).map(|(_, near)| near);
            let next = ends.get(place + 1);
            let is_begin = next.is_some_and(|next| *next || is_word(near, SINCE));
            let role = match ends.get(place) {
                Some(true) => Role::Last,
                _ if is_back && !is_begin => Role::Return,
                _ => Role::Other,
            };
            named.push(Named {
                date: day.date,
                role,
            });
        }
    }
    named
}

/// Whether the date behind these words is the last day of a time. It follows the first day, or nothing.
fn is_end(words: &[Token], follows_day: bool) -> bool {
    if words
        .iter()
        .rev()
        .take(4)
        .any(|token| is_word(Some(token), UNTIL))
    {
        return true;
    }
    let Some((place, near)) = near(words) else {
        return false;
    };
    let joins =
        is_word(Some(near), TO) || matches!(near, Token::Sign(sign) if DASHES.contains(sign));
    let before = place.checked_sub(1).and_then(|before| words.get(before));
    joins && ((follows_day && place == 0) || matches!(before, Some(Token::Number(..))))
}

/// The word that leads to a date, and its place.
fn near(words: &[Token]) -> Option<(usize, &Token)> {
    words
        .iter()
        .enumerate()
        .rev()
        .find(|(_, token)| !is_word(Some(token), SMALL))
}

struct Sentence<'a> {
    tokens: &'a [Token],
    days: Vec<Day>,
}

/// A date and the tokens it stands on.
struct Day {
    date: Written,
    start: usize,
    end: usize,
}

/// Sentences end at a full stop that belongs to no date, or at a comma behind which a new thought begins.
fn sentences(tokens: &[Token], is_english: bool) -> Vec<Sentence<'_>> {
    let mut sentences = Vec::new();
    let (mut first, mut place) = (0, 0);
    let mut days: Vec<Day> = Vec::new();
    while let Some(token) = tokens.get(place) {
        let before = place.checked_sub(1).and_then(|before| tokens.get(before));
        let is_day = |found: &crate::dates::Found| {
            !found.is_bare()
                || is_word(
                    before,
                    &[
                        "the", "den", "dem", "le", "el", "il", "l", "al", "all", "au", "de",
                    ],
                )
        };
        let found = tokens
            .get(place..)
            .and_then(|rest| date_at(rest, is_english))
            .filter(is_day);
        if let Some(found) = found {
            let start = place - first;
            days.push(Day {
                date: found.date,
                start,
                end: start + found.length,
            });
            place += found.length;
            continue;
        }
        place += 1;
        if matches!(token, Token::Sign('.' | '!' | '?' | ';')) {
            let tokens = tokens.get(first..place).unwrap_or_default();
            sentences.push(Sentence {
                tokens,
                days: std::mem::take(&mut days),
            });
            first = place;
        }
    }
    sentences.push(Sentence {
        tokens: tokens.get(first..).unwrap_or_default(),
        days,
    });
    sentences
}

/// Whether the words say that somebody is there again, and do not deny it.
fn says_back(tokens: &[Token]) -> bool {
    tokens.iter().enumerate().any(|(place, token)| {
        let before = tokens.get(..place).unwrap_or_default().iter().rev().take(4);
        is_word(Some(token), BACK) && !before.clone().any(|token| is_word(Some(token), NOT))
    })
}
