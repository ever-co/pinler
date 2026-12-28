// SPDX-License-Identifier: Apache-2.0
//! What the list "do not write" says to a sign-up.

use ever_pinler_delivery_api::{Block, Level};

use super::*;

fn asked(reasons: &[BlockReason]) -> Word {
    let who = Addressee::Contact(ContactId(Uuid::nil()));
    let blocks = reasons.iter();
    let blocks = blocks.map(|reason| Block::plain(Level::Project, *reason));
    weigh(&Standing::of(who, blocks.collect()))
}

#[test]
fn every_reason_has_its_word() {
    for reason in BlockReason::ALL {
        let expected = match reason {
            BlockReason::HardBounce
            | BlockReason::Complaint
            | BlockReason::Legal
            | BlockReason::Manual => Word::Barred,
            BlockReason::Erased => Word::Erased,
            BlockReason::UnsubscribeAll
            | BlockReason::NotThisProduct
            | BlockReason::NotThisAudience => Word::Left,
            BlockReason::NoProof
            | BlockReason::SourceForbids
            | BlockReason::Country
            | BlockReason::Example
            | BlockReason::NoAddress
            | BlockReason::SharedAddress => Word::Free,
        };
        assert_eq!(asked(&[reason]), expected, "{reason:?}");
    }
    assert_eq!(asked(&[]), Word::Free);
}

#[test]
fn the_heaviest_word_counts() {
    let left = BlockReason::UnsubscribeAll;
    let erased = BlockReason::Erased;
    assert_eq!(asked(&[left, erased]), Word::Erased);
    assert_eq!(asked(&[left, erased, BlockReason::Legal]), Word::Barred);
}
