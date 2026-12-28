// SPDX-License-Identifier: Apache-2.0
//! The schema of `recommendation.rule@1` in `contracts/extensions/` is the one the build writes.

use ever_pinler_plugin_api::testing::schemas::{changed, published, published_file};
use ever_pinler_recommendation_rule_api::RecommendationRules;

#[test]
fn the_published_schema_is_the_committed_one() {
    let file = published_file::<dyn RecommendationRules>(env!("CARGO_MANIFEST_DIR"));
    let written = published::<dyn RecommendationRules>();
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
