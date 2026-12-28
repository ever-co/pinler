// SPDX-License-Identifier: Apache-2.0
//! A database that exists for one test.
//!
//! Migrating a database takes much longer than copying one. So the first test of a test program fills a form, a
//! database nobody connects to, and every test gets a copy of it. Cargo builds a new program when a migration changes,
//! and a new program makes a new form.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use ever_pinler_core::clock::{Clock, SystemClock};
use ever_pinler_core::env::Env;
use ever_pinler_core::id::{IdGenerator, SystemIds};
use sqlx::{AssertSqlSafe, Connection, Executor, PgConnection};
use url::Url;

/// The setting with the address of a Postgres server for tests, as a user who may do everything.
pub const TEST_DATABASE_URL: &str = "PINLER_TEST_DATABASE_URL";

/// The role that owns the databases and the tables in them. It may not do everything, as on a real server.
pub const OWNER_ROLE: &str = "pinler_test_owner";

/// The role a server works with where the operator gave it one that does not own the tables.
pub const RUNTIME_ROLE: &str = "pinler_test_runtime";

/// The password of both roles, which exist on test servers only.
const ROLE_PASSWORD: &str = "made-up-for-tests";

/// After so many seconds a database of this build folder was left behind by a test that was killed.
const LEFT_BEHIND_AFTER: i64 = 3600;

/// How long the end of a test tries to reach the server.
const REACHING: Duration = Duration::from_secs(30);

/// How long the end of a test waits for its database to go, once the server has the order.
const REMOVAL: Duration = Duration::from_secs(3);

/// How to reach one database, as each of three users.
#[derive(Debug, Clone)]
pub struct Addresses {
    /// As the role that owns the tables.
    pub owner: String,
    /// As a role that does not.
    pub runtime: String,
    /// As a user who may do everything, for what a test checks behind the back of the code.
    pub admin: String,
}

impl Addresses {
    fn of(server: &Url, database: &str) -> Self {
        Self {
            owner: address(server, database, Some(OWNER_ROLE)),
            runtime: address(server, database, Some(RUNTIME_ROLE)),
            admin: address(server, database, None),
        }
    }
}

fn address(server: &Url, database: &str, role: Option<&str>) -> String {
    let mut address = server.clone();
    address.set_path(database);
    if let Some(role) = role {
        address
            .set_username(role)
            .expect("an address with a user name");
        address
            .set_password(Some(ROLE_PASSWORD))
            .expect("an address with a password");
    }
    address.into()
}

/// A database that exists for one test. It is gone when this is dropped, also when the test fails.
#[derive(Debug)]
pub struct ThrowawayDatabase {
    server: Url,
    name: String,
    addresses: Addresses,
}

impl ThrowawayDatabase {
    /// A database with nothing in it.
    pub async fn empty() -> Self {
        Self::filled("", async |_| ()).await
    }

    /// A copy of the form `key` of this test program. `fill` makes the form; it runs once for all tests and closes every
    /// connection it opened.
    pub async fn filled(key: &str, fill: impl AsyncFnOnce(&Addresses)) -> Self {
        let server = test_server();
        let mut admin = connect(&server).await;
        let form = Form::of_this_program(key);
        if !form.is_ready(&mut admin).await {
            form.make(&server, fill).await;
        }
        let name = form.copy(&mut admin).await;
        admin.close().await.expect("a closed connection");
        let addresses = Addresses::of(&server, &name);
        Self {
            server,
            name,
            addresses,
        }
    }

    /// How to reach it.
    #[must_use]
    pub const fn addresses(&self) -> &Addresses {
        &self.addresses
    }

    /// Its name on the server.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }
}

impl Drop for ThrowawayDatabase {
    /// The runtime of the test stands still while this runs, so the work gets a thread and a runtime of its own.
    ///
    /// The server removes a database only when every connection it is just opening got that far. One that this very
    /// runtime is opening would never get there, so the second wait is short: the server follows the order even when
    /// nobody waits for it any more.
    fn drop(&mut self) {
        let (server, name) = (self.server.clone(), self.name.clone());
        let (ordered, order) = mpsc::sync_channel(1);
        let (done, end) = mpsc::sync_channel::<()>(1);
        std::thread::spawn(move || {
            let _ = remove_from(&server, &name, &ordered);
            drop(done);
        });
        if order.recv_timeout(REACHING).is_ok() {
            let _ = end.recv_timeout(REMOVAL);
        }
    }
}

