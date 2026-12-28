// SPDX-License-Identifier: Apache-2.0
//! Which sources one of two periods has and the other has not: seen from now, the new ones; seen from the period
//! before, the ones that are gone. One answer is chance, so a source counts once at least two answers cite it.

/// The answers that make a source count. An answer that cites two pages of a domain is one answer.
pub(crate) const COUNTS: i64 = 2;

/// Whether a source belongs to one period only, from the answers that cite it in this one and in the other.
pub(crate) const fn only_here(here: i64, there: i64) -> bool {
    here >= COUNTS && there == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_source_is_new_from_its_second_answer_and_only_when_it_had_none() {
        assert!(only_here(2, 0));
        for (here, there) in [(1, 0), (9, 1), (0, 2), (0, 0)] {
            assert!(!only_here(here, there), "{here} here, {there} there");
        }
    }
}
