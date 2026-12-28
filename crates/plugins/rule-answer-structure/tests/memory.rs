// SPDX-License-Identifier: Apache-2.0
//! A page whose headings lie in one another shares its whole text among all of them. Judging it takes a few times its
//! size, not its size for every heading.

use ever_pinler_core::contract::Answer;
use ever_pinler_page_rule_api::testing::conformance::sample_page;
use ever_pinler_page_rule_api::{Inspected, Inspection, PageMethod, PageRules as _};
use ever_pinler_plugin_rule_answer_structure::{AnswerStructure, RULE};
use ever_pinler_research_provider_api::Observed;
use ever_pinler_test_utils::{call_in, two_workspaces};
use peak_alloc::PeakAlloc;

#[global_allocator]
static MEMORY: PeakAlloc = PeakAlloc;

/// The size of the page in megabytes, as the allocator counts them.
const SIZE: f32 = 1.9;
/// The page itself, its tree and what the rule reads of it.
const TIMES: f32 = 8.0;

#[tokio::test]
async fn headings_inside_headings_take_a_few_times_the_size_of_their_page() {
    let open = "<h2><div>".repeat(2_000);
    let text = "word ".repeat(380_000);
    let page = sample_page(&format!("{open}{text}?"), PageMethod::Snapshot);
    let [workspace, _] = two_workspaces();
    let inspection = Inspection {
        page,
        rules: vec![RULE.to_owned()],
    };
    MEMORY.reset_peak_usage();
    let before = MEMORY.current_usage_as_mb();
    let judged: Answer<Inspected> = AnswerStructure
        .inspect(&call_in(&workspace), inspection)
        .await;
    let peak = MEMORY.peak_usage_as_mb() - before;
    assert!(peak < TIMES * SIZE, "it took {peak} MB");

    let judged = judged.expect("judged");
    let findings = &judged.rules[0].findings;
    let said = findings.iter().any(|finding| {
        let is_limit = |text: &String| text.starts_with("Only the first ");
        matches!(&finding.observation.value, Some(Observed::Text(text)) if is_limit(text))
    });
    assert!(
        said,
        "it says that it did not look at all of them: {findings:?}"
    );
}
