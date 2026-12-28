// SPDX-License-Identifier: Apache-2.0
//! What can be said about a comparison at a moment.

use std::fmt;

use time::{Date, Duration, OffsetDateTime};

use crate::chance::chance;
use crate::{TEXTS, pairs};

/// So long after the last mail people are waited for.
pub(crate) const WAIT: Duration = Duration::days(2);

/// A day that is further away than this is not guessed.
const FAR: Duration = Duration::days(365);

/// Two equal texts get a winner in at most this part of all comparisons.
const MISTAKES: f64 = 0.05;

/// What decides. Whether a mail was opened is never counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Counted {
    /// People who clicked a link.
    Clicked,
    /// People who answered.
    Answered,
    /// Showings of a page after which it was filled in. Nobody is known there, so it counts pages and not people.
    FilledIn,
}

impl Counted {
    /// What was filled in was filled in at once, so nobody is waited for.
    const fn wait(self) -> Duration {
        match self {
            Self::Clicked | Self::Answered => WAIT,
            Self::FilledIn => Duration::ZERO,
        }
    }
}

/// How one text did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Text {
    /// Who got it, or how often a page was shown.
    pub people: u32,
    /// Who of them clicked or answered, each once, or after how many showings it was filled in.
    pub did: u32,
}

/// When the mails went out, or the pages were shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sent {
    /// The first of all texts.
    pub first: OffsetDateTime,
    /// The last one so far.
    pub last: OffsetDateTime,
}

/// A comparison as it stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comparison {
    /// What decides, chosen before the start.
    pub counted: Counted,
    /// How many people each text gets at least, fixed before the start. See [`crate::people_needed`].
    pub planned: u32,
    /// Two to four texts: A, B, C and D.
    pub texts: Vec<Text>,
    /// None before the first mail.
    pub sent: Option<Sent>,
    /// Whether a person ended it.
    pub is_stopped: bool,
}

/// The name of a text on the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Letter {
    /// The first text. It goes to the rest of the people when there is no clear result.
    A,
    /// The second text.
    B,
    /// The third text.
    C,
    /// The fourth text.
    D,
}

impl Letter {
    const ALL: [Self; 4] = [Self::A, Self::B, Self::C, Self::D];
}

impl fmt::Display for Letter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::A => "A",
            Self::B => "B",
            Self::C => "C",
            Self::D => "D",
        })
    }
}

/// What can be said.
#[derive(Debug, Clone, PartialEq)]
pub enum State {
    /// Nothing was sent.
    Waits,
    /// A text has fewer people than planned, or the last mail is younger than two days.
    TooEarly {
        /// When it can be said, in the time zone of the caller. None while there is no pace to guess it from.
        looks_on: Option<Date>,
    },
    /// This text did better than every other one.
    Better {
        /// The text.
        text: Letter,
        /// The one that came closest to it.
        next: Letter,
        /// How often chance alone makes the gap between these two, from 0 to 1.
        chance: f64,
    },
    /// No text did better than every other one.
    NoDifference {
        /// The one with the highest share, the first of several.
        highest: Letter,
        /// Those that did worse than it all the same.
        worse: Vec<Letter>,
        /// Of the others the one with the widest gap to the highest.
        widest: Letter,
        /// How often chance alone makes that gap, from 0 to 1.
        chance: f64,
    },
    /// A person ended it before each text had its people.
    Stopped,
}

/// The comparison is none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Wrong {
    /// One text has nothing to be compared with, and five would need too many people.
    #[error("a comparison has two to four texts")]
    Texts,
    /// Without a number that was fixed before, a result can be picked.
    #[error("a comparison needs the number of people that was planned for each text")]
    Planned,
    /// Each person counts once.
    #[error("more people clicked or answered than got the text")]
    Counts,
}

/// What can be said about a comparison, and the numbers it rests on.
#[derive(Debug, Clone, PartialEq)]
pub struct Verdict {
    pub(crate) state: State,
    pub(crate) counted: Counted,
    pub(crate) planned: u32,
    pub(crate) texts: Vec<(Letter, Text)>,
    pub(crate) today: Date,
}

