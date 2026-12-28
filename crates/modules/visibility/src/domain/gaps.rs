// SPDX-License-Identifier: Apache-2.0
//! The prompts whose answers cite pages of competitors and never a page of the brand.

use std::collections::{BTreeMap, BTreeSet};

use uuid::Uuid;

/// The answers that have to cite a competitor before a prompt is a gap: one alone may be chance.
pub(crate) const ENOUGH: i64 = 2;

/// What the answers of one prompt cite of one domain in a period.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Cited {
    pub(crate) prompt: Uuid,
    pub(crate) domain: String,
    pub(crate) citations: i64,
    pub(crate) answers: i64,
}

/// Whose a domain is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Owner {
    Brand,
    Competitor(Uuid),
}

/// A prompt whose answers cite competitors only.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Gap {
    /// The citations of each competitor.
    pub(crate) competitors: BTreeMap<Uuid, i64>,
    /// The competitors' domains, the most cited first.
    pub(crate) domains: Vec<(String, i64)>,
    pub(crate) citations: i64,
    /// Whether so many answers cite one of them that two are certain. Else the answers themselves decide.
    pub(crate) certain: bool,
}

/// The gaps among what the answers of each prompt cite.
pub(crate) fn gaps(cited: &[Cited], owner: impl Fn(&str) -> Option<Owner>) -> BTreeMap<Uuid, Gap> {
    let mut covered = BTreeSet::new();
    let mut found: BTreeMap<Uuid, Gap> = BTreeMap::new();
    for one in cited {
        match owner(&one.domain) {
            Some(Owner::Brand) => {
                covered.insert(one.prompt);
            }
            Some(Owner::Competitor(company)) => {
                let gap = found.entry(one.prompt).or_default();
                *gap.competitors.entry(company).or_default() += one.citations;
                gap.domains.push((one.domain.clone(), one.citations));
                gap.citations += one.citations;
                gap.certain |= one.answers >= ENOUGH;
            }
            None => {}
        }
    }
    found.retain(|prompt, gap| !covered.contains(prompt) && gap.citations >= ENOUGH);
    for gap in found.values_mut() {
        gap.domains
            .sort_by(|one, other| other.1.cmp(&one.1).then_with(|| one.0.cmp(&other.0)));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    const RIVAL: Uuid = Uuid::from_u128(9);

    fn cited(prompt: u128, domain: &str, citations: i64, answers: i64) -> Cited {
        Cited {
            prompt: Uuid::from_u128(prompt),
            domain: domain.to_owned(),
            citations,
            answers,
        }
    }

    fn owner(domain: &str) -> Option<Owner> {
        match domain {
            "brand.example.com" => Some(Owner::Brand),
            "rival.example.com" | "shop.example.net" => Some(Owner::Competitor(RIVAL)),
            _ => None,
        }
    }

    #[test]
    fn a_gap_cites_a_competitor_twice_and_the_brand_never() {
        let found = gaps(
            &[
                cited(1, "rival.example.com", 3, 3),
                cited(1, "reviews.example.org", 9, 9),
                cited(2, "rival.example.com", 5, 5),
                cited(2, "brand.example.com", 1, 1),
                cited(3, "rival.example.com", 1, 1),
                cited(4, "reviews.example.org", 7, 7),
            ],
            owner,
        );
        let only: Vec<Uuid> = found.keys().copied().collect();
        assert_eq!(only, [Uuid::from_u128(1)]);
        let gap = &found[&Uuid::from_u128(1)];
        assert_eq!(gap.citations, 3, "pages of nobody tracked do not count");
        assert_eq!(gap.competitors[&RIVAL], 3);
        assert!(gap.certain);
    }

    #[test]
    fn two_domains_once_each_may_stand_in_one_answer() {
        let once = [
            cited(1, "rival.example.com", 1, 1),
            cited(1, "shop.example.net", 1, 1),
        ];
        let found = gaps(&once, owner);
        let gap = &found[&Uuid::from_u128(1)];
        assert!(!gap.certain, "the answers have to say whether they are two");
        assert_eq!(gap.domains.len(), 2);
    }
}
