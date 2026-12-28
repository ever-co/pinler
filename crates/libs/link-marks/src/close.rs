// SPDX-License-Identifier: Apache-2.0
//! Words of a person as marks, so that one place is not written in three ways.

use ever_pinler_text_rules::words::slug;

use crate::LONGEST_MARK;

/// The mark for a name that a person gave: small letters with hyphens. `Crème brûlée, March` is `creme-brulee-march`.
/// Letters of other scripts stay. Nothing when the name has no letter and no digit.
pub fn mark_from(name: &str) -> Option<String> {
    let mut mark = String::new();
    for word in name.split(|sign: char| !sign.is_alphanumeric() && !is_accent(sign)) {
        let plain = slug(word);
        // A letter that has no plain form would leave a gap.
        let is_whole = !plain.is_empty() && !plain.contains('-');
        let word = if is_whole { plain } else { word.to_lowercase() };
        if word.is_empty() {
            continue;
        }
        let length = mark.chars().count() + word.chars().count() + 1;
        if !mark.is_empty() {
            if length > LONGEST_MARK {
                break;
            }
            mark.push('-');
        }
        mark.extend(word.chars().take(LONGEST_MARK));
    }
    (!mark.is_empty()).then_some(mark)
}

/// A mark that stands behind a letter in some writings of `é`.
const fn is_accent(sign: char) -> bool {
    matches!(sign, '\u{300}'..='\u{36f}')
}

/// The first of the used words that this one is close to, such as `news-letter` for `newsletter`. Nothing when the word
/// itself is used already. Words with other numbers, or with another single letter, are meant to differ.
pub fn close_to<'a>(word: &str, used: &[&'a str]) -> Option<&'a str> {
    if used.contains(&word) {
        return None;
    }
    let word = Shape::of(word)?;
    let mut used = used.iter().copied();
    used.find(|used| Shape::of(used).is_some_and(|used| word.is_close(&used)))
}

/// A word in small letters, apart from the signs between them.
struct Shape {
    letters: Vec<char>,
    /// They tell two things apart on purpose, such as two years.
    numbers: Vec<String>,
    /// Words of one letter do the same.
    singles: Vec<char>,
}

impl Shape {
    fn of(word: &str) -> Option<Self> {
        if word.chars().count() > LONGEST_MARK {
            return None;
        }
        let word = word.to_lowercase();
        let numbers = word.split(|sign: char| !sign.is_ascii_digit());
        let numbers = numbers.filter(|number| !number.is_empty());
        let mut shape = Self {
            letters: Vec::new(),
            numbers: numbers.map(str::to_owned).collect(),
            singles: Vec::new(),
        };
        let is_letter = |sign: char| sign.is_alphanumeric() && !sign.is_ascii_digit();
        for part in word.split(|sign| !is_letter(sign)) {
            let letters: Vec<char> = part.chars().collect();
            if let [single] = letters.as_slice() {
                shape.singles.push(*single);
            }
            shape.letters.extend(letters);
        }
        (!shape.letters.is_empty()).then_some(shape)
    }

    fn is_close(&self, other: &Self) -> bool {
        if self.numbers != other.numbers {
            return false;
        }
        if self.letters == other.letters {
            return true;
        }
        let shorter = self.letters.len().min(other.letters.len());
        let allowed = match shorter {
            ..5 => return false,
            5..10 => 1,
            10.. => 2,
        };
        self.singles == other.singles && differences(&self.letters, &other.letters) <= allowed
    }
}

/// How many letters are changed, added, left out or swapped with the next one.
fn differences(left: &[char], right: &[char]) -> usize {
    let mut before: Vec<usize> = Vec::new();
    let mut last: Vec<usize> = (0..=right.len()).collect();
    for (row, sign) in left.iter().enumerate() {
        let mut now = vec![row + 1];
        for (place, other) in right.iter().enumerate() {
            let changed = last[place] + usize::from(sign != other);
            let mut fewest = changed.min(last[place + 1] + 1).min(now[place] + 1);
            let is_swapped =
                row > 0 && place > 0 && left[row - 1] == *other && right[place - 1] == *sign;
            if is_swapped {
                fewest = fewest.min(before[place - 1] + 1);
            }
            now.push(fewest);
        }
        before = std::mem::replace(&mut last, now);
    }
    last[right.len()]
}