/// A database that stays in spite of this is removed with the ones left behind.
fn remove_from(
    server: &Url,
    name: &str,
    ordered: &mpsc::SyncSender<()>,
) -> Result<(), sqlx::Error> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        let mut admin = PgConnection::connect(server.as_str()).await?;
        let _ = ordered.send(());
        remove(&mut admin, name).await?;
        admin.close().await
    })
}

fn test_server() -> Url {
    let address = Env::process().required(TEST_DATABASE_URL).expect(
        "the tests need a Postgres server: run `just db`, then set PINLER_TEST_DATABASE_URL to \
         postgres://postgres:postgres@127.0.0.1:55418/postgres",
    );
    Url::parse(&address).expect("PINLER_TEST_DATABASE_URL is an address")
}

async fn connect(server: &Url) -> PgConnection {
    PgConnection::connect(server.as_str())
        .await
        .expect("the server PINLER_TEST_DATABASE_URL names answers")
}

/// Every name in these statements is made in this file and holds nothing but letters, digits and underscores.
async fn run(admin: &mut PgConnection, statement: String) -> Result<(), sqlx::Error> {
    admin.execute(AssertSqlSafe(statement)).await.map(drop)
}

async fn remove(admin: &mut PgConnection, database: &str) -> Result<(), sqlx::Error> {
    let statement = format!("DROP DATABASE IF EXISTS {database} WITH (FORCE)");
    run(admin, statement).await
}

