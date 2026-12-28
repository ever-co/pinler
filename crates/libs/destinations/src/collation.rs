// SPDX-License-Identifier: Apache-2.0
//! The order of letters in English, as the old code compared names: by the root collation of Unicode.

use std::cmp::Ordering;
use std::sync::LazyLock;

use icu_collator::options::{CollatorOptions, Strength};
use icu_collator::{Collator, CollatorBorrowed, CollatorPreferences};

#[expect(clippy::expect_used, reason = "the data is compiled in")]
static BASE: LazyLock<CollatorBorrowed<'static>> = LazyLock::new(|| {
    let mut options = CollatorOptions::default();
    options.strength = Some(Strength::Primary);
    Collator::try_new(CollatorPreferences::default(), options).expect("the root collation")
});

#[expect(clippy::expect_used, reason = "the data is compiled in")]
static FULL: LazyLock<CollatorBorrowed<'static>> = LazyLock::new(|| {
    Collator::try_new(CollatorPreferences::default(), CollatorOptions::default())
        .expect("the root collation")
});

/// Compares by letters alone: case and accents do not count.
#[must_use]
pub fn compare_letters(one: &str, other: &str) -> Ordering {
    BASE.compare(one, other)
}

/// Compares as a name is sorted: letters first, then accents, then case.
#[must_use]
pub fn compare_names(one: &str, other: &str) -> Ordering {
    FULL.compare(one, other)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_alone_leave_out_case_and_accents() {
        assert_eq!(compare_letters("Été", "ete"), Ordering::Equal);
        assert_eq!(compare_letters("alpha", "Beta"), Ordering::Less);
        assert_eq!(compare_names("ete", "Été"), Ordering::Less);
        assert_eq!(compare_names("b", "A"), Ordering::Greater);
    }
}
