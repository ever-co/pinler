// SPDX-License-Identifier: Apache-2.0
//! The fields of a form, what somebody sent for them, and the one decision about it.
//!
//! The public page, the frame on another site, the server of a customer and an assistant that tries a form out all ask
//! [`decide`], so the same answer is taken or refused everywhere, with the same sentence.
//!
//! ```
//! use ever_pinler_core::language::Language;
//! use ever_pinler_form_check::{Field, Sent, decide};
//!
//! let fields: Vec<Field> = serde_json::from_value(serde_json::json!([
//!     { "id": "email", "kind": "email", "label": { "en": "E-mail" }, "needed": true },
//!     { "id": "seats", "kind": "number", "label": { "en": "Seats" }, "least": 1 },
//! ])).unwrap();
//! let english = Language::parse("en").unwrap();
//!
//! let sent = Sent::form([("email", "ada@example.com"), ("seats", "12")]);
//! let decision = decide(&fields, &sent, &english);
//! assert!(decision.is_taken());
//! assert_eq!(serde_json::to_value(&decision.values).unwrap()["seats"], 12);
//!
//! let sent = Sent::form([("email", "ada"), ("seats", "0")]);
//! let wrong: Vec<_> = decide(&fields, &sent, &english).wrong;
//! assert_eq!(wrong.iter().map(|one| one.fault.code()).collect::<Vec<_>>(), ["email", "number_low"]);
//! ```
//!
//! - [`Field`] says what a form asks. [`check_fields`] says what is wrong with the fields themselves.
//! - [`Sent`] is what came in, from form data or from JSON.
//! - [`Fault`] is what is wrong with one value, and [`PageTexts`] says it in the language of the visitor.
//! - [`NeverAsk`] finds a label that asks for a password, a card number, a code or the number of an identity paper.
//! - [`SpamWords`] finds the phrases of offers nobody asked for, and [`Robots`] the programs that open a page by themselves.

mod amount;
mod clean;
mod countries;
mod decide;
mod fault;
mod field;
mod never;
mod phrase;
mod problems;
mod sent;
mod strangers;
mod texts;
mod unread;
mod value;

pub use amount::Amount;
pub use countries::{COUNTRIES, Country, CountryNames, is_country};
pub use decide::{Decision, Wrong, decide};
pub use fault::Fault;
pub use field::{
    AddressName, AgreedText, Choice, ChoiceId, Field, FieldId, GoesTo, HiddenValue, InLanguages,
    Kind, ShowWhen,
};
pub use never::{Care, NeverAsk, Reason};
pub use phrase::{Phrases, Said};
pub use problems::{
    MOST_AUDIENCES, MissingWords, check_fields, missing_words, needed_count,
    offers_too_many_audiences,
};
pub use sent::Sent;
pub use strangers::{Robots, SpamReason, SpamWords};
pub use texts::{
    Direction, ErrorTexts, FieldTexts, FormTexts, Numbers, PageTexts, Plural, ReportTexts,
    StateTexts, ThanksTexts, fill,
};
pub use unread::Unread;
pub use value::Value;

/// How many fields a form has at most.
pub const MOST_FIELDS: usize = 30;
/// How many choices a field has at most.
pub const MOST_CHOICES: usize = 50;
/// With more needed fields than this, somebody should think again.
pub const MANY_NEEDED: usize = 7;
/// The longest label, in characters.
pub const LABEL_LENGTH: usize = 200;
/// The longest line of help, in characters.
pub const HELP_LENGTH: usize = 500;
/// The longest line somebody can write, in characters.
pub const LINE_LENGTH: usize = 200;
/// The longest text somebody can write, in characters.
pub const TEXT_LENGTH: usize = 5_000;
/// The longest web address somebody can write, in characters.
pub const ADDRESS_LENGTH: usize = 500;
/// The longest number of a telephone, in characters.
pub const PHONE_LENGTH: usize = 40;
/// How large an answer without files is at most, in bytes.
pub const ANSWER_BYTES: usize = 256 * 1024;
