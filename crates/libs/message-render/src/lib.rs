// SPDX-License-Identifier: Apache-2.0
//! Turns a template and the values of one person into what they read, without a database or a network.
//!
//! 1. [`read`] makes blocks of a text, however it was written. In Markdown a value has its place as `{{ field }}`, a part
//!    that shows only sometimes stands between `{% if field %}` and `{% endif %}`, and `{% include "name" %}` takes in
//!    another text. The places become pieces of the blocks before anybody has a value, so no value is ever read as a sign.
//! 2. [`to_markdown`] writes the blocks as Markdown again, for whoever would rather change words than blocks. [`read`]
//!    makes the same blocks of it.
//! 3. [`Mail`] is a text with its look, its pictures and its [`footer`]. It has the mark a person says yes to.
//! 4. For each person it puts their values into the blocks as plain words and makes the page and the plain text, or names
//!    every field that is missing. A text that gets too long with them is refused before it is made.
//!
//! ```
//! use std::collections::BTreeMap;
//!
//! use ever_pinler_approvals_api::PurposeKind;
//! use ever_pinler_message_render::{Mail, MailParts, read};
//! use ever_pinler_templates_api::{BrandValues, FieldName, FieldValue, Filling, Piece, Words, Written};
//!
//! let written = Written::Markdown {
//!     subject: "Hello {{ contact.first_name }}".to_owned(),
//!     preview: String::new(),
//!     body: "Hi **{{ contact.first_name }}**.".to_owned(),
//! };
//! let who = Piece::Words(Words {
//!     text: "Acme Boats, 1 Harbour Way, Exampletown".to_owned(),
//!     ..Words::default()
//! });
//! let mail = Mail::new(MailParts {
//!     text: read(&written, &BTreeMap::new()).unwrap(),
//!     language: None,
//!     purpose: PurposeKind::Reply,
//!     brand: BrandValues::named("Acme Boats".to_owned()),
//!     faces: vec!["sans-serif".to_owned()],
//!     footer: vec![vec![who]],
//!     pictures: BTreeMap::new(),
//! })
//! .unwrap();
//! let name = FieldName::from_static("contact.first_name");
//! let hostile = FieldValue::Text("<b>**Ada**</b>".to_owned());
//! let filling = Filling {
//!     values: [(name, hostile)].into(),
//!     ..Filling::default()
//! };
//! let seen = mail.preview(&filling, None, |_, _| String::new()).unwrap();
//! assert_eq!(seen.subject, "Hello <b>**Ada**</b>");
//! assert!(seen.html.contains("&lt;b&gt;**Ada**&lt;/b&gt;"));
//! ```

mod direction;
mod endings;
mod fill;
mod filled;
mod footer;
mod mail;
mod read;
mod render;
mod stranger;
mod tidy;
mod to_markdown;
mod values;

pub use fill::NotFilled;
pub use footer::{FooterWords, UnknownPlace, footer};
pub use mail::{Draft, Mail, MailParts, NotReady, Picture, Preview, Theme};
pub use read::{Parts, read, read_and, read_draft};
pub use tidy::tidy;
pub use to_markdown::{NoMarkdown, to_markdown};

#[cfg(test)]
mod tests;
