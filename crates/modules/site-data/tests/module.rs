// SPDX-License-Identifier: Apache-2.0
//! What the server asks of the module before it starts.

use ever_pinler_mod_site_data::SiteDataModule;
use ever_pinler_module_api::{Module as _, module_problems};
use ever_pinler_plugin_api::Version;

/// Its manifest, tables and data plan fit together.
#[test]
fn the_module_fits_together() {
    let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
    assert_eq!(
        module_problems(&SiteDataModule, &platform),
        Vec::<String>::new()
    );
}

/// A workspace can switch it off, and an operator can leave it out of a build.
#[test]
fn a_workspace_can_switch_it_off() {
    let manifest = SiteDataModule.manifest();
    assert!(!manifest.always_on);
    let names: Vec<_> = manifest
        .env
        .iter()
        .map(|variable| variable.name.as_str())
        .collect();
    let expected = [
        "PINLER_SITE_DATA_FIRST_IMPORT_MONTHS",
        "PINLER_SITE_DATA_DAYS_PER_ATTEMPT",
    ];
    assert_eq!(names, expected);
}
