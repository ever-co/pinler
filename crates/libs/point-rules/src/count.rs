// SPDX-License-Identifier: Apache-2.0

use std::collections::{BTreeMap, BTreeSet};

use time::Date;

use crate::{
    DAYS_THAT_COUNT, Fact, FactValue, HalfIn, Happening, Known, Line, Rule, Rules, Score, Test,
    When,
};

/// The score on a day in UTC. Nothing when no rule finds anything, which is not the same as 0.
///
/// Points of what happened become half in the time of the rule, and are cut to a whole number toward zero before they
/// are added.
#[must_use]
pub fn count(rules: &Rules, known: &Known, day: Date) -> Option<Score> {
    let mut score = Score {
        lines: Vec::new(),
        gone: 0,
    };
    let mut finds_anything = false;
    for (place, rule) in rules.rules.iter().enumerate() {
        let found = match &rule.when {
            When::Did { half_in, .. } => {
                let happenings = matching(&rule.when, &known.did, day);
                add_happenings(&mut score, place, rule, *half_in, &happenings, day)
            }
            When::Fact { fact, test } => {
                let facts = known.facts.iter().filter(|known| known.fact == *fact);
                add_best_fact(
                    &mut score,
                    place,
                    rule,
                    facts.filter(|fact| test.holds(fact)),
                    day,
                )
            }
            When::ActivePeople { days } => {
                let is_active = |last: &&Date| (0..=i64::from(*days)).contains(&age(**last, day));
                let people = known.active.iter().filter(is_active).count();
                add_people(&mut score, place, rule, people)
            }
        };
        finds_anything |= found;
    }
    score.sort();
    finds_anything.then_some(score)
}

/// Whole days since then. Below 0 it lies after the day that is asked for.
fn age(on: Date, day: Date) -> i64 {
    (day - on).whole_days()
}

/// What happened in the time that counts and fits the rule, the newest first.
fn matching<'a>(when: &When, did: &'a [Happening], day: Date) -> Vec<(&'a Happening, u32)> {
    let When::Did {
        did: id,
        with,
        without,
        once_for,
        ..
    } = when
    else {
        return Vec::new();
    };
    let has = |happening: &Happening, setting: &String, values: &Vec<String>| {
        let value = happening.with.get(setting);
        value.is_some_and(|value| values.contains(value))
    };
    let mut found: Vec<&Happening> = did
        .iter()
        .filter(|happening| happening.did == *id && happening.times > 0)
        .filter(|happening| (0..=DAYS_THAT_COUNT).contains(&age(happening.on, day)))
        .filter(|happening| {
            with.iter()
                .all(|(name, values)| has(happening, name, values))
        })
        .filter(|happening| {
            !without
                .iter()
                .any(|(name, values)| has(happening, name, values))
        })
        .collect();
    found.sort_by(|one, other| other.on.cmp(&one.on).then(one.with.cmp(&other.with)));

    let Some(setting) = once_for else {
        return found.into_iter().map(|one| (one, one.times)).collect();
    };
    let mut seen = BTreeSet::new();
    found
        .into_iter()
        .filter_map(|happening| match happening.with.get(setting) {
            None => Some((happening, happening.times)),
            Some(value) => seen.insert(value).then_some((happening, 1)),
        })
        .collect()
}

fn add_happenings(
    score: &mut Score,
    place: usize,
    rule: &Rule,
    half_in: HalfIn,
    happenings: &[(&Happening, u32)],
    day: Date,
) -> bool {
    let hidden = match &rule.when {
        When::Did { once_for, .. } => once_for.as_ref(),
        _ => None,
    };
    let mut room = Room::of(rule);
    let mut lines: BTreeMap<(Date, BTreeMap<String, String>), Line> = BTreeMap::new();
    for (happening, times) in happenings {
        let points = faded(rule.points, age(happening.on, day), half_in);
        let (points, given) = room.take(points, *times);
        score.gone = score.gone.saturating_add(times - given);
        if points == 0 {
            continue;
        }
        let mut with = happening.with.clone();
        if let Some(hidden) = hidden {
            with.remove(hidden);
        }
        let line = lines
            .entry((happening.on, with.clone()))
            .or_insert_with(|| Line {
                rule: place,
                points: 0,
                on: Some(happening.on),
                times: 0,
                with,
            });
        line.points = line.points.saturating_add(points);
        line.times = line.times.saturating_add(given);
    }
    score.lines.extend(lines.into_values());
    !happenings.is_empty()
}

