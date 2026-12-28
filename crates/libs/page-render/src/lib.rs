// SPDX-License-Identifier: Apache-2.0
//! Draws the public page of a form.
//!
//! A page is met by strangers, in any browser. So it is plain HTML: every field works without a script, the look stands in
//! the page itself, and nothing is loaded but the pictures. Whatever a customer or a visitor wrote becomes text and never
//! markup: the one writer of markup takes it from this crate alone.
//!
//! - [`Part`] is what a page is made of: texts, the form, questions with their answers.
//! - [`Look`] is what a form chooses for its page. Colours, name, logo and footer come from the brand of the project.
//! - [`Page::draw`] writes the page, as it is opened, as it comes back with errors, or as a sentence when there is no form.
//! - [`unfit`] names what stands in a text and cannot stand on a page, because nobody knows who reads it.

mod blocks;
mod colours;
mod field;
mod form;
mod html;
mod link;
mod look;
mod page;
mod part;
mod style;
mod unfit;

pub use form::{Filling, PAGE_TOKEN, TRAP};
pub use link::is_page_link;
pub use look::{FormPlace, Look, Scheme, TopPicture};
pub use page::{Kept, OtherLanguage, Page, Picture, Pictures, Says, Search, Shows, Thanks};
pub use part::{FORM_PLACE, InEachLanguage, Part, QUESTIONS_PLACE, Question};
pub use unfit::{Unfit, unfit};
