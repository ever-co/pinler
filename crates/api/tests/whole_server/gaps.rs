// SPDX-License-Identifier: Apache-2.0
//! The contracts a part of this build asks for and no part of it fills. The test of the part itself runs beside a made-up
//! one, so only the whole build can show such a gap.

use std::collections::BTreeSet;

use ever_pinler_api::compose;

/// What nothing in this build fills yet. A text that waits for approval has no row in "Your turn" until then. The one that
/// puts a part for it into the build takes its line out here.
const OPEN: [&str; 4] = [
    "delivery.send@1",
    "delivery.senders@1",
    "destination.pages@1",
    "turns.list@1",
];

#[test]
fn every_contract_a_part_of_the_build_asks_for_is_filled_or_known_to_be_open() {
    let parts = compose().manifests();
    let provided = parts.iter().flat_map(|part| &part.provides);
    let provided: BTreeSet<_> = provided.map(|one| &one.contract).collect();
    let asked = parts
        .iter()
        .flat_map(|part| part.requires.iter().chain(&part.uses));
    let open = asked.filter(|contract| !provided.contains(contract));
    let open: BTreeSet<String> = open.map(ToString::to_string).collect();
    assert_eq!(open, OPEN.map(str::to_owned).into());
}
