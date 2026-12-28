// SPDX-License-Identifier: Apache-2.0
//! The figures of a period, made from the counts of its days. Every screen, operation and tool shows the numbers made
//! here. A pair is a prompt on an engine in a country, and every pair weighs the same, however often it was asked. A
//! figure carries how many answers and pairs it stands on and how far it may be off, and a difference is called a change
//! only when it is larger than that.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use uuid::Uuid;

use crate::domain::days::Pair;

/// 95 of 100 figures made this way hold the true one within this many standard errors.
const SPREAD: f64 = 1.96;
/// Below these a figure says "few answers".
const FEW_ANSWERS: i64 = 30;
const FEW_PAIRS: usize = 3;

/// Answers read for the same companies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Read {
    pub(crate) answers: i64,
    /// In their order. The pairs of a period share one list, as most are read for every company at once.
    pub(crate) companies: Arc<[Uuid]>,
}

/// What the answers of a pair say over a period.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct PairPeriod {
    pub(crate) planned: i64,
    pub(crate) answered: i64,
    /// Which of the answers were read, and for whom. A share is one of these: before an answer is read for a company,
    /// nobody knows whether it names it.
    pub(crate) reads: Vec<Read>,
    pub(crate) companies: BTreeMap<Uuid, CompanyPeriod>,
}

impl PairPeriod {
    /// The answers read for a company.
    pub(crate) fn read_for(&self, company: Uuid) -> i64 {
        let with = |read: &&Read| read.companies.binary_search(&company).is_ok();
        self.reads
            .iter()
            .filter(with)
            .map(|read| read.answers)
            .sum()
    }

    /// The answers read for the company that has most of them.
    pub(crate) fn read(&self) -> i64 {
        if let [read] = &self.reads[..] {
            return read.answers;
        }
        let mut of: BTreeMap<Uuid, i64> = BTreeMap::new();
        for read in &self.reads {
            for company in read.companies.iter() {
                *of.entry(*company).or_default() += read.answers;
            }
        }
        of.into_values().max().unwrap_or_default()
    }
}

/// What the answers of a pair do with one company over a period.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct CompanyPeriod {
    pub(crate) named: i64,
    pub(crate) recommended: i64,
    pub(crate) knows_nothing: i64,
    /// The answers that give it a place.
    pub(crate) placed: i64,
    pub(crate) position_sum: i64,
    pub(crate) position_squares: i64,
    pub(crate) first_places: i64,
    pub(crate) positive: i64,
    pub(crate) neutral: i64,
    pub(crate) mixed: i64,
    pub(crate) negative: i64,
}

impl CompanyPeriod {
    /// Adds the counts of a day or of another pair.
    pub(crate) fn add(&mut self, other: Self) {
        self.named += other.named;
        self.recommended += other.recommended;
        self.knows_nothing += other.knows_nothing;
        self.placed += other.placed;
        self.position_sum += other.position_sum;
        self.position_squares += other.position_squares;
        self.first_places += other.first_places;
        self.positive += other.positive;
        self.neutral += other.neutral;
        self.mixed += other.mixed;
        self.negative += other.negative;
    }
}

/// The counts of a period, by pair. A pair without an answer in the period is there with zero answered.
pub(crate) type Period = BTreeMap<Pair, PairPeriod>;

/// One figure with what it stands on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Figure {
    pub(crate) value: f64,
    pub(crate) low: f64,
    pub(crate) high: f64,
    /// The standard error of the value.
    pub(crate) error: f64,
    /// The answers it is made of.
    pub(crate) answers: i64,
    /// The pairs those answers belong to.
    pub(crate) pairs: usize,
}

impl Figure {
    /// It stands on too few answers or pairs to say more than its number.
    pub(crate) const fn is_few(&self) -> bool {
        self.answers < FEW_ANSWERS || self.pairs < FEW_PAIRS
    }
}

/// A figure against the one of the period before.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Change {
    pub(crate) by: f64,
    /// It is larger than what chance explains, and neither figure stands on few answers.
    pub(crate) is_clear: bool,
}

