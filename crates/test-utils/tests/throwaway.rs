// SPDX-License-Identifier: Apache-2.0
//! The database of a test against a real server.
#![expect(clippy::expect_used, reason = "a test stops where it fails")]

use std::time::{Duration, Instant};

use ever_pinler_test_utils::{Addresses, OWNER_ROLE, RUNTIME_ROLE, ThrowawayDatabase};
use sqlx::{Connection, Executor, PgConnection};

async fn connect(address: &str) -> PgConnection {
    PgConnection::connect(address).await.expect("a connection")
}

async fn fill(addresses: &Addresses) {
    let mut owner = connect(&addresses.owner).await;
    owner
        .execute("CREATE TABLE pins (id int); INSERT INTO pins VALUES (1); GRANT SELECT ON pins TO PUBLIC")
        .await
        .expect("a table");
    // The connection stays open on purpose: a forgotten one must not stop the copies.
    std::mem::forget(owner);
}

async fn pins(address: &str) -> i64 {
    let mut connection = connect(address).await;
    let count = sqlx::query_scalar("SELECT count(*) FROM pins")
        .fetch_one(&mut connection)
        .await
        .expect("a number");
    connection.close().await.expect("closed");
    count
}

async fn exists(admin: &str, name: &str) -> bool {
    let mut connection = connect(admin).await;
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_database WHERE datname = $1)")
        .bind(name)
        .fetch_one(&mut connection)
        .await
        .expect("an answer")
}

#[tokio::test]
async fn each_test_has_a_copy_of_its_own() {
    let one = ThrowawayDatabase::filled("pins", fill).await;
    let other = ThrowawayDatabase::filled("pins", fill).await;
    let mut owner = connect(&one.addresses().owner).await;
    owner
        .execute("INSERT INTO pins VALUES (2)")
        .await
        .expect("a second pin");
    assert_eq!(pins(&one.addresses().owner).await, 2);
    assert_eq!(pins(&other.addresses().owner).await, 1);
}

#[tokio::test]
async fn the_two_roles_are_as_on_a_real_server() {
    let database = ThrowawayDatabase::empty().await;
    let roles = [
        (&database.addresses().owner, OWNER_ROLE),
        (&database.addresses().runtime, RUNTIME_ROLE),
    ];
    for (address, expected) in roles {
        let mut connection = connect(address).await;
        let question = "SELECT rolname::text, rolsuper OR rolbypassrls FROM pg_roles WHERE rolname = current_user";
        let (name, unbound): (String, bool) = sqlx::query_as(question)
            .fetch_one(&mut connection)
            .await
            .expect("the role");
        assert_eq!(name, expected);
        assert!(!unbound, "no row policy would bind {name}");
    }
    let mut runtime = connect(&database.addresses().runtime).await;
    let refused = runtime.execute("CREATE TABLE public.pins (id int)").await;
    assert!(refused.is_err(), "the runtime role makes no tables");
}

#[tokio::test]
async fn a_database_is_gone_afterwards_also_with_open_connections_and_after_a_failure() {
    let mut names = Vec::new();
    {
        let database = ThrowawayDatabase::empty().await;
        names.push(database.name().to_owned());
        let open = connect(&database.addresses().runtime).await;
        std::mem::forget(open);
        assert!(exists(&database.addresses().admin, database.name()).await);
    }
    let failing = tokio::spawn(async {
        let database = ThrowawayDatabase::empty().await;
        std::panic::panic_any(database.name().to_owned());
    });
    let name = failing.await.expect_err("it fails on purpose").into_panic();
    names.push(*name.downcast::<String>().expect("the name"));

    let other = ThrowawayDatabase::empty().await;
    for name in names {
        let gone = is_gone_soon(&other.addresses().admin, &name).await;
        assert!(gone, "{name} is still there");
    }
}

/// A test waits only a moment for the server to follow, so on a busy PC the database can outlive it a little.
async fn is_gone_soon(admin: &str, name: &str) -> bool {
    for _ in 0..60 {
        if !exists(admin, name).await {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    false
}

#[test]
fn tests_that_start_together_share_one_form() {
    let tests: Vec<_> = (0..8).map(|_| std::thread::spawn(one_of_many)).collect();
    for test in tests {
        assert_eq!(test.join().expect("a test"), 1);
    }
}

#[tokio::main(flavor = "current_thread")]
async fn one_of_many() -> i64 {
    let database = ThrowawayDatabase::filled("together", fill).await;
    pins(&database.addresses().runtime).await
}

/// A connection that is just being opened when the test ends must not hold up the end for a minute.
#[tokio::test]
async fn a_test_ends_while_a_connection_is_being_opened() {
    let database = ThrowawayDatabase::empty().await;
    let address = database.addresses().runtime.clone();
    let opening = tokio::spawn(async move { PgConnection::connect(&address).await.is_ok() });
    tokio::task::yield_now().await;
    let start = Instant::now();
    drop(database);
    assert!(start.elapsed() < Duration::from_secs(40));
    opening.abort();
}