impl Verdict {
    /// The state.
    #[must_use]
    pub const fn state(&self) -> &State {
        &self.state
    }
}

/// What can be said now. `now` is in the time zone in which a person reads the days.
pub fn verdict(comparison: &Comparison, now: OffsetDateTime) -> Result<Verdict, Wrong> {
    if !TEXTS.contains(&comparison.texts.len()) {
        return Err(Wrong::Texts);
    }
    if comparison.planned == 0 {
        return Err(Wrong::Planned);
    }
    if comparison.texts.iter().any(|text| text.did > text.people) {
        return Err(Wrong::Counts);
    }
    let texts: Vec<_> = Letter::ALL
        .into_iter()
        .zip(comparison.texts.iter().copied())
        .collect();
    Ok(Verdict {
        state: state(comparison, &texts, now),
        counted: comparison.counted,
        planned: comparison.planned,
        texts,
        today: now.date(),
    })
}

fn state(comparison: &Comparison, texts: &[(Letter, Text)], now: OffsetDateTime) -> State {
    let least = texts.iter().map(|(_, text)| text.people).min().unwrap_or(0);
    let has_its_people = least >= comparison.planned;
    if comparison.is_stopped && !has_its_people {
        return State::Stopped;
    }
    let Some(sent) = comparison.sent else {
        return State::Waits;
    };
    let wait = comparison.counted.wait();
    let looks_at = if has_its_people {
        sent.last.checked_add(wait)
    } else {
        guess(sent, least, comparison.planned, now).and_then(|at| at.checked_add(wait))
    };
    match looks_at {
        Some(at) if has_its_people && (at <= now || wait.is_zero()) => compare(texts),
        at => State::TooEarly {
            looks_on: at.map(|at| at.to_offset(now.offset()).date()),
        },
    }
}

/// When each text has its people if it goes on as until now.
fn guess(sent: Sent, least: u32, planned: u32, now: OffsetDateTime) -> Option<OffsetDateTime> {
    let until_now = (now - sent.first).as_seconds_f64();
    if least == 0 || until_now <= 0.0 {
        return None;
    }
    let all = until_now * f64::from(planned) / f64::from(least);
    let all = (all < FAR.as_seconds_f64()).then(|| Duration::seconds_f64(all))?;
    sent.first.checked_add(all)
}

fn compare(texts: &[(Letter, Text)]) -> State {
    let limit = [(1, MISTAKES), (3, MISTAKES / 3.0), (6, MISTAKES / 6.0)]
        .into_iter()
        .find(|&(count, _)| count == pairs(texts.len()))
        .map_or(0.0, |(_, limit)| limit);
    let highest = texts.iter().copied().reduce(|best, text| {
        let is_higher = share(text.1, best.1) > share(best.1, text.1);
        if is_higher { text } else { best }
    });
    let Some(highest) = highest else {
        return State::Waits;
    };
    let others = texts.iter().filter(|(letter, _)| *letter != highest.0);
    let (worse, equal): (Vec<_>, Vec<_>) = others
        .map(|&(letter, text)| (letter, chance(highest.1, text)))
        .partition(|&(_, chance)| chance < limit);

    let rarest = equal
        .iter()
        .copied()
        .min_by(|one, two| one.1.total_cmp(&two.1));
    if let Some((widest, chance)) = rarest {
        return State::NoDifference {
            highest: highest.0,
            worse: worse.into_iter().map(|(letter, _)| letter).collect(),
            widest,
            chance,
        };
    }
    let closest = worse.into_iter().max_by(|one, two| one.1.total_cmp(&two.1));
    closest.map_or(State::Waits, |(next, chance)| State::Better {
        text: highest.0,
        next,
        chance,
    })
}

/// The share of one text, multiplied by the people of both, so that two shares are compared without a division.
fn share(text: Text, other: Text) -> u64 {
    u64::from(text.did) * u64::from(other.people)
}
