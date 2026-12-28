// SPDX-License-Identifier: Apache-2.0
//! What other modules ask the module `forms`.
//!
//! A project publishes forms and pages, and strangers fill them in. `forms.answers@1` says which forms there are, what
//! somebody sent, how many did, and where people can join an audience. An answer that looks like spam, and one of a test,
//! is not there for anybody but the module itself.

mod answer;
mod event;
mod figures;
mod form;
mod refusals;
mod service;
#[cfg(feature = "testing")]
pub mod testing;

pub use answer::{
    AnsweredField, AnsweredValue, Arrival, FormAnswer, FormAnswerId, MAX_ANSWERS, ReadAnswers,
};
pub use event::{AnswerWithdrawn, FormAnswered, outside_events};
pub use figures::{AskFigures, FormFigures, FormOrVersion, MAX_FIGURES, Measured, NotMeasured};
pub use form::{
    ChoiceField, ChoiceName, Form, FormId, FormState, ListForms, MAX_FORMS, OpenForm, WhereToJoin,
};
pub use refusals::{at_most, form_not_found};
pub use service::FormAnswers;
