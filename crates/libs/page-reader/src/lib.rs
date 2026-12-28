// SPDX-License-Identifier: Apache-2.0
//! The one way to read pages of other people's sites.
//!
//! Every request goes through the guarded client ([`Outbound`]), which refuses private addresses and connects to the
//! address it checked. A [`Site`] is read only where its robots file allows the crawler of Pinler to, at the speed that
//! file asks for, and never leaves the site it was opened for. Everything one piece of work reads is counted by a
//! [`Budget`]: after so many seconds, requests or bytes it answers with that limit and sends nothing more.
//!
//! What the crate reads: a page ([`Site::read`]), the pages a site lists in its sitemaps ([`sitemaps::discover`]), and
//! the tree of a page as a browser makes it ([`html::Tree`]). What is done with it belongs to the caller. A single page
//! whose address is on record is read by [`one_page::read`], without a budget and a robots file.
//!
//! [`Outbound`]: ever_pinler_plugin_api::outbound::Outbound

pub mod address;
pub mod html;
pub mod one_page;
pub mod sitemaps;
pub mod text;

mod budget;
mod clock;
mod failure;
mod measured;
mod site;

pub use budget::{Answer, Budget, Limits, Longest, Reader, Usage, Wanted};
pub use clock::Waits;
pub use failure::Failure;
pub use site::{PAGE, Site};

/// How Pinler names itself to a site.
pub const USER_AGENT: &str = "EverPinler/0.1";
/// The name a robots file gives the crawler.
pub const ROBOTS_TOKEN: &str = "EverPinler";
/// The longest pause between two requests a site may ask for. A site that asks for more is not read.
pub const LONGEST_CRAWL_DELAY_SECONDS: u32 = 5;
