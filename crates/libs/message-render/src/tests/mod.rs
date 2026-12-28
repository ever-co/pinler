// SPDX-License-Identifier: Apache-2.0
//! Texts become blocks, and the values of a person go into them.

mod fences;
mod filling;
mod fixtures;
mod footers;
mod made;
mod mails;
mod outline;
mod reading;
mod writing;

use ever_pinler_templates_api::{Filling, TemplateText};

use crate::NotFilled;
use crate::fill::fill_with;
use crate::filled::Filled;

/// A text without the lines below it. Nobody outside gets one like this: a mail of it would have no mark.
fn fill(text: &TemplateText, filling: &Filling) -> Result<Filled, NotFilled> {
    fill_with(text, &[], filling, false).map(|made| made.text)
}
