// SPDX-License-Identifier: Apache-2.0
//! How long it takes to add somebody another project knows, beside somebody nobody knows. A person of one project must not
//! learn from the time what the other project has.
//!
//! `cargo run --release -p ever-pinler-mod-people --example how_long_to_add` adds a thousand of each in turns and says the
//! middle value and the spread of both. Run it on a machine that does nothing else.
#![expect(clippy::print_stdout, reason = "it prints numbers for a person")]

use std::error::Error;
use std::sync::Arc;
use std::time::Instant;

use ever_pinler_core::env::Env;
use ever_pinler_core::id::{IdGenerator as _, SystemIds};
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_mod_people::PeopleModule;
use ever_pinler_module_api::Module as _;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_people_api::Contacts;
use ever_pinler_people_api::testing::with_address;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{Transactions as _, call_in, two_workspaces};
use ever_pinler_vault::MasterKeyVault;

/// How many of each.
const EACH: usize = 1_000;

/// The value a quarter, a half and three quarters are below, in microseconds.
fn quarters(mut times: Vec<u128>) -> [u128; 3] {
    times.sort_unstable();
    [1, 2, 3].map(|quarter| times[times.len() * quarter / 4])
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let database = TestDatabase::migrated(PeopleModule.migrations()).await;
    let db = database.app().await;
    let secret = ("PINLER_CREDENTIALS_SECRET".to_owned(), "7a".repeat(32));
    let env: Env<std::collections::HashMap<String, String>> = Env::from_source([secret].into());
    let variables = env.declared(&MasterKeyVault::variables());
    let variables = variables.map_err(|errors| format!("{errors:?}"))?;
    let vault = MasterKeyVault::read(&variables)?;
    let host = TestHost::new(db.clone()).vault(Arc::new(vault));
    let people = host.service::<dyn Contacts>(&PeopleModule);
    let [acme, _] = two_workspaces();
    let [here, elsewhere] = [(); 2].map(|()| ProjectId(SystemIds.next()));
    let add = async |project: ProjectId, address: String| -> Result<u128, Box<dyn Error>> {
        let begun = Instant::now();
        let txn = db.begin(acme.id).await;
        let wanted = with_address(project, &address);
        let found = people.find_or_create(&call_in(&acme), &txn, wanted).await;
        db.keep(txn).await;
        found?.map_err(|refused| refused.to_string())?;
        Ok(begun.elapsed().as_micros())
    };

    for number in 0..EACH {
        add(elsewhere, format!("known-{number}@example.com")).await?;
    }
    let (mut known, mut new) = (Vec::new(), Vec::new());
    for number in 0..EACH {
        let of_both = format!("known-{number}@example.com");
        let of_nobody = format!("new-{number}@example.com");
        // Whoever goes first may find a colder cache.
        if number % 2 == 0 {
            known.push(add(here, of_both).await?);
            new.push(add(here, of_nobody).await?);
        } else {
            new.push(add(here, of_nobody).await?);
            known.push(add(here, of_both).await?);
        }
    }
    for (name, times) in [("known elsewhere", known), ("new", new)] {
        let [low, middle, high] = quarters(times);
        println!("{name}: middle {middle} us, half of them between {low} and {high} us");
    }
    Ok(())
}
