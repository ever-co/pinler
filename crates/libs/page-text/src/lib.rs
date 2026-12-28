// SPDX-License-Identifier: Apache-2.0
//! What a page says to its reader: its lines, its visible text, and the ways to reach whoever runs it.
//!
//! Pages are broken in ways a pattern cannot follow, so they are read into the tree a browser would build. Every
//! function answers as the old one did; the cases in `tests/golden/mentions` prove it. Nothing here opens an address,
//! reads a clock or a setting: a page comes in as text, and what it shows goes out.
//!
//! - [`contact_points`]: authors, their pages, a contact page and the e-mail addresses of a page.
//! - [`published`]: when a page says it was published.
//! - [`visible_text`]: the text of a page without its menus and widgets, block by block.
//! - [`plain_text`]: the same of a page that is plain text.
//! - [`text_lines`]: the lines of any text, without the empty ones.

mod contact;
mod lines;
mod page;
mod sink;
mod visible;

pub use contact::{ContactKind, ContactPoint, contact_points, published};
pub use lines::text_lines;
pub use visible::{VISIBLE_TEXT, plain_text, visible_text};
