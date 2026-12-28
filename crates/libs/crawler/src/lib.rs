// SPDX-License-Identifier: Apache-2.0
//! Reads the pages of one site.
//!
//! A crawl asks for pages only through the guarded client it is given ([`Outbound`]), names itself in every request,
//! keeps to what the site says crawlers may read, and never leaves the site of its [`Scope`]. What it finds on a page
//! are the facts of [`Page`], without a judgement.
//!
//! - [`address`], [`scope`], [`pattern`] and [`robots`]: which addresses are read.
//! - [`sitemap`]: the lists in which a site names its pages.
//! - [`document`], [`charset`] and [`prose`]: what a page says.
//!
//! [`Outbound`]: ever_pinler_plugin_api::outbound::Outbound
//! [`Scope`]: scope::Scope
//! [`Page`]: ever_pinler_audit_rule_api::Page

pub mod address;
pub mod charset;
pub mod crawler;
pub mod discover;
pub mod document;
pub mod frontier;
mod headers;
pub mod pace;
pub mod pattern;
pub mod prose;
pub mod robots;
pub mod scope;
pub mod sitemap;
pub mod walk;

pub use crawler::{Crawler, HostRules, Manners, PageSource};
pub use frontier::{Frontier, Limits};
pub use pace::{Clock, Speed};
pub use walk::{Begun, Start};
