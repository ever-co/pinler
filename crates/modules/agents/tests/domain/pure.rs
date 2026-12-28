// SPDX-License-Identifier: Apache-2.0
//! What `domain` may not use, and the form of the file of limits.

use std::fs;
use std::path::PathBuf;

use ever_pinler_mod_agents::domain::limits::Limits;

fn crate_folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A rule that asks a table, a clock or another part can be answered by it, and then it is no rule.
#[test]
fn the_rules_ask_no_database_no_clock_and_no_other_part() {
    let foreign = [
        "sea_orm",
        "ever_pinler_db",
        "ever_pinler_mod_",
        "module_api",
        "Instant",
        "SystemTime",
        "now_utc",
        "now_local",
        "tokio",
        "std::env",
        "std::fs",
        "std::net",
        "async fn",
    ];
    let mut read = 0;
    for entry in fs::read_dir(crate_folder().join("src/domain")).unwrap() {
        let path = entry.unwrap().path();
        let text = fs::read_to_string(&path).unwrap();
        for name in foreign {
            assert!(!text.contains(name), "{}: {name}", path.display());
        }
        read += 1;
    }
    assert!(read >= 9, "{read} files");
}

/// The file that editors read beside the limits. It is written from the type.
#[test]
fn the_schema_of_the_limits_is_that_of_the_type() {
    let mut wanted = serde_json::to_string_pretty(&schemars::schema_for!(Limits)).unwrap();
    wanted.push('\n');
    let file = crate_folder().join("data/limits.schema.json");
    if !file.exists() {
        fs::write(&file, &wanted).unwrap();
        panic!("limits.schema.json was written: read it, commit it and run the test again");
    }
    let kept = fs::read_to_string(&file).unwrap().replace("\r\n", "\n");
    assert!(
        kept == wanted,
        "limits.schema.json differs: delete it and run the test again to write it"
    );
}
