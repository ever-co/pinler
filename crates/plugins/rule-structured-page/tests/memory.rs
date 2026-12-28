// SPDX-License-Identifier: Apache-2.0
//! A block of structured data takes far more memory than it takes room in the page. Judging a page of nothing else takes
//! a few times its size.

use ever_pinler_page_rule_api::testing::conformance::sample_page;
use ever_pinler_page_rule_api::{Inspection, PageMethod, PageRules as _};
use ever_pinler_plugin_rule_structured_page::{RULE, StructuredPage};
use ever_pinler_test_utils::{call_in, two_workspaces};
use peak_alloc::PeakAlloc;
use serde_json::json;

#[global_allocator]
static MEMORY: PeakAlloc = PeakAlloc;

/// The size of each page in megabytes, as the allocator counts them.
const SIZE: f32 = 1.9;
/// The page itself, its tree, and one block of it as text and as values.
const TIMES: f32 = 8.0;

fn block(data: &str) -> String {
    format!("<script type=\"application/ld+json\">{data}</script>")
}

/// One block of many small objects, many blocks of a few thousand values each, and scripts inside one another, which a
/// drawing allows.
fn pages() -> [(&'static str, String, usize); 3] {
    let objects = format!("[{}0]", "{\"a\":1},".repeat(210_000));
    let some = block(&format!("[{}0]", "{\"a\":1},".repeat(4_000)));
    let nested = "<script type=\"application/ld+json\">[0]".repeat(2_000);
    let text = "word ".repeat(360_000);
    [
        ("one block", block(&objects), 0),
        ("many blocks", some.repeat(58), 16),
        ("nested blocks", format!("<svg>{nested}{text}"), 16),
    ]
}

#[tokio::test]
async fn structured_data_takes_a_few_times_the_size_of_its_page() {
    let [workspace, _] = two_workspaces();
    for (what, html, parsed) in pages() {
        let inspection = Inspection {
            page: sample_page(&html, PageMethod::Http),
            rules: vec![RULE.to_owned()],
        };
        drop(html);
        MEMORY.reset_peak_usage();
        let before = MEMORY.current_usage_as_mb();
        let judged = StructuredPage
            .inspect(&call_in(&workspace), inspection)
            .await;
        let peak = MEMORY.peak_usage_as_mb() - before;
        assert!(peak < TIMES * SIZE, "{what}: it took {peak} MB");

        let judged = judged.expect("judged");
        let coverage = &judged.rules[0].findings[0].observation;
        let details = coverage.details.as_ref().expect("its details");
        let reasons = details["limitations"].as_array().expect("the reasons");
        assert!(!reasons.is_empty(), "{what}: it says what it left out");
        assert_eq!(details["parsed"], json!(parsed), "{what}");
    }
}

#[tokio::test]
async fn a_block_with_too_many_values_is_named() {
    let [workspace, _] = two_workspaces();
    for (values, reasons) in [
        (
            9_999,
            json!(["A missing or unsupported context left a node uninterpreted."]),
        ),
        (
            10_000,
            json!(["A block with more than 10,000 values was not inspected."]),
        ),
    ] {
        let data = format!("{{\"a\":[{}0]}}", "0,".repeat(values - 2));
        let inspection = Inspection {
            page: sample_page(&block(&data), PageMethod::Http),
            rules: vec![RULE.to_owned()],
        };
        let call = call_in(&workspace);
        let judged = StructuredPage.inspect(&call, inspection);
        let judged = judged.await.expect("judged");
        let details = judged.rules[0].findings[0].observation.details.as_ref();
        let limitations = details.expect("its details")["limitations"].clone();
        let said: Vec<_> = limitations
            .as_array()
            .expect("the reasons")
            .iter()
            .map(|one| one["reason"].clone())
            .collect();
        assert_eq!(json!(said), reasons, "{values}");
    }
}
