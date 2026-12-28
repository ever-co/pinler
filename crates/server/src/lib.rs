// SPDX-License-Identifier: Apache-2.0
//! The program as a library: a test, the desktop app and the command line start a server the same way, and two of them
//! run in one process without knowing about each other.
//!
//! ```no_run
//! # async fn example() -> Result<(), Box<dyn std::error::Error>> {
//! use ever_pinler_core::env::Env;
//! use ever_pinler_server::{Config, ServerParts, Role, start};
//!
//! let config = Config::read(&Env::process(), None)?;
//! let server = start(&config, ServerParts::default()).await?;
//! assert!(server.address(Role::Api).is_some());
//! server.stop().await;
//! # Ok(())
//! # }
//! ```

mod background;
mod config;
mod connections;
mod demo;
mod healthcheck;
mod local;
mod pace;
mod parts;
mod private;
mod product;
mod requests;
mod role;
mod running;
mod settings_files;
mod setup;
mod sign_in;
mod surface;
#[cfg(feature = "test-controls")]
mod under_test;

pub use config::{
    Address, Addresses, Config, ConfigProblems, LogSettings, Profile, PublicAddresses,
};
pub use healthcheck::check_health;
pub use local::{DataFolder, FolderError, Invitation, NotOpened, invite, show};
pub use parts::{ServedModule, ServerParts};
pub use private::Readiness;
pub use product::{host_migrations, product};
pub use role::{Role, Roles};
pub use running::{Running, StartError, run, start};
pub use settings_files::{SettingsFileError, read_settings_files};
pub use setup::{ChangedSecrets, SetupError, set_up};
