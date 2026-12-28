// SPDX-License-Identifier: Apache-2.0
//! The schema a contract publishes in `contracts/extensions/`, so a plugin in another language or another process is
//! written against the same messages. The file is committed; a test of the contract compares it with what the build
//! writes, so a change of a message fails until the file is written again and reviewed.

use std::path::PathBuf;

use ever_pinler_core::contract::{Contract, Envelope};
use serde_json::json;

/// The folder of the committed schemas, from the folder of a contract crate (`crates/contracts/<name>`).
#[must_use]
pub fn published_folder(crate_folder: &str) -> PathBuf {
    PathBuf::from(crate_folder).join("../../../contracts/extensions")
}

/// The committed file of `C`, named after the contract and its major: `model.chat@1.json`.
#[must_use]
pub fn published_file<C: Contract + ?Sized>(crate_folder: &str) -> PathBuf {
    published_folder(crate_folder).join(format!("{}.json", C::CONTRACT))
}

/// What `C` publishes: its name, its kind of seam, the envelope every call travels in, and every operation with the
/// schema of its input, its answer and, where it answers in pieces, of one piece. Written as the file holds it.
#[must_use]
pub fn published<C: Contract + ?Sized>() -> String {
    let document = json!({
        "contract": C::CONTRACT,
        "seam": C::SEAM,
        "envelope": schemars::schema_for!(Envelope),
        "error": schemars::schema_for!(ever_pinler_core::contract::CallError),
        "operations": C::operations(),
    });
    let mut text = serde_json::to_string_pretty(&document).expect("a schema");
    text.push('\n');
    text
}

/// What a test says when the committed file differs.
#[must_use]
pub fn changed(file: &std::path::Path) -> String {
    format!(
        "the messages of this contract changed: delete {} and run the test again to write it, then review the difference. \
         A change that is no addition needs a new major version",
        file.display()
    )
}
