// SPDX-License-Identifier: Apache-2.0
//! What a person said yes to.
//!
//! A person approves exactly what they read: these texts, for these people, from this sender, at this pace. All of it has
//! one [`Fingerprint`], so one changed word needs a new yes. The page sends back the fingerprint it showed, and a record
//! that says something else by then answers [`changed_since_read`].
//!
//! The approval stays on the record of the module that asked for it. The fingerprint is computed by the library
//! `approval-mark`, which is also the only one that makes an [`Approval`].

mod approval;
mod approver;
mod covers;
mod fingerprint;
mod person;
mod purpose;
mod refusals;

pub use approval::Approval;
pub use approver::{ApprovalAsked, Approver, KeyThatApproves};
pub use covers::{Covers, GoOn, MAX_TEXTS, Pace, People, PersonalTexts};
pub use ever_pinler_core::id::PersonMark;
pub use fingerprint::{Fingerprint, NoFingerprint};
pub use person::ById;
pub use purpose::PurposeKind;
pub use refusals::{
    approval_outdated, changed_since_read, check_covers, each_letter_asks, needs_owner_in_person,
    needs_person, permissions_missing, texts_unread,
};
