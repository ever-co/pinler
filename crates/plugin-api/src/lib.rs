// SPDX-License-Identifier: Apache-2.0
//! Everything a plugin is written against: its [`Manifest`], the [`Plugin`] trait, and the [`HostHandle`] through which
//! it reaches the outside world. Modules use the same manifest, and the notes that turn operations into agent tools.
//!
//! A plugin crate depends on this crate and on the contracts it fills, and on no database, HTTP or runtime crate.
//!
//! [`Manifest`]: manifest::Manifest
//! [`Plugin`]: plugin::Plugin
//! [`HostHandle`]: host::HostHandle

pub mod client;
pub mod decision;
pub mod host;
pub mod manifest;
pub mod outbound;
pub mod plugin;
pub mod settings;
#[cfg(feature = "testing")]
pub mod testing;
pub mod tool;
pub mod undo;
pub mod wire;

pub use ever_pinler_core::capability::{Capability, HostRule, TcpRule};
pub use ever_pinler_core::env::EnvVar;
pub use semver::{Version, VersionReq};
