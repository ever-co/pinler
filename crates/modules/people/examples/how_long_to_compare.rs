// SPDX-License-Identifier: Apache-2.0
//! How long the nightly compare of a project with a hundred thousand people takes.
//!
//! `cargo run --release -p ever-pinler-mod-people --example how_long_to_compare` adds them, one of a hundred twice, and
//! compares them two times: when every pair is new, and when nothing changed. Run it on a machine that does nothing else.
#![expect(clippy::print_stdout, reason = "it prints numbers for a person")]

use std::error::Error;
use std::sync::Arc;
use std::time::Instant;

use ever_pinler_core::env::Env;
use ever_pinler_core::id::{IdGenerator as _, SystemIds};
use ever_pinler_core::name::TableName;
use ever_pinler_db::Db;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_mod_people::PeopleModule;
use ever_pinler_module_api::Module as _;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_people_api::Contacts;
use ever_pinler_people_api::testing::with_address;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{Transactions as _, call_in, two_workspaces};
use ever_pinler_vault::MasterKeyVault;
use sea_orm::ConnectionTrait as _;
use sea_orm::sea_query::{Alias, Expr, ExprTrait as _, Query};
use time::Duration;
use tokio::task::JoinSet;

const PEOPLE: usize = 100_000;

/// How many are added in one transaction.
const AT_ONCE: usize = 500;

/// One of so many is there twice.
const TWICE: usize = 100;

/// How many work at the same company.
const COLLEAGUES: usize = 10;

/// How many add people beside each other.
const HANDS: usize = 4;

/// Adds the people with these numbers in one transaction.
async fn add(db: &Db, people: &dyn Contacts, project: ProjectId, numbers: &[usize]) {
    let [acme, _] = two_workspaces();
    let txn = db.begin(acme.id).await;
    for number in numbers {
        let who = match number % TWICE {
            0 => format!("person-{}+news", number + 1),
            _ => format!("person-{number}"),
        };
        let address = format!("{who}@company-{}.example.com", number / COLLEAGUES);
        let mut wanted = with_address(project, &address);
        wanted.profile.first_name = Some(format!("First{number}"));
        wanted.profile.last_name = Some(format!("Last{}", number % 1_000));
        wanted.profile.phone = Some(format!("+34 555 {number:06}"));
        let found = people.find_or_create(&call_in(&acme), &txn, wanted).await;
        assert!(matches!(found, Ok(Ok(_))), "person {number} was not added");
    }
    db.keep(txn).await;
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
    let project = ProjectId(SystemIds.next());

    let begun = Instant::now();
    let mut hands = JoinSet::new();
    for hand in 0..HANDS {
        let (db, people) = (db.clone(), Arc::clone(&people));
        hands.spawn(async move {
            // Colleagues are added by the same hand: two transactions would wait for each other at their company.
            let each = PEOPLE / HANDS;
            let numbers: Vec<usize> = (hand * each..(hand + 1) * each).collect();
            for numbers in numbers.chunks(AT_ONCE) {
                add(&db, people.as_ref(), project, numbers).await;
            }
        });
    }
    while let Some(done) = hands.join_next().await {
        done?;
    }
    println!("{PEOPLE} people added in {:.0?}", begun.elapsed());

    let cx = host.context(&PeopleModule);
    host.clock().advance(Duration::DAY);
    let begun = Instant::now();
    for clock in PeopleModule.tasks() {
        let asked = clock.handler.run(&cx).await;
        asked.map_err(|error| format!("{error:?}"))?;
    }
    println!("the server found the project in {:.2?}", begun.elapsed());
    let job = host.jobs().into_iter().next().ok_or("no compare")?;
    let declared = PeopleModule.jobs();
    let mut declared = declared.iter();
    let compare = declared.find(|one| one.kind == job.kind);
    let compare = compare.ok_or("no such job")?;
    for when in ["when every pair is new", "when nothing changed"] {
        let begun = Instant::now();
        let done = compare.handler.run(&cx, &job).await;
        done.map_err(|error| format!("{error:?}"))?;
        println!("compared in {:.2?} {when}", begun.elapsed());
    }
    let pairs = TableName::from_static("people_duplicates");
    let count = Query::select()
        .expr_as(Expr::col("id").count(), "pairs")
        .from(Alias::new(pairs.as_str()))
        .to_owned();
    let owner = database.owner().await.txn().await?;
    let count = owner.conn().query_one(&count).await?.ok_or("no count")?;
    let count: i64 = count.try_get("", "pairs")?;
    println!("{count} pairs");
    Ok(())
}
