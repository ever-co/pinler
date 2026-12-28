// SPDX-License-Identifier: Apache-2.0
//! The sentences a person reads.

use std::fmt::Write as _;

use time::Date;

use crate::verdict::{Counted, Letter, State, Text, Verdict};

impl Verdict {
    /// What a person reads about it, with the numbers it rests on.
    #[must_use]
    pub fn words(&self) -> String {
        match &self.state {
            State::Waits if self.is_of_pages() => "Not shown yet.".to_owned(),
            State::Waits => "Not sent yet.".to_owned(),
            State::TooEarly { looks_on } => self.too_early(*looks_on),
            State::Better { text, next, chance } => self.better(*text, *next, *chance),
            State::NoDifference {
                highest,
                worse,
                widest,
                chance,
            } => self.no_difference(*highest, worse, *widest, *chance),
            State::Stopped => self.stopped(),
        }
    }

    fn too_early(&self, looks_on: Option<Date>) -> String {
        let planned = number(self.planned.into());
        let mut words = "Too early to say. ".to_owned();
        for (place, (letter, text)) in self.texts.iter().enumerate() {
            let did = if place == 0 { self.did() } else { "" };
            let sign = if place + 1 < self.texts.len() {
                ", "
            } else {
                ". "
            };
            let _ = write!(words, "{letter}: {}{did}{sign}", of(*text));
        }
        let day = looks_on.map(|day| self.day(day));
        let has_its_people = self
            .texts
            .iter()
            .all(|(_, text)| text.people >= self.planned);
        let each = if self.is_of_pages() {
            format!("each was shown {planned} times")
        } else {
            format!("each has {planned}")
        };
        let when = match (day, has_its_people) {
            (Some(day), true) => {
                format!("Each has its {planned}. We look {day}, two days after the last mail.")
            }
            (Some(day), false) => format!("We look when {each}, at this pace {day}."),
            (None, _) => format!("We look when {each}."),
        };
        words + &when
    }

    fn better(&self, best: Letter, next: Letter, chance: f64) -> String {
        let others: Vec<_> = self
            .texts
            .iter()
            .filter(|(letter, _)| *letter != best)
            .collect();
        let than = match others.as_slice() {
            [_] => String::new(),
            _ => format!(
                " than {}",
                list(others.iter().map(|(letter, _)| *letter), "and")
            ),
        };
        let mut words = format!("{best} did better{than}. ");
        for (_, text) in self.texts.iter().filter(|(letter, _)| *letter == best) {
            let of = of(*text);
            let _ = if self.is_of_pages() {
                write!(words, "It was filled in {of} times it was shown")
            } else {
                write!(words, "{of} people{} in {best}", self.did())
            };
        }
        for (letter, text) in &others {
            let of = of(*text);
            let _ = if self.is_of_pages() {
                write!(words, ", {letter} {of}")
            } else {
                write!(words, ", {of} in {letter}")
            };
        }
        let both = if others.len() == 1 {
            "both".to_owned()
        } else {
            format!("{} and {}", best.min(next), best.max(next))
        };
        let times = (1_u8..5)
            .find(|times| chance < f64::from(*times) / 100.0)
            .unwrap_or(5);
        let _ = write!(
            words,
            ". If {both} were equally good, a gap this wide would come up in fewer than {times} of 100 comparisons."
        );
        words
    }

    fn no_difference(
        &self,
        highest: Letter,
        worse: &[Letter],
        widest: Letter,
        chance: f64,
    ) -> String {
        let numbers: Vec<_> = self
            .texts
            .iter()
            .map(|(letter, text)| format!("{letter}: {}", of(*text)))
            .collect();
        let numbers = numbers.join(", ");
        let is_equal = |letter: &Letter| !worse.contains(letter);
        let equal = || {
            self.texts
                .iter()
                .map(|(letter, _)| *letter)
                .filter(is_equal)
        };
        if !worse.is_empty() {
            let worse = list(worse.iter().copied(), "and");
            return format!(
                "{worse} did worse than {highest}. Between {} there is no difference we can show. {numbers}. Use {}.",
                list(equal(), "and"),
                list(equal(), "or"),
            );
        }
        let mut words = format!("No difference we can show. {numbers}. ");
        let shares = |one: Text, two: Text| u64::from(one.did) * u64::from(two.people);
        let is_same = self
            .texts
            .windows(2)
            .all(|pair| shares(pair[0].1, pair[1].1) == shares(pair[1].1, pair[0].1));
        if is_same {
            return words + "They did equally well. Use the one you like.";
        }
        if self.texts.len() == 2 {
            words += "A gap like this";
        } else {
            let (one, two) = (highest.min(widest), highest.max(widest));
            let _ = write!(
                words,
                "The widest gap is between {one} and {two}. One like it"
            );
        }
        if chance > 0.5 {
            words += " comes up by chance more often than not. ";
        } else {
            let _ = write!(
                words,
                " comes up by chance in about {:.0} of 100 comparisons",
                chance * 100.0
            );
            words += match self.texts.len() {
                3 if chance < 0.05 => ", and with three texts that is not rare enough. ",
                4 if chance < 0.05 => ", and with four texts that is not rare enough. ",
                _ => ". ",
            };
        }
        words + "Use the one you like."
    }

    fn stopped(&self) -> String {
        let people: u64 = self
            .texts
            .iter()
            .map(|(_, text)| u64::from(text.people))
            .sum();
        if self.is_of_pages() {
            return match people {
                0 => "Stopped before it was shown.".to_owned(),
                1 => "Stopped after it was shown once. That is too few to say which is better."
                    .to_owned(),
                _ => format!(
                    "Stopped after it was shown {} times. That is too few to say which is better.",
                    number(people)
                ),
            };
        }
        match people {
            0 => "Stopped before the first mail.".to_owned(),
            1 => "Stopped after 1 person. That is too few to say which is better.".to_owned(),
            _ => format!(
                "Stopped after {} people. That is too few to say which is better.",
                number(people)
            ),
        }
    }

    const fn did(&self) -> &'static str {
        match self.counted {
            Counted::Clicked => " clicked",
            Counted::Answered => " answered",
            Counted::FilledIn => " filled in",
        }
    }

    const fn is_of_pages(&self) -> bool {
        matches!(self.counted, Counted::FilledIn)
    }

    /// A day as somebody would say it today.
    fn day(&self, day: Date) -> String {
        match (day - self.today).whole_days() {
            0 => "today".to_owned(),
            1 => "tomorrow".to_owned(),
            2..=6 => format!("on {}", day.weekday()),
            _ => format!("on {} {}", day.day(), day.month()),
        }
    }
}

/// `24 of 800`
fn of(text: Text) -> String {
    format!(
        "{} of {}",
        number(text.did.into()),
        number(text.people.into())
    )
}

/// `1,600`
fn number(number: u64) -> String {
    let digits = number.to_string();
    let mut words = String::with_capacity(digits.len() + digits.len() / 3);
    for (place, digit) in digits.chars().enumerate() {
        if place > 0 && (digits.len() - place).is_multiple_of(3) {
            words.push(',');
        }
        words.push(digit);
    }
    words
}

/// `A, B and C`
fn list(letters: impl Iterator<Item = Letter>, last: &str) -> String {
    let letters: Vec<_> = letters.map(|letter| letter.to_string()).collect();
    match letters.split_last() {
        Some((end, rest)) if !rest.is_empty() => format!("{} {last} {end}", rest.join(", ")),
        _ => letters.concat(),
    }
}
