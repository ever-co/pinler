// SPDX-License-Identifier: Apache-2.0
//! An issue against the crawl before: new, still open, or fixed.

use std::collections::HashSet;

use crate::tables::issue::Change;

/// What each key of this crawl is, and the keys of the crawl before that this one no longer finds.
pub(crate) fn compare<'a>(
    now: impl Iterator<Item = &'a str>,
    before: &HashSet<String>,
) -> (Vec<(&'a str, Change)>, Vec<String>) {
    let mut seen = HashSet::new();
    let changes = now
        .map(|key| {
            seen.insert(key);
            let change = if before.contains(key) {
                Change::Open
            } else {
                Change::New
            };
            (key, change)
        })
        .collect();
    let mut fixed: Vec<String> = before
        .iter()
        .filter(|key| !seen.contains(key.as_str()))
        .cloned()
        .collect();
    fixed.sort();
    (changes, fixed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn issues_are_new_open_or_fixed() {
        let before: HashSet<String> = ["a", "b"].map(str::to_owned).into();
        let (changes, fixed) = compare(["b", "c"].into_iter(), &before);
        assert_eq!(changes, [("b", Change::Open), ("c", Change::New)]);
        assert_eq!(fixed, ["a"]);
    }
}
