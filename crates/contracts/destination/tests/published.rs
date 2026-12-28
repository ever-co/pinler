// SPDX-License-Identifier: Apache-2.0
//! The schemas of `destination.method@1` and `destination.pages@1` in `contracts/extensions/` are the ones the build
//! writes.
#![expect(clippy::expect_used, reason = "a test stops where it fails")]

use ever_pinler_core::contract::Contract;
use ever_pinler_destination_api::{DestinationMethod, DestinationPages};
use ever_pinler_plugin_api::testing::schemas::{changed, published, published_file};

fn is_the_committed_one<C: Contract + ?Sized>() {
    let file = published_file::<C>(env!("CARGO_MANIFEST_DIR"));
    let written = published::<C>();
    let committed = std::fs::read_to_string(&file).unwrap_or_default();
    if committed.is_empty() {
        let folder = file.parent().expect("a folder");
        std::fs::create_dir_all(folder).expect("the folder of the schemas");
        std::fs::write(&file, &written).expect("the schema written");
    }
    let committed = committed.replace("\r\n", "\n");
    assert!(
        !committed.is_empty(),
        "{} was missing and is written now: commit it",
        file.display()
    );
    assert_eq!(committed, written, "{}", changed(&file));
}

#[test]
fn the_published_schema_of_a_method_is_the_committed_one() {
    is_the_committed_one::<dyn DestinationMethod>();
}

#[test]
fn the_published_schema_of_the_pages_is_the_committed_one() {
    is_the_committed_one::<dyn DestinationPages>();
}
