// SPDX-License-Identifier: Apache-2.0
//! The web page of the module calls it through a client made from a document kept in the client package, until the
//! document of the whole API has the module. This keeps that document what the module answers.

use std::path::Path;

use ever_pinler_core::env::Env;
use ever_pinler_mod_audits::AuditsModule;
use ever_pinler_module_api::Module;
use serde_json::json;

/// Where the client package keeps it, from the folder of this crate.
const KEPT: &str = "../../../packages/runtime/api-client/src/audits/document.json";

#[test]
fn the_web_client_reads_the_operations_the_module_answers() {
    let (_, document, problems) = AuditsModule.router().into_parts();
    assert_eq!(problems, Vec::<String>::new());
    let mut document = serde_json::to_value(&document).expect("a document");
    document["info"] = json!({ "title": "Audits", "version": "1" });
    let written = serde_json::to_string_pretty(&document).expect("its text") + "\n";
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(KEPT);
    let rewrite = Env::process()
        .switch("PINLER_WRITE_DOCUMENT", false)
        .expect("a yes or a no");
    if rewrite {
        std::fs::write(&path, &written).expect("the document is written");
    }
    let kept = std::fs::read_to_string(&path)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    assert!(
        kept == written,
        "the document of the client differs: run this test with PINLER_WRITE_DOCUMENT=1"
    );
}
