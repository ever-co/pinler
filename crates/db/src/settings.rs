// SPDX-License-Identifier: Apache-2.0
//! Where the database is and how many connections a server holds.

use std::time::Duration;

use ever_pinler_core::env::{ConfigError, DeclaredEnv, EnvVar};
use ever_pinler_core::secret::Secret;
use sqlx::postgres::PgConnectOptions;
use url::Url;

const ADDRESS: &str = "DATABASE_URL";
const HOST: &str = "PGHOST";
const PORT: &str = "PGPORT";
const USER: &str = "PGUSER";
const PASSWORD: &str = "PGPASSWORD";
/// The password `scripts/setup.mjs` and `ever-pinler-server setup` make for the database of Compose.
const PASSWORD_OF_SETUP: &str = "PINLER_POSTGRES_PASSWORD";
const DATABASE: &str = "PGDATABASE";
const RUNTIME_ADDRESS: &str = "PINLER_RUNTIME_DATABASE_URL";
const CONNECTIONS: &str = "PINLER_DB_CONNECTIONS";

/// How many connections a server opens and how long they live.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoolSettings {
    /// At most so many at the same time.
    pub connections: u32,
    /// How long a request waits for a free one before it fails.
    pub wait: Duration,
    /// One nobody used for so long is closed.
    pub idle: Duration,
    /// One of this age is closed and replaced, so a server that moved is found again.
    pub lifetime: Duration,
}

impl PoolSettings {
    /// The usual times with this many connections.
    #[must_use]
    pub const fn of(connections: u32) -> Self {
        Self {
            connections,
            wait: Duration::from_secs(10),
            idle: Duration::from_mins(1),
            lifetime: Duration::from_mins(30),
        }
    }
}

impl Default for PoolSettings {
    fn default() -> Self {
        Self::of(5)
    }
}

/// Where the database is and who the server is there.
#[derive(Debug, Clone)]
pub struct DatabaseSettings {
    /// As the role that owns the tables: it migrates, and runs the data plans of modules.
    pub owner: Secret,
    /// As a role that owns nothing, which row policies bind. Without one the server works as the owner, and the filters
    /// in the code are the only guard.
    pub runtime: Option<Secret>,
    /// The connections the server works with.
    pub pool: PoolSettings,
}

impl DatabaseSettings {
    /// The variables an operator sets.
    #[must_use]
    pub fn variables() -> Vec<EnvVar> {
        let address = "The address of the Postgres database. Without it the PG variables count.";
        let runtime =
            "The same database as a role that does not own the tables, so its row policies hold.";
        let connections = "How many database connections one server opens at most.";
        let password = "The password of the database user, when DATABASE_URL is not set.";
        let of_setup = "The password of the database that Compose starts. PGPASSWORD wins over it.";
        vec![
            EnvVar::optional(ADDRESS, address).secret().kept_name(),
            EnvVar::optional(
                HOST,
                "The host of the database, when DATABASE_URL is not set.",
            )
            .kept_name(),
            EnvVar::optional(PORT, "The port of the database.").kept_name(),
            EnvVar::optional(USER, "The database user.").kept_name(),
            EnvVar::optional(PASSWORD, password).secret().kept_name(),
            EnvVar::optional(PASSWORD_OF_SETUP, of_setup).secret(),
            EnvVar::optional(
                DATABASE,
                "The name of the database, by default that of the user.",
            )
            .kept_name(),
            EnvVar::optional(RUNTIME_ADDRESS, runtime).secret(),
            EnvVar::optional(CONNECTIONS, connections),
        ]
    }

    /// Reads them.
    pub fn read(env: &DeclaredEnv) -> Result<Self, ConfigError> {
        let mut pool = PoolSettings::default();
        if let Some(connections) = env.parse::<u32>(CONNECTIONS)? {
            if connections == 0 {
                return Err(malformed(CONNECTIONS, "it must be 1 or more"));
            }
            pool.connections = connections;
        }
        let owner = match env.secret(ADDRESS) {
            Some(address) => checked(ADDRESS, address)?,
            None => from_parts(env)?,
        };
        let runtime = env
            .secret(RUNTIME_ADDRESS)
            .map(|address| checked(RUNTIME_ADDRESS, address))
            .transpose()?;
        Ok(Self {
            owner,
            runtime,
            pool,
        })
    }

    /// The name of the role the server works as, when it is not the owner.
    #[must_use]
    pub fn runtime_role(&self) -> Option<String> {
        let address = self.runtime.as_ref()?.reveal();
        let options: PgConnectOptions = address.parse().ok()?;
        Some(options.get_username().to_owned())
    }
}

fn malformed(name: &str, reason: &str) -> ConfigError {
    ConfigError::Malformed {
        name: name.to_owned(),
        reason: reason.to_owned(),
    }
}

