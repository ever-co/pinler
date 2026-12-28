// SPDX-License-Identifier: Apache-2.0
//! Dates as people write them, in English, German, French, Spanish, Italian and Dutch.

use time::{Date, Duration, Month, Weekday};

/// A date without a year means the next one, but not one in the past that comes again in a year.
const FARTHEST: Duration = Duration::days(270);
const FARTHEST_WITH_YEAR: Duration = Duration::days(3 * 366);

/// The names of the months. A name counts when it begins with one of these, so short forms are found too.
const MONTHS: [(Month, &[&str]); 12] = [
    (Month::January, &["jan", "ene", "gen"]),
    (Month::February, &["feb", "fév", "fev"]),
    (Month::March, &["mar", "mär", "mrz", "maa", "mrt"]),
    (Month::April, &["apr", "avr", "abr"]),
    (Month::May, &["may", "mai", "mag", "mei", "mayo"]),
    (Month::June, &["jun", "juin", "giu"]),
    (Month::July, &["jul", "juil", "lug"]),
    (Month::August, &["aug", "aoû", "aou", "ago"]),
    (Month::September, &["sep", "set"]),
    (Month::October, &["oct", "okt", "ott"]),
    (Month::November, &["nov"]),
    (Month::December, &["dec", "déc", "dez", "dic"]),
];
/// Whole names of months, so that "march" is one and "marketing" is none.
const LONG_MONTHS: &str = " january february march april may june july august september october november december \
    januar februar märz mai juni juli oktober dezember \
    janvier février fevrier mars avril juin juillet août aout septembre octobre novembre décembre \
    enero febrero marzo abril mayo junio julio agosto septiembre setiembre octubre noviembre diciembre \
    gennaio febbraio aprile maggio giugno luglio settembre ottobre dicembre \
    januari februari maart mei augustus \
    jan feb fév mar mär mrz mrt apr avr abr may jun jul juil aug ago aoû sep sept oct okt ott nov dec déc dez dic \
    ene gen mag giu lug ";
const WEEKDAYS: [(Weekday, &[&str]); 7] = [
    (
        Weekday::Monday,
        &["monday", "montag", "lundi", "lunes", "lunedì", "maandag"],
    ),
    (
        Weekday::Tuesday,
        &[
            "tuesday", "dienstag", "mardi", "martes", "martedì", "dinsdag",
        ],
    ),
    (
        Weekday::Wednesday,
        &[
            "wednesday",
            "mittwoch",
            "mercredi",
            "miércoles",
            "mercoledì",
            "woensdag",
        ],
    ),
    (
        Weekday::Thursday,
        &[
            "thursday",
            "donnerstag",
            "jeudi",
            "jueves",
            "giovedì",
            "donderdag",
        ],
    ),
    (
        Weekday::Friday,
        &[
            "friday", "freitag", "vendredi", "viernes", "venerdì", "vrijdag",
        ],
    ),
    (
        Weekday::Saturday,
        &[
            "saturday",
            "samstag",
            "sonnabend",
            "samedi",
            "sábado",
            "sabato",
            "zaterdag",
        ],
    ),
    (
        Weekday::Sunday,
        &[
            "sunday", "sonntag", "dimanche", "domingo", "domenica", "zondag",
        ],
    ),
];
/// What stands behind the number of a day.
const ENDINGS: &[&str] = &["st", "nd", "rd", "th", "er", "e", "º", "°"];
/// Words behind a number that make an hour or an amount of it.
const NO_DAYS: &[&str] = &[
    "am",
    "pm",
    "uhr",
    "h",
    "uur",
    "heures",
    "horas",
    "ore",
    "hours",
    "days",
    "tage",
    "tagen",
    "jours",
    "días",
    "giorni",
    "dagen",
    "weeks",
    "wochen",
    "semaines",
    "semanas",
    "settimane",
    "weken",
    "months",
    "monate",
    "people",
    "times",
];

/// A piece of a text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Token {
    /// In small letters.
    Word(String),
    /// A number with its digits.
    Number(u16, usize),
    Sign(char),
}

