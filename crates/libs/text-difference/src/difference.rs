// SPDX-License-Identifier: Apache-2.0
//! What is different between two looks at a page.

use std::collections::{BTreeSet, HashMap, VecDeque};

use crate::line::{lines, shape, words};
use crate::part::marked;
use crate::{Changed, Part};

/// Lines are compared word by word only when there are few of them. Two pages with nothing in common are no changed
/// lines.
const MOST_PAIRS: usize = 40_000;
/// The same for few lines that are very long: how many letters are read for it.
const MOST_LETTERS: usize = 20_000_000;

/// What is different between two looks at a page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Difference<'a> {
    /// The lines that are not there any more, in their order.
    pub went: Vec<&'a str>,
    /// The new lines, in their order.
    pub came: Vec<&'a str>,
    /// The lines that say something else now, in their new order. They stand in neither of the other lists.
    pub changed: Vec<Changed<'a>>,
    /// How many lines stayed. With none, it is another page, or it is gone.
    pub stayed: usize,
    /// Where something is different.
    pub parts: BTreeSet<Part>,
}

impl Difference<'_> {
    /// Whether both looks say the same.
    #[must_use]
    pub fn is_none(&self) -> bool {
        self.went.is_empty() && self.came.is_empty() && self.changed.is_empty()
    }
}

/// What is different between two looks at a page, without the parts to leave out.
#[must_use]
pub fn difference<'a>(before: &'a str, after: &'a str, leave_out: &[Part]) -> Difference<'a> {
    let before = Look::of(before, leave_out);
    let after = Look::of(after, leave_out);
    let (went, came) = without_same(&before, &after);
    let pairs = pairs(&before, &went, &after, &came);

    let mut parts = BTreeSet::new();
    let mut others = Vec::new();
    for (old, new) in &pairs {
        if before.shapes[*old] == after.shapes[*new] {
            parts.insert(after.line_at(*new));
        } else {
            others.push(*new);
        }
    }
    let left = |all: &[usize], paired: &BTreeSet<usize>| {
        let left = all.iter().filter(|place| !paired.contains(place));
        left.copied().collect::<Vec<usize>>()
    };
    let old: BTreeSet<usize> = pairs.iter().map(|(old, _)| *old).collect();
    let new: BTreeSet<usize> = pairs.iter().map(|(_, new)| *new).collect();
    let stayed = after.lines.len() - came.len();
    let only_went = left(&went, &old);
    let only_came = left(&came, &new);
    parts.extend(before.around(&only_went, &went));
    others.extend(&only_came);
    parts.extend(after.around(&others, &came));

    let mut pairs = pairs;
    pairs.sort_unstable_by_key(|(_, new)| *new);
    Difference {
        went: only_went.iter().map(|place| before.lines[*place]).collect(),
        came: only_came.iter().map(|place| after.lines[*place]).collect(),
        changed: pairs
            .into_iter()
            .map(|(old, new)| Changed {
                from: before.lines[old],
                to: after.lines[new],
            })
            .collect(),
        stayed,
        parts,
    }
}

/// The lines of one look.
struct Look<'a> {
    lines: Vec<&'a str>,
    words: Vec<String>,
    shapes: Vec<String>,
}

impl<'a> Look<'a> {
    fn of(text: &'a str, leave_out: &[Part]) -> Self {
        let mut lines = lines(text);
        let mut shapes: Vec<String> = lines.iter().map(|line| shape(line)).collect();
        if !leave_out.is_empty() {
            let is_out = marked(leave_out, &shapes);
            let mut place = is_out.iter();
            lines.retain(|_| place.next().is_none_or(|is_out| !is_out));
            let mut place = is_out.iter();
            shapes.retain(|_| place.next().is_none_or(|is_out| !is_out));
        }
        Self {
            words: lines.iter().map(|line| words(line)).collect(),
            lines,
            shapes,
        }
    }

    /// A line below the one before it.
    fn line_at(&self, place: usize) -> Part {
        let below = place.checked_sub(1).map(|place| self.shapes[place].clone());
        Part::Line {
            below,
            says: self.shapes[place].clone(),
        }
    }

