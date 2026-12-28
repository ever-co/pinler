// SPDX-License-Identifier: Apache-2.0
//! Which people belong together: checks a rule and says it in words.
//!
//! A segment, a condition of an automation and the people of a campaign are one rule
//! ([`Rule`](ever_pinler_people_api::Rule)). [`check`] compares it with the fields the parts declare, and only what passed
//! it, a [`CheckedRule`], can be said in words. The words come from the rule and from the fields, never from a model.
//!
//! Some fields a module answers for itself. It is asked first ([`CheckedRule::own_questions`]), and only with its answers
//! there is an [`AnsweredRule`], which a [`Backend`] answers for one person or for everybody.
//!
//! With the feature `testing` there is a fake of `people.audience@1` that answers with this library.
//!
//! ```
//! use ever_pinler_audience_rule::{Fields, check};
//! use ever_pinler_people_api::{FieldChoice, FieldKind, InText, PersonField};
//!
//! let germany = FieldChoice { value: "DE".to_owned(), label: "Germany".to_owned() };
//! let country = PersonField {
//!     name: "people.country".parse().unwrap(),
//!     label: "country".to_owned(),
//!     phrase: None,
//!     kind: FieldKind::Choice(vec![germany]),
//!     has_about: false,
//!     in_text: InText::Yes,
//! };
//! let rule = r#"{ "where": { "field": "people.country", "test": { "any-of": ["DE"] } } }"#;
//! # let rule = serde_json::from_str(rule).unwrap();
//! let fields = Fields::new([country]);
//! let checked = check(&rule, &fields).unwrap();
//! assert_eq!(checked.sentence(|_, _| None), "People whose country is Germany");
//! ```

mod backend;
mod checked;
mod fields;
mod memory;
mod own;
mod sentence;
#[cfg(feature = "testing")]
pub mod testing;

pub use backend::{Backend, compared, compared_part, last_days};
pub use checked::{Asked, CheckedRule, check};
pub use fields::Fields;
pub use memory::{KnownValue, OnePerson};
pub use own::{AnsweredRule, Held, OwnRequest};
pub use sentence::Named;