/// Points that become half in a time, cut to a whole number toward zero.
#[expect(
    clippy::cast_possible_truncation,
    reason = "points go from -100 to 100, and the part behind the point is cut on purpose"
)]
fn faded(points: i32, age: i64, half_in: HalfIn) -> i32 {
    let half = i64::from(half_in.days());
    // Whole halves are taken apart, so that 40 is 20 after one of them on every system.
    let halves = i32::try_from(age / half).unwrap_or(i32::MAX);
    let part = i32::try_from(age % half).unwrap_or(0);
    let part = f64::from(part) / f64::from(half_in.days());
    let left = f64::from(points) * 0.5_f64.powi(halves) * 0.5_f64.powf(part);
    left.trunc() as i32
}

/// How many points of a rule are left.
struct Room {
    left: Option<u32>,
}

impl Room {
    fn of(rule: &Rule) -> Self {
        Self {
            left: rule.at_most.map(i32::unsigned_abs),
        }
    }

    /// The points for so many times as far as they go in, and how many of these times gave something.
    fn take(&mut self, points: i32, times: u32) -> (i32, u32) {
        let each = points.unsigned_abs();
        if each == 0 {
            return (0, 0);
        }
        let Some(left) = &mut self.left else {
            let size = each.saturating_mul(times);
            let size = i32::try_from(size).unwrap_or(i32::MAX);
            return (size * points.signum(), times);
        };
        let given = times.min(left.div_ceil(each));
        let size = each.saturating_mul(given).min(*left);
        *left -= size;
        let size = i32::try_from(size).unwrap_or(i32::MAX);
        (size * points.signum(), given)
    }
}

/// Of several facts of one name the best counts, once.
fn add_best_fact<'a>(
    score: &mut Score,
    place: usize,
    rule: &Rule,
    facts: impl Iterator<Item = &'a Fact>,
    day: Date,
) -> bool {
    let counted = facts.filter(|fact| fact.has_source).filter_map(|fact| {
        let on = fact.on.filter(|on| age(*on, day) >= 0)?;
        let is_old = age(on, day) > DAYS_THAT_COUNT;
        let points = if is_old { rule.points / 2 } else { rule.points };
        Some((points, on, fact))
    });
    let best = counted.max_by_key(|(points, on, _)| (points.abs(), *on));
    let Some((points, on, fact)) = best else {
        return false;
    };
    let (points, _) = Room::of(rule).take(points, 1);
    if points != 0 {
        score.lines.push(Line {
            rule: place,
            points,
            on: Some(on),
            times: 1,
            with: BTreeMap::from([(fact.fact.clone(), fact.value.to_string())]),
        });
    }
    true
}

fn add_people(score: &mut Score, place: usize, rule: &Rule, people: usize) -> bool {
    if people == 0 {
        return false;
    }
    let people = u32::try_from(people).unwrap_or(u32::MAX);
    let (points, _) = Room::of(rule).take(rule.points, people);
    score.lines.push(Line {
        rule: place,
        points,
        on: None,
        times: people,
        with: BTreeMap::new(),
    });
    true
}

impl Test {
    fn holds(&self, fact: &Fact) -> bool {
        match (self, &fact.value) {
            (Self::Between(from, to), FactValue::Number(number)) => {
                from.is_none_or(|from| *number >= from) && to.is_none_or(|to| *number <= to)
            }
            (Self::OneOf(words), FactValue::Text(text)) => words.contains(text),
            _ => false,
        }
    }
}
