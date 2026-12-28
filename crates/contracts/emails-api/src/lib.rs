// SPDX-License-Identifier: Apache-2.0
//! What other modules ask the module `emails`, `emails.sends@1`.
//!
//! An e-mail is one text that goes to many people, each of them once. The module `emails` counts who got it and what came of
//! it, so a step of a series and a part of a campaign are e-mails like any other: their module opens one for its record, adds
//! people to it one by one, and reads the same figures.
//!
//! A figure is a number somebody counted, or the reason why there is none. It is never a 0 that nobody counted.
//!
//! With the feature `testing` there is a fake in memory and the suite that the fake and the module both pass.

mod email;
mod event;
mod figure;
mod left_out;
mod refusals;
mod sends;
#[cfg(feature = "testing")]
pub mod testing;

pub use email::{Email, EmailId, EmailState, Halt};
pub use event::{AboutEmail, EmailApproved, EmailFinished, EmailPaused, EmailStarted, Ended};
pub use figure::{EmailFigures, Figure, NotMeasured};
pub use left_out::LeftOut;
pub use refusals::{check_email, email_not_found, email_stopped, text_not_in_email};
pub use sends::{
    AddPerson, Added, EmailSends, MAX_READ, NAME_LENGTH, OpenEmail, ReadEmails, StopEmail, TakeOut,
    WHY_LENGTH, WhichEmails, WillNotGo,
};
