// SPDX-License-Identifier: Apache-2.0
//! The fake keeps the rules of a source-control host, every failure sentence included.

mod bench;

use bench::FakeBench;
use ever_pinler_plugin_source_fake::{FakeHost, SAMPLE_UPSTREAM};
use ever_pinler_source_control_api::testing::conformance;

#[tokio::test]
async fn the_fake_keeps_the_rules_of_a_source_control_host() {
    let host = FakeHost::sample();
    conformance::source(&FakeBench(host.clone())).await;
    let pulls = host.pulls(SAMPLE_UPSTREAM);
    let numbers: Vec<u64> = pulls.iter().map(|pull| pull.number).collect();
    assert_eq!(
        numbers,
        [1, 3, 5],
        "one pull request a round, each interrupted send included"
    );
}