/// The difference between two figures of the same kind.
pub(crate) fn change(before: &Figure, after: &Figure) -> Change {
    let by = after.value - before.value;
    let chance = SPREAD * before.error.hypot(after.error);
    Change {
        by,
        is_clear: by.abs() > chance && !before.is_few() && !after.is_few(),
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "a count of answers is far below what a double holds exactly"
)]
pub(crate) const fn real(count: i64) -> f64 {
    count as f64
}

#[expect(
    clippy::cast_precision_loss,
    reason = "a count of pairs is far below what a double holds exactly"
)]
const fn real_pairs(count: usize) -> f64 {
    count as f64
}

/// The mean share over pairs, each given as how many of its answers count and how many it has. None without an answer.
fn rate(parts: impl Iterator<Item = (i64, i64)>) -> Option<Figure> {
    let parts: Vec<(i64, i64)> = parts.filter(|(_, of)| *of > 0).collect();
    let pairs = parts.len();
    let answers = parts.iter().map(|(_, of)| of).sum();
    if let [(hits, of)] = parts[..] {
        return Some(single(hits, of));
    }
    if pairs == 0 {
        return None;
    }
    let count = real_pairs(pairs);
    let mean = parts
        .iter()
        .map(|(hits, of)| real(*hits) / real(*of))
        .sum::<f64>()
        / count;
    let spread: f64 = parts
        .iter()
        .map(|(hits, of)| {
            let share = (real(*hits) + 0.5) / (real(*of) + 1.0);
            share * (1.0 - share) / real(*of)
        })
        .sum();
    let error = spread.sqrt() / count;
    Some(Figure {
        value: mean,
        low: SPREAD.mul_add(-error, mean).max(0.0),
        high: SPREAD.mul_add(error, mean).min(1.0),
        error,
        answers,
        pairs,
    })
}

/// The share of one pair, with the interval of Wilson: it stays honest near 0 and 1.
fn single(hits: i64, of: i64) -> Figure {
    let (n, share) = (real(of), real(hits) / real(of));
    let square = SPREAD * SPREAD;
    let scale = 1.0 + square / n;
    let middle = (share + square / (2.0 * n)) / scale;
    let half = SPREAD / scale * (share * (1.0 - share) / n + square / (4.0 * n * n)).sqrt();
    let near = (real(hits) + 0.5) / (n + 1.0);
    Figure {
        value: share,
        low: (middle - half).max(0.0),
        high: (middle + half).min(1.0),
        error: (near * (1.0 - near) / n).sqrt(),
        answers: of,
        pairs: 1,
    }
}

/// The share of the answers read for a company that name it. None while none was read for it.
pub(crate) fn visibility(period: &Period, company: Uuid) -> Option<Figure> {
    rate(period.values().map(|pair| named_of(pair, company)))
}

/// How many answers of a pair name a company, and how many were read for it.
fn named_of(pair: &PairPeriod, company: Uuid) -> (i64, i64) {
    let named = pair.companies.get(&company).map_or(0, |one| one.named);
    (named, pair.read_for(company))
}

/// How often a tracked company is counted: when it is named, or when it is recommended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Voice {
    Named,
    Recommended,
}

impl Voice {
    const fn of(self, company: &CompanyPeriod) -> i64 {
        match self {
            Self::Named => company.named,
            Self::Recommended => company.recommended,
        }
    }
}

/// The share of one company in the mentions of all tracked companies.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Share {
    pub(crate) figure: Figure,
    /// Its own mentions, and those of all tracked companies.
    pub(crate) mentions: i64,
    pub(crate) of_mentions: i64,
}

