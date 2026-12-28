// SPDX-License-Identifier: Apache-2.0
//! Prints how long the database of a test takes: `cargo run -p ever-pinler-test-utils --example how_long`. The promise
//! is less than 300 ms on a PC that has nothing else to do.
#![expect(
    clippy::expect_used,
    clippy::print_stdout,
    reason = "it prints numbers for a person"
)]

use std::time::{Duration, Instant};

use ever_pinler_test_utils::ThrowawayDatabase;
use sqlx::{Connection, PgConnection};

const ROUNDS: usize = 10;

#[tokio::main(flavor = "current_thread")]
async fn main() {
    drop(ThrowawayDatabase::empty().await);
    let mut made = Vec::new();
    let mut connected = Vec::new();
    let mut removed = Vec::new();
    for _ in 0..ROUNDS {
        let start = Instant::now();
        let database = ThrowawayDatabase::empty().await;
        made.push(start.elapsed());
        let start = Instant::now();
        let connection = PgConnection::connect(&database.addresses().owner).await;
        connected.push(start.elapsed());
        drop(connection.expect("a connection"));
        let start = Instant::now();
        drop(database);
        removed.push(start.elapsed());
    }
    println!("made      {:?}", middle(made));
    println!("connected {:?}", middle(connected));
    println!("removed   {:?}", middle(removed));
}

fn middle(mut times: Vec<Duration>) -> Duration {
    times.sort_unstable();
    times[ROUNDS / 2]
}
