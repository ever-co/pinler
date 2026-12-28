// SPDX-License-Identifier: Apache-2.0
//! File access for the schema checks belongs to the test harness.

use std::path::Path;

use ever_pinler_core::contract::Contract;
use ever_pinler_plugin_api::testing::schemas::{changed, published, published_file};

/// Compares the committed schema of `C` with what the build writes. A missing file is written, folder included, and the
/// test fails so that it gets committed. The line endings of a checkout do not count.
///
/// # Panics
///
/// When the file was missing, could not be written, or differs.
pub fn assert_published<C: Contract + ?Sized>(crate_folder: &str) {
    let file = published_file::<C>(crate_folder);
    let said = compare_published(&file, &published::<C>()).err();
    assert!(said.is_none(), "{}", said.unwrap_or_default());
}

/// The comparison of [`assert_published`] for any file: what the test says, when it fails.
///
/// # Errors
///
/// The file was missing and is written now, it could not be written, or it differs from `written`.
pub fn compare_published(file: &Path, written: &str) -> Result<(), String> {
    let committed = std::fs::read_to_string(file).unwrap_or_default();
    if committed.is_empty() {
        let folder = file.parent().unwrap_or(file);
        let made = std::fs::create_dir_all(folder).and_then(|()| std::fs::write(file, written));
        let shown = file.display();
        made.map_err(|error| format!("{shown} could not be written: {error}"))?;
        return Err(format!("{shown} was missing and is written now: commit it"));
    }
    let committed = committed.replace("\r\n", "\n");
    if committed != written {
        return Err(changed(file));
    }
    Ok(())
}