/// The share of voice of every company the period names, by company: each pair weighs the same, so an engine asked more
/// often does not speak louder. Empty while nobody is named.
pub(crate) fn shares(period: &Period, voice: Voice) -> BTreeMap<Uuid, Share> {
    let mut weights: BTreeMap<Uuid, (f64, i64)> = BTreeMap::new();
    let (mut answers, mut pairs) = (0, 0);
    for pair in period.values() {
        let read = pair.read();
        answers += read;
        pairs += usize::from(read > 0);
        for (company, counts) in &pair.companies {
            let (mentions, read) = (voice.of(counts), pair.read_for(*company));
            if mentions > 0 && read > 0 {
                let weight = weights.entry(*company).or_default();
                weight.0 += real(mentions) / real(read);
                weight.1 += mentions;
            }
        }
    }
    let whole: f64 = weights.values().map(|(weight, _)| weight).sum();
    let of_mentions: i64 = weights.values().map(|(_, mentions)| mentions).sum();
    let share = |(weight, mentions): (f64, i64)| {
        let value = weight / whole;
        let near = value.mul_add(real(of_mentions), 0.5) / (real(of_mentions) + 1.0);
        let error = (near * (1.0 - near) / real(of_mentions)).sqrt();
        Share {
            figure: Figure {
                value,
                low: SPREAD.mul_add(-error, value).max(0.0),
                high: SPREAD.mul_add(error, value).min(1.0),
                error,
                answers,
                pairs,
            },
            mentions,
            of_mentions,
        }
    };
    weights
        .into_iter()
        .map(|(company, weight)| (company, share(weight)))
        .collect()
}

/// The counts of one company over all pairs, and the pairs that give it a place.
fn whole(period: &Period, company: Uuid) -> (CompanyPeriod, usize) {
    let mut sum = CompanyPeriod::default();
    let mut pairs = 0;
    for pair in period.values() {
        if let Some(counts) = pair.companies.get(&company) {
            sum.add(*counts);
            pairs += usize::from(counts.placed > 0);
        }
    }
    (sum, pairs)
}

/// The mean of a number each answer has, from its sum and the sum of its squares.
fn mean(sum: f64, squares: f64, answers: i64, pairs: usize) -> Option<Figure> {
    if answers == 0 {
        return None;
    }
    let count = real(answers);
    let value = sum / count;
    let spread = value.mul_add(-value, squares / count).max(0.0);
    let error = (spread / count).sqrt();
    Some(Figure {
        value,
        low: SPREAD.mul_add(-error, value),
        high: SPREAD.mul_add(error, value),
        error,
        answers,
        pairs,
    })
}

/// The mean place of a company among the tracked ones, over the answers that give it one; 1 is first.
pub(crate) fn position(period: &Period, company: Uuid) -> Option<Figure> {
    let (sum, pairs) = whole(period, company);
    position_of(&sum, pairs)
}

/// The mean place in counts that are summed over so many pairs already.
pub(crate) fn position_of(sum: &CompanyPeriod, pairs: usize) -> Option<Figure> {
    let mut figure = mean(
        real(sum.position_sum),
        real(sum.position_squares),
        sum.placed,
        pairs,
    )?;
    figure.low = figure.low.max(1.0);
    Some(figure)
}

/// How often a company comes first in the answers that give it a place.
pub(crate) fn first_place(period: &Period, company: Uuid) -> Option<Figure> {
    let (sum, pairs) = whole(period, company);
    if sum.placed == 0 {
        return None;
    }
    Some(Figure {
        pairs,
        ..single(sum.first_places, sum.placed)
    })
}

/// How answers speak of a company, from 0 to 100: a good answer counts whole, a plain or mixed one half, a bad one
/// nothing. Over the answers that name it with a tone.
pub(crate) fn tone(period: &Period, company: Uuid) -> Option<Figure> {
    let (sum, _) = whole(period, company);
    let toned = period.values().filter(|pair| {
        pair.companies
            .get(&company)
            .is_some_and(|one| one.positive + one.neutral + one.mixed + one.negative > 0)
    });
    tone_of(&sum, toned.count())
}

