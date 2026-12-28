// SPDX-License-Identifier: Apache-2.0
//! The mark of what a person reads, and the yes to exactly that.
//!
//! A mark is the SHA-256 of the canonical JSON of a value (`ever-pinler-stable-json`), so the same value has the same mark
//! wherever it is read again, and a change of one character gives another one. The page shows a record together with the
//! mark of everything a yes would cover, the button sends that mark back, and [`approve`] compares it with the record as
//! it is now.
//!
//! ```
//! use ever_pinler_approval_mark::{approve, fingerprint, mark};
//! use ever_pinler_approvals_api::{Approver, Covers, PurposeKind};
//! # use time::OffsetDateTime;
//! let text = mark(&("en", "Hello {{ contact.first_name }}")).unwrap();
//! let covers = Covers::texts(vec![text]);
//! let shown = fingerprint(&covers).unwrap();
//! let now = OffsetDateTime::UNIX_EPOCH;
//! let yes = approve(covers, PurposeKind::Marketing, &shown, Approver::LocalOwner, now);
//! assert!(yes.is_ok());
//! ```

use ever_pinler_approvals_api::{
    Approval, Approver, Covers, Fingerprint, PurposeKind, changed_since_read, check_covers,
};
use ever_pinler_core::problem::Problem;
use serde::Serialize;
use time::OffsetDateTime;

/// A value that cannot be written as JSON, such as a time after the year 9999.
#[derive(Debug, thiserror::Error)]
#[error("it has no written form: {0}")]
pub struct NoMark(#[from] serde_json::Error);

/// The mark of anything that must not change unseen: a text with its language and its footer, a sender, a rule, the steps
/// of an automation. A member the value leaves out of its JSON when it is not used can be added later, and the marks from
/// before stay the same.
pub fn mark<T: Serialize + ?Sized>(value: &T) -> Result<Fingerprint, NoMark> {
    let value = serde_json::to_value(value)?;
    Ok(Fingerprint::from(ever_pinler_stable_json::digest(&value)))
}

/// The mark of everything a yes covers.
pub fn fingerprint(covers: &Covers) -> Result<Fingerprint, NoMark> {
    mark(covers)
}

/// The mark of a plan of several records: over the mark of each of its rows, in their order.
pub fn plan_mark(rows: &[Fingerprint]) -> Result<Fingerprint, NoMark> {
    mark(rows)
}

/// The yes of `by` to exactly what was read, or the refusal with its sentence.
///
/// `covers` is made from the record as it is now, `read` is the mark that came back from the page. A plan that sends
/// nothing by itself has any purpose but a letter.
pub fn approve(
    covers: Covers,
    purpose: PurposeKind,
    read: &Fingerprint,
    by: Approver,
    now: OffsetDateTime,
) -> Result<Approval, Problem> {
    covers.fits(purpose)?;
    let is_now = fingerprint(&covers).map_err(|_| check_covers(Vec::new()))?;
    if is_now != *read {
        return Err(changed_since_read());
    }
    Ok(Approval::issue(covers, is_now, by, now))
}

/// Whether this row belongs to the plan somebody approved. `rows` are the marks of all rows in their order, and `mine` is
/// what the mark of this one is made of. So a part of a plan can check its own row and learns nothing of the others.
#[must_use]
pub fn plan_holds<T: Serialize + ?Sized>(
    approval: &Approval,
    rows: &[Fingerprint],
    mine: &T,
) -> bool {
    let is_whole = fingerprint(approval.covers()).is_ok_and(|now| now == *approval.fingerprint());
    let is_a_row = mark(mine).is_ok_and(|mine| rows.contains(&mine));
    let is_the_plan = plan_mark(rows).is_ok_and(|plan| approval.covers().plan == Some(plan));
    is_whole && is_a_row && is_the_plan
}
