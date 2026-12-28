// SPDX-License-Identifier: Apache-2.0

use crate::{Against, Finding, Kind, Line, Row, Rule, Rules, Usual};

/// Half of all days lie nearer to the usual than this, as a part of a standard deviation, when days vary by chance.
const HALF_OF_ALL: f64 = 0.6745;

/// What can be said about the last day of a row. Of several things the strongest one.
#[must_use]
pub fn judge(rules: &Rules, row: &Row<'_>) -> Option<Finding> {
    let days = row.days.iter();
    let days = days.map(|day| day.filter(|figure| figure.is_finite()));
    let days: Vec<Option<f64>> = days.collect();
    if let Some(finding) = row.line.and_then(|line| crossed(&days, line)) {
        return Some(finding);
    }
    let amounts = match row.kind {
        Kind::Amount => days,
        Kind::Level => changes(&days),
    };
    let out = further_out(rules, &amounts, row.is_own);
    moves_again(rules, &amounts)
        .or_else(|| out.filter(|finding| finding.rule != Rule::OwnJump))
        .or_else(|| rises(rules, &amounts))
        .or(out)
}

/// The change of each day from the one before. It is not known beside a gap.
fn changes(days: &[Option<f64>]) -> Vec<Option<f64>> {
    let pairs = days.iter().zip(days.iter().skip(1));
    pairs
        .map(|(before, after)| Some((*after)? - (*before)?))
        .collect()
}

fn crossed(days: &[Option<f64>], line: Line) -> Option<Finding> {
    let (last, before) = days.split_last()?;
    let value = (*last)?;
    let before = before.iter().rev().find_map(|day| *day)?;
    let is_beyond = |figure: f64| match line {
        Line::Below(line) => figure < line,
        Line::Above(line) => figure > line,
    };
    let (Line::Below(line) | Line::Above(line)) = line;
    let is_crossed = is_beyond(value) && !is_beyond(before);
    is_crossed.then_some(Finding {
        rule: Rule::LineCrossed,
        value,
        against: Against::Line { line, before },
    })
}

fn moves_again(rules: &Rules, amounts: &[Option<f64>]) -> Option<Finding> {
    let (last, before) = amounts.split_last()?;
    let value = (*last)?;
    let is_quiet = |day: &&Option<f64>| day.is_some_and(|figure| figure.abs() < f64::EPSILON);
    let quiet = before.iter().rev().take_while(is_quiet).count();
    let starts = quiet >= rules.moves_again.quiet_days && value > rules.moves_again.more_than;
    starts.then_some(Finding {
        rule: Rule::MovesAgain,
        value,
        against: Against::Quiet(quiet),
    })
}

/// An unusual day, unless the last one was as unusual.
fn further_out(rules: &Rules, amounts: &[Option<f64>], is_own: bool) -> Option<Finding> {
    let (step, finding) = unusual(rules, amounts, is_own)?;
    let before = &amounts[..amounts.len() - 1];
    let gaps = before.iter().rev().take_while(|day| day.is_none()).count();
    let last_known = &before[..before.len() - gaps];
    let was = unusual(rules, last_known, is_own).filter(|_| gaps < rules.told_days);
    let is_told = was.is_some_and(|(step_before, _)| step_before >= step);
    (!is_told).then_some(finding)
}

/// An unusual day and how far out it is: 1 to 3.
fn unusual(rules: &Rules, amounts: &[Option<f64>], is_own: bool) -> Option<(u8, Finding)> {
    let day = held_against_usual(rules, amounts)?;
    let has_days = day.known_days >= rules.unusual.days;
    let has_own_days = is_own && day.known_days >= rules.own_numbers.days;
    let (step, rule) = if has_days && day.distance > rules.unusual.far_more {
        (3, Rule::FarMore)
    } else if has_days && day.distance > rules.unusual.more {
        (2, Rule::More)
    } else if has_own_days && day.distance > rules.own_numbers.more {
        (1, Rule::OwnJump)
    } else {
        return None;
    };
    let finding = Finding {
        rule,
        value: day.value,
        against: Against::Usual(day.usual),
    };
    Some((step, finding))
}

struct Day {
    value: f64,
    usual: Usual,
    known_days: usize,
    distance: f64,
}

/// How far the last day lies above the usual.
fn held_against_usual(rules: &Rules, amounts: &[Option<f64>]) -> Option<Day> {
    let (last, before) = amounts.split_last()?;
    let value = (*last)?;
    if value < rules.least {
        return None;
    }
    let past = last_days(before, rules.past_days);
    let known = in_order(known(past));
    if known.is_empty() {
        return None;
    }
    let middle = middle_of(&known);
    let spread = middle_of(&in_order(
        known.iter().map(|figure| (figure - middle).abs()).collect(),
    ));
    let is_flat = spread < f64::EPSILON;
    let spread = if is_flat {
        rules.flat_part * middle.abs()
    } else {
        spread
    };
    let left_out = known.len().div_ceil(10).min((known.len() - 1) / 2);
    Some(Day {
        value,
        usual: Usual {
            least: known[left_out],
            middle,
            most: known[known.len() - 1 - left_out],
            days: past.len(),
        },
        known_days: known.len(),
        distance: HALF_OF_ALL * (value - middle) / spread.max(rules.least_spread),
    })
}

fn rises(rules: &Rules, amounts: &[Option<f64>]) -> Option<Finding> {
    let value = (*amounts.last()?)?;
    let means_before = |days: usize| {
        let end = amounts.len().checked_sub(days)?;
        higher_means(rules, &amounts[..end])
    };
    let days = rules.rises.days_in_a_row;
    let against = means_before(0)?;
    let is_long_enough = (1..days).all(|before| means_before(before).is_some());
    let is_told_already = means_before(days).is_some();
    (is_long_enough && !is_told_already).then_some(Finding {
        rule: Rule::Rises,
        value,
        against,
    })
}

/// Both means at the end of these days, when the short one is so much higher.
fn higher_means(rules: &Rules, amounts: &[Option<f64>]) -> Option<Against> {
    let rises = &rules.rises;
    let short = known(last_days(amounts, rises.short_days));
    let long = known(last_days(amounts, rises.long_days));
    if short.len() < rises.short_days || long.len() < rises.known_days {
        return None;
    }
    let short = mean_of(&short);
    let long = mean_of(&long);
    let is_higher = short >= rules.least && long > 0.0 && short > rises.times * long;
    is_higher.then_some(Against::Means {
        short: (short, rises.short_days),
        long: (long, rises.long_days),
    })
}

fn last_days(days: &[Option<f64>], count: usize) -> &[Option<f64>] {
    &days[days.len().saturating_sub(count)..]
}

fn known(days: &[Option<f64>]) -> Vec<f64> {
    days.iter().flatten().copied().collect()
}

fn in_order(mut figures: Vec<f64>) -> Vec<f64> {
    figures.sort_by(f64::total_cmp);
    figures
}

/// The middle one of figures in their order, or the mean of the two in the middle. 0 for none.
fn middle_of(figures: &[f64]) -> f64 {
    let half = figures.len() / 2;
    if figures.is_empty() {
        0.0
    } else if figures.len().is_multiple_of(2) {
        f64::midpoint(figures[half - 1], figures[half])
    } else {
        figures[half]
    }
}

#[expect(clippy::cast_precision_loss, reason = "a row has a few hundred days")]
fn mean_of(figures: &[f64]) -> f64 {
    figures.iter().sum::<f64>() / figures.len().max(1) as f64
}
