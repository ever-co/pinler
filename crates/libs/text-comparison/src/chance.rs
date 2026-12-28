// SPDX-License-Identifier: Apache-2.0
//! How often chance alone makes a gap as wide as the one that was seen: the exact test after Fisher, to both sides.

use std::iter::successors;

use crate::Text;

/// What is so much rarer than the most likely case adds nothing that can be seen in the sum.
const NOTHING: f64 = 1e-18;

/// Two cases are equally likely when they differ by less than this part. The last places of the numbers are not exact.
const SAME: f64 = 1e-7;

/// If the two texts were equally good: how often the same number of clicks would be spread as unevenly as here, or
/// more so. From 0 to 1.
///
/// The people and the clicks of both together are taken as they are. Then only the clicks of the first text can vary.
/// The weight of each number of them comes from the one beside it, beginning at the most likely one, so no factorial is
/// needed and nothing gets too large.
pub(crate) fn chance(one: Text, two: Text) -> f64 {
    let (first, second) = (f64::from(one.people), f64::from(two.people));
    let clicks = f64::from(one.did) + f64::from(two.did);
    let seen = f64::from(one.did);
    let most_likely = ((first + 1.0) * (clicks + 1.0) / (first + second + 2.0)).floor();

    let still_counts = |(at, weight): (f64, f64)| (weight > NOTHING).then_some((at, weight));
    let more = successors(Some((most_likely, 1.0)), |&(at, weight)| {
        let up = (clicks - at) * (first - at) / ((at + 1.0) * (second - clicks + at + 1.0));
        still_counts((at + 1.0, weight * up))
    });
    let fewer = successors(Some((most_likely, 1.0)), |&(at, weight)| {
        let down = at * (second - clicks + at) / ((clicks - at + 1.0) * (first - at + 1.0));
        still_counts((at - 1.0, weight * down))
    });
    let all = more.chain(fewer.skip(1));

    let limit = all
        .clone()
        .find(|(at, _)| (at - seen).abs() < 0.5)
        .map_or(0.0, |(_, weight)| weight * (1.0 + SAME));
    let (rare, sum) = all.fold((0.0, 0.0), |(rare, sum), (_, weight)| {
        let part = if weight <= limit { weight } else { 0.0 };
        (rare + part, sum + weight)
    });
    rare / sum
}
