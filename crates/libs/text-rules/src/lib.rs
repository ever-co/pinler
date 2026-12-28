// SPDX-License-Identifier: Apache-2.0
//! What the product takes for a word, a topic, a name in a text, a quote, a length and an address.
//!
//! Stored keys, slugs and checks were made with these rules, so every function answers exactly as the old one did. The
//! cases in `tests/golden/text-rules` prove it. Only [`persons`] is new. Nothing here reads a clock, a setting or a database.
//!
//! - [`words`](mod@words): words, keys, slugs, and finding a name in a text.
//! - [`passages`]: quoted passages, links and figures of a message.
//! - [`address`]: what a request may give as an e-mail address, a web address or a domain, and the addresses of a page.
//! - [`json`]: JSON that other people's pages hold.
//! - [`length`]: the two ways to count a text.
//! - [`limits`]: how long texts and lists may be.
//! - [`loose`]: a member of a request that may hold anything, as a text or a number.
//! - [`persons`]: names, addresses, handles and numbers of phones out of a text.

pub mod address;
pub mod characters;
pub mod json;
pub mod length;
pub mod limits;
pub mod loose;
pub mod passages;
pub mod persons;
pub mod words;
