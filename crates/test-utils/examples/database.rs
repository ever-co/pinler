// SPDX-License-Identifier: Apache-2.0
//! An empty database for a test that is not written in Rust, such as one in a browser.
//!
//! It prints two lines, the address for the owner of the tables and the one for a running server. The database is gone as
//! soon as the input of this program ends, which also happens when the test that started it is killed.
#![expect(clippy::print_stdout, reason = "the caller reads the addresses there")]

use std::io::Read as _;

use ever_pinler_test_utils::ThrowawayDatabase;

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let database = ThrowawayDatabase::empty().await;
    println!("{}", database.addresses().owner);
    println!("{}", database.addresses().runtime);
    let ended = tokio::task::spawn_blocking(|| std::io::stdin().read_to_end(&mut Vec::new()));
    ended.await??;
    drop(database);
    Ok(())
}