/// The words, numbers and signs of a text.
pub(crate) fn tokens(text: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let is_kind: fn(char) -> bool = if first.is_ascii_digit() {
            |sign| sign.is_ascii_digit()
        } else if first.is_alphabetic() {
            char::is_alphabetic
        } else {
            |_| false
        };
        let end = rest
            .find(|sign: char| !is_kind(sign))
            .unwrap_or(rest.len())
            .max(first.len_utf8());
        let (piece, after) = rest.split_at(end);
        rest = after;
        if first.is_ascii_digit() {
            tokens.push(Token::Number(
                piece.parse().unwrap_or(u16::MAX),
                piece.len(),
            ));
        } else if first.is_alphabetic() {
            tokens.push(Token::Word(piece.to_lowercase()));
        } else if !first.is_whitespace() {
            tokens.push(Token::Sign(first));
        } else if piece == "\n"
            && after
                .trim_start_matches([' ', '\t', '\r'])
                .starts_with('\n')
        {
            // An empty line ends a sentence.
            tokens.push(Token::Sign('.'));
        }
    }
    tokens
}

/// A date in a text, and how many tokens it takes.
pub(crate) struct Found {
    pub(crate) date: Written,
    pub(crate) length: usize,
}

impl Found {
    /// A number alone can be anything. It needs a word in front that makes it a day.
    pub(crate) fn is_bare(&self) -> bool {
        self.length == 1 && matches!(self.date, Written::Day { month: None, .. })
    }
}

/// A date as it is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Written {
    Day {
        day: u8,
        month: Option<Month>,
        year: Option<i32>,
    },
    Weekday(Weekday),
    /// Day and month can stand in either order: `7/1`.
    Unclear,
}

impl Written {
    /// The first such date from this day on. Nothing when there is none in the near future.
    pub(crate) fn next_from(self, today: Date) -> Option<Date> {
        let is_near = |date: &Date, limit| (Duration::ZERO..=limit).contains(&(*date - today));
        match self {
            Self::Unclear => None,
            // Nobody calls today by its name.
            Self::Weekday(weekday) => {
                let mut days =
                    std::iter::successors(today.next_day(), |day| day.next_day()).take(7);
                days.find(|date| date.weekday() == weekday)
            }
            Self::Day {
                day,
                month: Some(month),
                year: Some(year),
            } => {
                let date = Date::from_calendar_date(year, month, day).ok();
                date.filter(|date| is_near(date, FARTHEST_WITH_YEAR))
            }
            Self::Day {
                day,
                month: Some(month),
                year: None,
            } => {
                let years = [today.year(), today.year() + 1].into_iter();
                let mut dates =
                    years.filter_map(|year| Date::from_calendar_date(year, month, day).ok());
                dates.find(|date| is_near(date, FARTHEST))
            }
            Self::Day {
                day, month: None, ..
            } => {
                let mut days = std::iter::successors(Some(today), |day| day.next_day()).take(62);
                days.find(|date| date.day() == day)
            }
        }
    }
}

/// The date that begins with the first of these tokens.
pub(crate) fn date_at(tokens: &[Token], is_english: bool) -> Option<Found> {
    let found = |date, length| Some(Found { date, length });
    match tokens {
        [Token::Word(word), rest @ ..] => {
            if let Some(weekday) = weekday(word) {
                // A date behind the day of the week says it more exactly.
                let comma = usize::from(matches!(rest.first(), Some(Token::Sign(',' | '.'))));
                let skipped = comma
                    + usize::from(is_word(
                        rest.get(comma),
                        &["the", "dem", "den", "le", "el", "il", "de"],
                    ));
                let exact = date_at(rest.get(skipped..)?, is_english);
                let exact = exact.filter(|exact| !matches!(exact.date, Written::Weekday(_)));
                return exact.map_or_else(
                    || found(Written::Weekday(weekday), 1),
                    |exact| found(exact.date, exact.length + skipped + 1),
                );
            }
            // January 7th, 2027. In other languages "mar. 7" is a Tuesday.
            let month = month(word).filter(|_| is_english)?;
            let dot = usize::from(rest.first() == Some(&Token::Sign('.')));
            let day = day(rest.get(dot)?)?;
            let end = dot + 1 + usize::from(is_word(rest.get(dot + 1), ENDINGS));
            let (year, length) = year(rest.get(end..)?);
            found(
                Written::Day {
                    day,
                    month: Some(month),
                    year,
                },
                1 + end + length,
            )
        }
        // 2027-01-07
        [
            Token::Number(year, 4),
            Token::Sign('-'),
            Token::Number(month, 2),
            Token::Sign('-'),
            day_token,
            ..,
        ] => {
            let month = Month::try_from(u8::try_from(*month).ok()?).ok()?;
            let day = day(day_token)?;
            found(
                Written::Day {
                    day,
                    month: Some(month),
                    year: Some((*year).into()),
                },
                5,
            )
        }
        [
            Token::Number(first, 1..=2),
            Token::Sign(sign @ ('.' | '/' | '-')),
            Token::Number(second, 1..=2),
            rest @ ..,
        ] => in_numbers(*first, *sign, *second, rest, is_english),
        [first, rest @ ..] => {
            let day = day(first)?;
            let is_ending = is_word(rest.first(), ENDINGS)
                || rest.first() == Some(&Token::Sign('°'))
                || (!is_english && rest.first() == Some(&Token::Sign('.')));
            let mut place = usize::from(is_ending);
            place += usize::from(is_word(rest.get(place), &["of", "de", "di"]));
            if let Some(month) = rest.get(place).and_then(|token| {
                if let Token::Word(word) = token {
                    month(word)
                } else {
                    None
                }
            }) {
                place += 1 + usize::from(rest.get(place + 1) == Some(&Token::Sign('.')));
                let (year, length) = year(rest.get(place..)?);
                return found(
                    Written::Day {
                        day,
                        month: Some(month),
                        year,
                    },
                    1 + place + length,
                );
            }
            let is_amount = is_word(rest.first(), NO_DAYS)
                || matches!(rest.first(), Some(Token::Sign(':' | '%' | '-' | '–')));
            let length = 1 + usize::from(is_ending);
            (!is_amount).then_some(Found {
                date: Written::Day {
                    day,
                    month: None,
                    year: None,
                },
                length,
            })
        }
        [] => None,
    }
}