fn digest(value: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

/// A filled database tests are copied from.
struct Form {
    /// Stands for the build folder, so nobody removes the databases of another one.
    place: String,
    /// The forms this program made for the same key, whatever its build.
    family: String,
    name: String,
}

impl Form {
    fn of_this_program(key: &str) -> Self {
        let program = std::env::current_exe().expect("the path of the test program");
        Self::of(&program, key)
    }

    fn of(program: &Path, key: &str) -> Self {
        let place = format!("{:08x}", digest(program.parent()) >> 32);
        let family = format!("pinler_form_{place}_{:016x}", digest((program, key)));
        let file = std::fs::metadata(program).expect("the test program");
        let built = (file.modified().expect("its date"), file.len());
        Self {
            name: format!("{family}_{:016x}", digest(built)),
            place,
            family,
        }
    }

    async fn is_ready(&self, admin: &mut PgConnection) -> bool {
        let question =
            "SELECT EXISTS (SELECT 1 FROM pg_database WHERE datname = $1 AND datistemplate)";
        sqlx::query_scalar(question)
            .bind(&self.name)
            .fetch_one(admin)
            .await
            .expect("the list of databases")
    }

    /// Makes it, unless another test was faster. The connection holds a lock on the name until it is closed.
    async fn make(&self, server: &Url, fill: impl AsyncFnOnce(&Addresses)) {
        let mut admin = connect(server).await;
        sqlx::query("SELECT pg_advisory_lock($1)")
            .bind(digest(&self.name).cast_signed())
            .execute(&mut admin)
            .await
            .expect("the lock of the form");
        if !self.is_ready(&mut admin).await {
            self.clean_up(&mut admin).await;
            make_role(&mut admin, OWNER_ROLE).await;
            make_role(&mut admin, RUNTIME_ROLE).await;
            let create = format!("CREATE DATABASE {} OWNER {OWNER_ROLE}", self.name);
            run(&mut admin, create).await.expect("a new database");
            fill(&Addresses::of(server, &self.name)).await;
            self.finish(&mut admin).await;
        }
        admin.close().await.expect("a closed connection");
    }

    /// Only a database nobody is connected to can be copied.
    async fn finish(&self, admin: &mut PgConnection) {
        let shut = format!("ALTER DATABASE {} WITH ALLOW_CONNECTIONS false", self.name);
        run(admin, shut).await.expect("no new connection");
        sqlx::query("SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE datname = $1")
            .bind(&self.name)
            .execute(&mut *admin)
            .await
            .expect("no open connection");
        let ready = format!("ALTER DATABASE {} WITH IS_TEMPLATE true", self.name);
        run(admin, ready).await.expect("a form");
    }

    async fn copy(&self, admin: &mut PgConnection) -> String {
        let made = SystemClock.now().unix_timestamp();
        let id = SystemIds.next().simple().to_string();
        let name = format!("pinler_test_{}_{made:x}_{}", self.place, &id[16..]);
        let statement = format!(
            "CREATE DATABASE {name} OWNER {OWNER_ROLE} TEMPLATE {}",
            self.name
        );
        run(admin, statement).await.expect("a copy of the form");
        name
    }

    /// Removes the forms of earlier builds of this program and what killed tests of this build folder left behind.
    async fn clean_up(&self, admin: &mut PgConnection) {
        let names: Vec<String> =
            sqlx::query_scalar("SELECT datname FROM pg_database WHERE datname LIKE 'pinler_%'")
                .fetch_all(&mut *admin)
                .await
                .expect("the list of databases");
        let now = SystemClock.now().unix_timestamp();
        for name in names {
            if name.starts_with(&self.family) {
                let free = format!("ALTER DATABASE {name} WITH IS_TEMPLATE false");
                run(admin, free).await.expect("no form any more");
                remove(admin, &name).await.expect("an old form gone");
            } else if self.was_left_behind(&name, now) {
                // Another test may remove it at the same moment.
                let _ = remove(admin, &name).await;
            }
        }
    }

    fn was_left_behind(&self, name: &str, now: i64) -> bool {
        let prefix = format!("pinler_test_{}_", self.place);
        let made = name
            .strip_prefix(&prefix)
            .and_then(|rest| rest.split('_').next())
            .and_then(|made| i64::from_str_radix(made, 16).ok());
        made.is_some_and(|made| now - made > LEFT_BEHIND_AFTER)
    }
}

/// The roles belong to the whole server, so another test may make the same one at the same moment.
async fn make_role(admin: &mut PgConnection, role: &str) {
    let question = "SELECT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = $1)";
    let exists: bool = sqlx::query_scalar(question)
        .bind(role)
        .fetch_one(&mut *admin)
        .await
        .expect("the list of roles");
    if exists {
        return;
    }
    let create = format!("CREATE ROLE {role} LOGIN PASSWORD '{ROLE_PASSWORD}'");
    let made = run(admin, create).await;
    let code = made
        .as_ref()
        .err()
        .and_then(sqlx::Error::as_database_error)
        .and_then(sqlx::error::DatabaseError::code);
    let made_by_another = matches!(code.as_deref(), Some("42710" | "23505"));
    if !made_by_another {
        made.expect("a role");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_old_databases_of_this_build_folder_count_as_left_behind() {
        let program = std::env::current_exe().expect("this program");
        let form = Form::of(&program, "key");
        let (now, hour) = (1_800_000_000, 3600);
        let name = |place: &str, made: i64| format!("pinler_test_{place}_{made:x}_abc");
        assert!(form.was_left_behind(&name(&form.place, now - 2 * hour), now));
        assert!(!form.was_left_behind(&name(&form.place, now - 60), now));
        assert!(!form.was_left_behind(&name("00000000", now - 2 * hour), now));
        assert!(!form.was_left_behind("pinler", now));
        assert!(!form.was_left_behind(&form.name, now));
    }

    #[test]
    fn a_form_belongs_to_one_program_one_key_and_one_build() {
        let program = std::env::current_exe().expect("this program");
        let (one, other) = (Form::of(&program, "one"), Form::of(&program, "other"));
        assert_ne!(one.family, other.family);
        assert_eq!(one.place, other.place);
        assert!(one.name.starts_with(&one.family));
        assert!(one.name.len() <= 63, "Postgres cuts longer names");
    }
}
