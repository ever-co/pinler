// SPDX-License-Identifier: Apache-2.0
//! The address of a link can be a hundred times as long as the link in the page. Counting the links of a page takes
//! little more than the page and its tree.

use std::fmt::Write as _;
use std::sync::Arc;

use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::contract::{Answer, AnyContract, CallError, ContractRef};
use ever_pinler_core::name::PartId;
use ever_pinler_page_reader::Waits;
use ever_pinler_page_reader::html::Tree;
use ever_pinler_plugin_api::host::{Contracts, HostHandle};
use ever_pinler_plugin_api::plugin::Plugin as _;
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_plugin_research_page_audit::{AUDIT, ResearchPageAudit, SiteAudit};
use ever_pinler_research_provider_api::testing::conformance::sample_project;
use ever_pinler_research_provider_api::{Observed, ResearchProvider as _, RunRequest};
use ever_pinler_test_utils::{TEST_NOW, call_in, two_workspaces};
use peak_alloc::PeakAlloc;
use serde_json::json;

#[global_allocator]
static MEMORY: PeakAlloc = PeakAlloc;

const LINKS: usize = 60_000;

/// An installation without page rules.
struct NoRules;

impl Contracts for NoRules {
    fn find(&self, contract: &ContractRef) -> Answer<AnyContract> {
        Err(CallError::halt("broken_part", contract.to_string()))
    }

    fn every(&self, _: &ContractRef) -> Answer<Vec<(PartId, Answer<AnyContract>)>> {
        Ok(Vec::new())
    }
}

/// What the work held at most beside what was held before, in megabytes.
fn peak_since(before: f32) -> f32 {
    MEMORY.peak_usage_as_mb() - before
}

// The clock stands still: reading ends after a few seconds, and a machine with much to do is slower than that.
#[tokio::test(start_paused = true)]
async fn links_under_a_long_address_take_a_few_times_the_size_of_their_page() {
    let before = MEMORY.current_usage_as_mb();
    let folder = "a".repeat(1_900);
    let mut page = format!("<base href=\"https://salon.example.com/{folder}/\">");
    for link in 0..LINKS {
        write!(page, "<a href={link}>x</a>").expect("a text takes all");
    }
    page.shrink_to_fit();
    let size = MEMORY.current_usage_as_mb() - before;

    let before = MEMORY.current_usage_as_mb();
    MEMORY.reset_peak_usage();
    let tree = Tree::read(&page, &Waits::from_now()).expect("a tree");
    drop(tree);
    let tree = peak_since(before);

    let clock = Arc::new(FixedClock::at(TEST_NOW));
    let host = HostHandle::builder(ResearchPageAudit.manifest().id, clock);
    let host = host.outbound(Arc::new(Recorded::from_files(&["{\"exchanges\":[]}"])));
    let audit = SiteAudit::new(host.contracts(Arc::new(NoRules)).build());
    let [workspace, _] = two_workspaces();
    let asked = RunRequest {
        operation: AUDIT.to_owned(),
        input: serde_json::from_value(json!({ "html": page })).expect("the form"),
        project: sample_project(),
    };
    drop(page);
    let before = MEMORY.current_usage_as_mb();
    MEMORY.reset_peak_usage();
    let result = audit.run(&call_in(&workspace), asked).await;
    let peak = peak_since(before);

    let result = result.expect("the findings");
    let mut rows = result.observations.iter();
    let row = rows.find(|row| row.label == "Internal link destinations");
    let count = row.and_then(|row| row.value.clone());
    assert_eq!(count, Some(Observed::Number(LINKS.into())));
    assert!(
        peak < tree + 6.0 * size,
        "{peak} MB for a page of {size} MB, whose tree takes {tree} MB"
    );
}