/// 07.01.2027, 7/1/27, 07.01.
fn in_numbers(
    first: u16,
    sign: char,
    second: u16,
    rest: &[Token],
    is_english: bool,
) -> Option<Found> {
    let (year, mut length) = match rest {
        [Token::Sign(again), Token::Number(year, 4), ..] if *again == sign => {
            (Some(i32::from(*year)), 5)
        }
        [Token::Sign(again), Token::Number(year, 2), ..] if *again == sign => {
            (Some(2000 + i32::from(*year)), 5)
        }
        _ => (None, 3),
    };
    let is_hour = sign == '.' && is_word(rest.first(), NO_DAYS);
    if is_hour || (sign == '-' && year.is_none()) {
        return None;
    }
    length += usize::from(year.is_none() && sign == '.' && rest.first() == Some(&Token::Sign('.')));
    let as_date = |day: u16, month: u16| {
        let day = u8::try_from(day)
            .ok()
            .filter(|day| (1..=31).contains(day))?;
        let month = Month::try_from(u8::try_from(month).ok()?).ok()?;
        Some(Written::Day {
            day,
            month: Some(month),
            year,
        })
    };
    // English is written in both orders. The other languages put the day first.
    let date = match (as_date(first, second), as_date(second, first)) {
        (Some(left), Some(right)) if is_english && sign != '.' && left != right => Written::Unclear,
        (Some(date), _) => date,
        (None, Some(date)) if is_english => date,
        (None, _) => return None,
    };
    Some(Found { date, length })
}

fn day(token: &Token) -> Option<u8> {
    let Token::Number(number, 1..=2) = token else {
        return None;
    };
    u8::try_from(*number)
        .ok()
        .filter(|day| (1..=31).contains(day))
}

/// A year behind a month, and the tokens it takes.
fn year(rest: &[Token]) -> (Option<i32>, usize) {
    let skipped = usize::from(
        rest.first() == Some(&Token::Sign(',')) || is_word(rest.first(), &["de", "del"]),
    );
    match rest.get(skipped) {
        Some(Token::Number(year, 4)) => (Some((*year).into()), skipped + 1),
        _ => (None, 0),
    }
}

fn month(word: &str) -> Option<Month> {
    if !LONG_MONTHS.contains(&format!(" {word} ")) {
        return None;
    }
    let begins = |starts: &[&str]| starts.iter().any(|start| word.starts_with(start));
    MONTHS
        .iter()
        .find(|(_, starts)| begins(starts))
        .map(|(month, _)| *month)
}

fn weekday(word: &str) -> Option<Weekday> {
    WEEKDAYS
        .iter()
        .find(|(_, names)| names.contains(&word))
        .map(|(weekday, _)| *weekday)
}

pub(crate) fn is_word(token: Option<&Token>, words: &[&str]) -> bool {
    matches!(token, Some(Token::Word(word)) if words.contains(&word.as_str()))
}