/// The address in the one spelling the driver takes.
fn checked(name: &str, address: &Secret) -> Result<Secret, ConfigError> {
    let wrong = "it must look like postgres://user:password@host:5432/database";
    let raw = address.reveal();
    let rest = raw
        .strip_prefix("postgresql://")
        .or_else(|| raw.strip_prefix("postgres://"))
        .ok_or_else(|| malformed(name, wrong))?;
    let address = format!("postgres://{rest}");
    let readable = address.parse::<PgConnectOptions>();
    readable.map_err(|_| malformed(name, wrong))?;
    Ok(Secret::new(address))
}

fn from_parts(env: &DeclaredEnv) -> Result<Secret, ConfigError> {
    let missing = || ConfigError::Missing(ADDRESS.to_owned());
    let host = env.get(HOST).ok_or_else(missing)?;
    let user = env.get(USER).ok_or_else(missing)?;
    let database = env.get(DATABASE).unwrap_or(user);
    let mut address =
        Url::parse("postgres://localhost").map_err(|_| malformed(HOST, "it is no host name"))?;
    address
        .set_host(Some(host))
        .map_err(|_| malformed(HOST, "it is no host name"))?;
    address
        .set_port(env.parse::<u16>(PORT)?)
        .map_err(|()| malformed(PORT, "it is no port"))?;
    address
        .set_username(user)
        .map_err(|()| malformed(USER, "it is no user name"))?;
    let password = env
        .secret(PASSWORD)
        .or_else(|| env.secret(PASSWORD_OF_SETUP));
    address
        .set_password(password.map(Secret::reveal))
        .map_err(|()| malformed(PASSWORD, "it cannot be used"))?;
    address.set_path(database);
    Ok(Secret::new(address))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use ever_pinler_core::env::Env;

    use super::*;

    fn read(pairs: &[(&str, &str)]) -> Result<DatabaseSettings, ConfigError> {
        let values: HashMap<String, String> = pairs
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect();
        let declared = Env::from_source(values)
            .declared(&DatabaseSettings::variables())
            .expect("no variable is required on its own");
        DatabaseSettings::read(&declared)
    }

    #[test]
    fn one_address_is_enough() {
        let settings = read(&[(
            "DATABASE_URL",
            "postgresql://pinler:x@db.example.com/pinler",
        )]);
        let settings = settings.expect("settings");
        assert_eq!(
            settings.owner.reveal(),
            "postgres://pinler:x@db.example.com/pinler"
        );
        assert!(settings.runtime.is_none());
        assert_eq!(settings.runtime_role(), None);
        assert_eq!(settings.pool, PoolSettings::of(5));
    }

    #[test]
    fn the_single_variables_still_work() {
        let settings = read(&[
            ("PGHOST", "db.example.com"),
            ("PGPORT", "6432"),
            ("PGUSER", "pinler"),
            ("PGPASSWORD", "p@ss/word"),
            ("PINLER_DB_CONNECTIONS", "3"),
        ]);
        let settings = settings.expect("settings");
        assert_eq!(
            settings.owner.reveal(),
            "postgres://pinler:p%40ss%2Fword@db.example.com:6432/pinler"
        );
        assert_eq!(settings.pool.connections, 3);
    }

    #[test]
    fn the_password_of_the_setup_is_used_where_no_other_is_set() {
        let of_setup = ("PINLER_POSTGRES_PASSWORD", "of-setup");
        let here = [("PGHOST", "db"), ("PGUSER", "pinler")];
        let address = |more: &[(&str, &str)]| {
            let settings = read(&[&here, more].concat()).expect("settings");
            settings.owner.reveal().to_owned()
        };
        assert_eq!(address(&[of_setup]), "postgres://pinler:of-setup@db/pinler");
        let both = [of_setup, ("PGPASSWORD", "own")];
        assert_eq!(address(&both), "postgres://pinler:own@db/pinler");
    }

    #[test]
    fn the_second_role_is_named_in_its_address() {
        let settings = read(&[
            ("DATABASE_URL", "postgres://owner@db.example.com/pinler"),
            (
                "PINLER_RUNTIME_DATABASE_URL",
                "postgres://pinler%2Druntime:x@db.example.com/pinler",
            ),
        ]);
        let role = settings.expect("settings").runtime_role();
        assert_eq!(role.as_deref(), Some("pinler-runtime"));
    }

    #[test]
    fn a_wrong_setting_stops_the_start_and_shows_no_value() {
        assert_eq!(
            read(&[]).expect_err("no address"),
            ConfigError::Missing("DATABASE_URL".to_owned())
        );
        for address in [
            "mysql://secret@example.com/x",
            "postgres://[secret",
            "secret",
        ] {
            let error = read(&[("DATABASE_URL", address)]).expect_err("no address");
            assert!(matches!(error, ConfigError::Malformed { .. }), "{error}");
            assert!(!error.to_string().contains("secret"), "{error}");
        }
        let none = read(&[
            ("DATABASE_URL", "postgres://example.com/x"),
            ("PINLER_DB_CONNECTIONS", "0"),
        ]);
        assert!(none.is_err());
    }
}
