// SPDX-License-Identifier: Apache-2.0
//! What the server asks of the module before it starts.

use ever_pinler_mod_visibility::VisibilityModule;
use ever_pinler_module_api::{Module as _, module_problems};
use ever_pinler_plugin_api::Version;

/// Its manifest, tables and data plan fit together.
#[test]
fn the_module_fits_together() {
    let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
    assert_eq!(
        module_problems(&VisibilityModule, &platform),
        Vec::<String>::new()
    );
}

/// A workspace can switch it off, and an operator can leave it out of a build.
#[test]
fn a_workspace_can_switch_it_off() {
    let manifest = VisibilityModule.manifest();
    assert!(!manifest.always_on);
    let names: Vec<_> = manifest
        .env
        .iter()
        .map(|variable| variable.name.as_str())
        .collect();
    let expected = [
        "PINLER_VISIBILITY_MAX_SAMPLES_PER_DAY",
        "PINLER_VISIBILITY_SWEEP_MINUTES",
        "PINLER_VISIBILITY_CITED_PAGE_READS_PER_DAY",
        "PINLER_VISIBILITY_RETENTION_MONTHS",
        "PINLER_VISIBILITY_DAILY_TEST_PROMPT",
        "PINLER_VISIBILITY_FREE_CHECK_DAILY",
    ];
    assert_eq!(names, expected);
}