    /// Where some lines stand: between the next lines above and below that stayed. `changed` holds all that did not stay.
    fn around(&self, places: &[usize], changed: &[usize]) -> Vec<Part> {
        let mut stayed = vec![true; self.lines.len()];
        for place in changed {
            stayed[*place] = false;
        }
        let kept: Vec<usize> = (0..stayed.len()).filter(|place| stayed[*place]).collect();
        // Lines that follow each other have one place, and a page can have many of them below a long line.
        let gaps: BTreeSet<usize> = places
            .iter()
            .map(|place| kept.partition_point(|kept| kept < place))
            .collect();
        let shape = |at: Option<usize>| {
            let place = at.and_then(|at| kept.get(at));
            place.map(|place| self.shapes[*place].clone())
        };
        gaps.into_iter()
            .map(|gap| Part::Between {
                below: shape(gap.checked_sub(1)),
                above: shape(Some(gap)),
            })
            .collect()
    }
}

/// The places of the lines that only one of the two looks has. A line that stands there twice needs two others.
fn without_same(before: &Look<'_>, after: &Look<'_>) -> (Vec<usize>, Vec<usize>) {
    let mut places: HashMap<&str, usize> = HashMap::new();
    for words in &after.words {
        *places.entry(words).or_default() += 1;
    }
    let mut takes = |words: &String| {
        let left = places.get_mut(words.as_str()).filter(|left| **left > 0);
        left.map(|left| *left -= 1).is_some()
    };
    let mut went = Vec::new();
    let mut stayed: HashMap<&str, usize> = HashMap::new();
    for (place, words) in before.words.iter().enumerate() {
        if takes(words) {
            *stayed.entry(words).or_default() += 1;
        } else {
            went.push(place);
        }
    }
    let mut came = Vec::new();
    for (place, words) in after.words.iter().enumerate() {
        match stayed.get_mut(words.as_str()) {
            Some(left) if *left > 0 => *left -= 1,
            _ => came.push(place),
        }
    }
    (went, came)
}

/// Which of the lines that went became which of the lines that came: first those that differ in numbers only, then
/// those that share at least half of their words.
fn pairs(
    before: &Look<'_>,
    went: &[usize],
    after: &Look<'_>,
    came: &[usize],
) -> Vec<(usize, usize)> {
    let mut pairs = Vec::new();
    let mut by_shape: HashMap<&str, VecDeque<usize>> = HashMap::new();
    for place in came {
        let shape = after.shapes[*place].as_str();
        by_shape.entry(shape).or_default().push_back(*place);
    }
    let mut rest = Vec::new();
    for old in went {
        let same = by_shape.get_mut(before.shapes[*old].as_str());
        match same.and_then(VecDeque::pop_front) {
            Some(new) => pairs.push((*old, new)),
            None => rest.push(*old),
        }
    }
    let mut left: Vec<usize> = by_shape.into_values().flatten().collect();
    left.sort_unstable();
    let letters = |look: &Look<'_>, places: &[usize]| -> usize {
        places.iter().map(|place| look.words[*place].len()).sum()
    };
    let old_letters = letters(before, &rest).saturating_mul(left.len());
    let new_letters = letters(after, &left).saturating_mul(rest.len());
    if rest.len().saturating_mul(left.len()) > MOST_PAIRS
        || old_letters.saturating_add(new_letters) > MOST_LETTERS
    {
        return pairs;
    }
    for old in rest {
        let old_words = &before.words[old];
        let best = left
            .iter()
            .enumerate()
            .map(|(at, new)| (shared(old_words, &after.words[*new]), std::cmp::Reverse(at)))
            .max();
        if let Some((_, std::cmp::Reverse(at))) = best.filter(|(share, _)| *share >= 50) {
            pairs.push((old, left.remove(at)));
        }
    }
    pairs
}

/// How many of a hundred words two lines share, held against the longer one.
fn shared(one: &str, other: &str) -> usize {
    let mut words: HashMap<&str, usize> = HashMap::new();
    let mut length = 0;
    for word in one.split(' ') {
        *words.entry(word).or_default() += 1;
        length += 1;
    }
    let mut same = 0;
    let mut other_length = 0;
    for word in other.split(' ') {
        other_length += 1;
        if let Some(left) = words.get_mut(word).filter(|left| **left > 0) {
            *left -= 1;
            same += 1;
        }
    }
    same * 100 / length.max(other_length).max(1)
}
