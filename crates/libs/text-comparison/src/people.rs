// SPDX-License-Identifier: Apache-2.0
//! How many people each text needs.

use crate::{TEXTS, pairs};

/// How far from the middle of a normal curve a gap has to be, so that chance alone reaches it in 5 of 100 comparisons,
/// for one, three and six pairs. With more pairs each one gets its part of the 5.
const RARE: [(usize, f64); 3] = [
    (1, 1.959_963_984_540_054),
    (3, 2.393_979_799_818_51),
    (6, 2.638_257_273_476_751),
];

/// The same for a real gap that is seen in 80 of 100 comparisons.
const SEEN: f64 = 0.841_621_233_572_914_3;

/// How many people each text needs, so that a rise from the usual share to the wanted one is seen in about 80 of 100
/// comparisons, while two equal texts get a winner in at most 5 of 100. Shares are between 0 and 1.
///
/// None for a share that cannot be, for two equal shares, for other than two to four texts, and for a gap so small that
/// more than four thousand million people would be needed.
#[must_use]
pub fn people_needed(usual: f64, wanted: f64, texts: usize) -> Option<u32> {
    let is_share = |share: f64| share > 0.0 && share < 1.0;
    if !is_share(usual) || !is_share(wanted) || !TEXTS.contains(&texts) {
        return None;
    }
    let (_, rare) = RARE.into_iter().find(|&(count, _)| count == pairs(texts))?;
    let spread = usual * (1.0 - usual) + wanted * (1.0 - wanted);
    let needed = (rare + SEEN).powi(2) * spread;
    let gap = (usual - wanted).powi(2);
    let is_enough = |people: u32| f64::from(people) * gap >= needed;

    if !is_enough(u32::MAX) {
        return None;
    }
    let (mut too_few, mut enough) = (0, u32::MAX);
    while enough - too_few > 1 {
        let middle = too_few + (enough - too_few) / 2;
        if is_enough(middle) {
            enough = middle;
        } else {
            too_few = middle;
        }
    }
    Some(enough)
}
