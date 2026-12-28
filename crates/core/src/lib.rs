// SPDX-License-Identifier: Apache-2.0
//! The bottom tier: types every other crate shares, and nothing else.
//!
//! No database, no HTTP, no runtime. The one thing read from outside is the environment, once at boot, through
//! [`env`].

pub mod access;
pub mod actor;
pub mod capability;
pub mod clock;
pub mod contract;
pub mod declaration;
pub mod env;
pub mod env_file;
pub mod id;
pub mod language;
pub mod mail_services;
pub mod moment;
pub mod name;
pub mod principal;
pub mod problem;
pub mod record;
pub mod scope;
pub mod secret;
pub mod span;
pub mod transaction;

pub use async_trait::async_trait;

/// What the [`contract!`] macro needs from outside crates. Not for direct use.
#[doc(hidden)]
pub mod support {
    pub use schemars;
    pub use serde_json;
}

/// The version of the platform, which a plugin's manifest names the range of.
pub const PLATFORM_VERSION: &str = env!("CARGO_PKG_VERSION");
