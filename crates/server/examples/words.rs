// SPDX-License-Identifier: Apache-2.0
//! A server with the modules of this build and the example module, for the tests of the web app: words to list and to add,
//! the settings of modules, and one owner.
//!
//! ```text
//! PINLER_WEB_DIR=<the built app> PINLER_DATA_DIR=<a folder> cargo run -p ever-pinler-server --example words
//! PINLER_DATA_DIR=<the same folder> ever-pinler-server open --no-browser
//! ```
//!
//! It makes a database of its own on the Postgres that `PINLER_TEST_DATABASE_URL` names and takes no other, so it never brings a table of the
//! example into a database somebody uses. Ctrl+C ends the server and removes the database. When the program was killed,
//! the tests of a later hour remove it.
#![expect(
    clippy::wildcard_imports,
    dead_code,
    unreachable_pub,
    reason = "the example module is written for tests and does more than a server asks of it"
)]

#[path = "../../module-api/tests/example_module/store.rs"]
mod store;
#[path = "../../module-api/tests/example_module/words.rs"]
mod words;

use std::collections::HashMap;
use std::error::Error;

use ever_pinler_api::compose;
use ever_pinler_core::env::{Env, ProcessEnv, Source};
use ever_pinler_metrics::start_log;
use ever_pinler_server::{Config, product, start};
use ever_pinler_test_utils::ThrowawayDatabase;

use crate::words::WordsModule;

/// What this program decides itself, and the environment for everything else.
struct Settings(HashMap<&'static str, String>);

impl Settings {
    fn of(database: &ThrowawayDatabase) -> Self {
        let addresses = database.addresses();
        Self(HashMap::from([
            ("PINLER_PROFILE", "desktop".to_owned()),
            ("DATABASE_URL", addresses.owner.clone()),
            ("PINLER_RUNTIME_DATABASE_URL", addresses.runtime.clone()),
        ]))
    }
}

impl Source for Settings {
    fn get(&self, name: &str) -> Option<String> {
        let own = self.0.get(name).cloned();
        own.or_else(|| ProcessEnv.get(name))
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let database = ThrowawayDatabase::empty().await;
    let env = Env::from_source(Settings::of(&database));
    let config = Config::read(&env, None)?;
    start_log(config.log.format, &config.log.filter)?;
    let registry = compose().module(WordsModule);
    let parts = product(&config, &env, &registry).await?;
    let server = start(&config, parts).await?;
    tokio::signal::ctrl_c().await?;
    server.stop().await;
    Ok(())
}