/// The tone in counts that are summed over so many pairs already.
pub(crate) fn tone_of(sum: &CompanyPeriod, pairs: usize) -> Option<Figure> {
    let halves = sum.neutral + sum.mixed;
    let answers = sum.positive + halves + sum.negative;
    let points = 50.0_f64.mul_add(real(halves), 100.0 * real(sum.positive));
    let squares = 2_500.0_f64.mul_add(real(halves), 10_000.0 * real(sum.positive));
    let mut figure = mean(points, squares, answers, pairs)?;
    figure.low = figure.low.max(0.0);
    figure.high = figure.high.min(100.0);
    Some(figure)
}

/// Where a change of a figure comes from. The parts add up to the change.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Parts {
    /// On the pairs both periods have.
    pub(crate) same: f64,
    /// From engines asked in one period only.
    pub(crate) engines: f64,
    /// From prompts asked in one period only, on the engines both have.
    pub(crate) prompts: f64,
    /// From what is left: a prompt on an engine or in a country only one period has answers for.
    pub(crate) others: f64,
}

/// A period and the one after it, narrowed in a fixed order to what both have answers for: the engines first, then the
/// prompts, then the pairs.
pub(crate) struct Narrowed<'a> {
    whole: [&'a Period; 2],
    engines: [Period; 2],
    prompts: [Period; 2],
    pairs: [Period; 2],
}

impl<'a> Narrowed<'a> {
    /// Narrowed to the answers that were read for this company.
    pub(crate) fn to(before: &'a Period, after: &'a Period, company: Uuid) -> Self {
        let whole = [before, after];
        let asked = |period: &Period, of: fn(&Pair) -> Uuid| -> BTreeSet<Uuid> {
            let read = period.iter().filter(|(_, pair)| pair.read_for(company) > 0);
            read.map(|(pair, _)| of(pair)).collect()
        };
        let both = |of: fn(&Pair) -> Uuid| -> BTreeSet<Uuid> {
            let [before, after] = whole.map(|period| asked(period, of));
            before.intersection(&after).copied().collect()
        };
        let engines = both(|pair| pair.engine);
        let prompts = both(|pair| pair.prompt);
        let is_in = |period: &Period, pair: &Pair| {
            period
                .get(pair)
                .is_some_and(|one| one.read_for(company) > 0)
        };
        let only = |keep: &dyn Fn(&Pair) -> bool| {
            whole.map(|period| -> Period {
                let kept = period.iter().filter(|(pair, _)| keep(pair));
                kept.map(|(pair, counts)| (pair.clone(), counts.clone()))
                    .collect()
            })
        };
        Self {
            whole,
            engines: only(&|pair| engines.contains(&pair.engine)),
            prompts: only(&|pair| engines.contains(&pair.engine) && prompts.contains(&pair.prompt)),
            pairs: only(&|pair| is_in(before, pair) && is_in(after, pair)),
        }
    }

    /// Splits the change of a figure. None when the figure is missing in one of the periods, or on what both have.
    pub(crate) fn parts(&self, figure: impl Fn(&Period) -> Option<Figure>) -> Option<Parts> {
        let moved = |[before, after]: [&Period; 2]| -> Option<f64> {
            Some(figure(after)?.value - figure(before)?.value)
        };
        let whole = moved(self.whole)?;
        let same_engines = moved(self.engines.each_ref())?;
        let same_prompts = moved(self.prompts.each_ref())?;
        let same = moved(self.pairs.each_ref())?;
        Some(Parts {
            same,
            engines: whole - same_engines,
            prompts: same_engines - same_prompts,
            others: same_prompts - same,
        })
    }
}

/// How much of what was planned came back with an answer.
pub(crate) fn coverage(period: &Period) -> Option<f64> {
    let planned: i64 = period.values().map(|pair| pair.planned).sum();
    let answered: i64 = period.values().map(|pair| pair.answered).sum();
    (planned > 0).then(|| real(answered) / real(planned))
}

/// The share of the prompts asked that are among these; none when nothing was asked.
pub(crate) fn part_of(these: &BTreeSet<Uuid>, asked: &BTreeSet<Uuid>) -> Option<f64> {
    let among = these.intersection(asked).count();
    (!asked.is_empty()).then(|| real_pairs(among) / real_pairs(asked.len()))
}

#[cfg(test)]
mod tests;
