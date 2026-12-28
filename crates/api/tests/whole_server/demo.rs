// SPDX-License-Identifier: Apache-2.0
//! What the public demo does in the background. A demo never asks another service and never spends money, so its server
//! leaves every other job in the queue.

use std::collections::{BTreeSet, HashMap};

use ever_pinler_api::compose;
use ever_pinler_core::PLATFORM_VERSION;
use ever_pinler_core::env::Env;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_host::Installation;

/// The jobs that work on the rows of Pinler alone. Who adds one here has read that its handler asks nobody.
const OF_A_DEMO: [&str; 7] = [
    "people/compare-people",
    "people/forget-fields",
    "submissions/fill-demo",
    "toolbox/end-lost-run",
    "toolbox/erase-runs",
    "visibility/count-days",
    "visibility/delete-tracking",
];

#[test]
fn a_demo_does_the_work_on_its_own_rows_and_no_other() {
    let version = Version::parse(PLATFORM_VERSION).expect("a version");
    let nothing_set = Env::from_source(HashMap::<String, String>::new());
    let installation = Installation::of(&compose(), &nothing_set, &version);
    let installation = installation.expect("a sound build");
    let mut found = BTreeSet::new();
    for module in installation.modules() {
        let jobs = module.module.jobs().into_iter();
        for job in jobs.filter(|job| job.runs_on_demo) {
            assert!(!job.spends_money, "{}/{}", module.id, job.kind);
            found.insert(format!("{}/{}", module.id, job.kind));
        }
    }
    assert_eq!(found, BTreeSet::from(OF_A_DEMO.map(str::to_owned)));
}
