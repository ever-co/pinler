// SPDX-License-Identifier: Apache-2.0
//! The refusals around a yes, each with its one sentence.

use ever_pinler_core::name::PermissionName;
use ever_pinler_core::problem::{FieldProblem, Problem};

/// The record says something else than the page a person read.
#[must_use]
pub fn changed_since_read() -> Problem {
    let sentence = "This changed since you read it. Read it again and approve what you read.";
    Problem::conflict("changed_since_read", sentence)
}

/// The record changed after the yes. The old yes stays for the history and counts no more.
#[must_use]
pub fn approval_outdated() -> Problem {
    let sentence = "This changed after it was approved. Read it again and approve what you read.";
    Problem::conflict("approval_outdated", sentence)
}

/// Whoever asks is no person and no key that may approve. `address` is the page where a person does it. An installation
/// that does not know its own address gives the path alone, which nobody can open as it stands, so the sentence leaves it
/// out.
#[must_use]
pub fn needs_person(address: &str) -> Problem {
    let is_a_path = address.starts_with('/');
    let sentence = if is_a_path {
        "A person approves this.".to_owned()
    } else {
        format!("A person approves this. Open {address}.")
    };
    Problem::forbidden("needs_person", sentence).with("approveAt", address)
}

/// An assistant asks for a change that only an owner of the workspace or the operator makes. `address` is where the app
/// begins, or the path alone, as for [`needs_person`].
#[must_use]
pub fn needs_owner_in_person(address: &str) -> Problem {
    let sentence = "Only an owner does this, and never through an assistant.";
    let sentence = if address.starts_with('/') {
        sentence.to_owned()
    } else {
        format!("{sentence} Open {address}.")
    };
    Problem::forbidden("needs_person", sentence).with("approveAt", address)
}

/// The role of a person does not hold every permission the yes needs. The sentence is the one of every other refusal for a
/// role, and `missing` names the permissions.
#[must_use]
pub fn permissions_missing(missing: &[&PermissionName]) -> Problem {
    let sentence = "Your role in this workspace does not allow this.";
    let names: Vec<&str> = missing.iter().map(|name| name.as_str()).collect();
    Problem::forbidden("permission_required", sentence).with("missing", names)
}

/// One yes for more than one letter.
#[must_use]
pub fn each_letter_asks() -> Problem {
    let sentence = "Each letter needs a yes of its own, a reminder too.";
    Problem::conflict("each_letter_asks", sentence)
}

/// One yes for personal texts nobody read.
#[must_use]
pub fn texts_unread(count: u32, read: u32) -> Problem {
    let sentence = format!("Read all {count} personal texts first. You read {read}.");
    Problem::conflict("texts_unread", sentence)
}

/// What is approved does not hold together. A person sees this only when a page made a mistake.
#[must_use]
pub fn check_covers(errors: Vec<FieldProblem>) -> Problem {
    Problem::invalid("Check what is approved.", errors)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_refusal_has_its_status_and_its_code() {
        let page = "https://pinler.example.com/acme/boats/emails/7";
        let all = [
            changed_since_read(),
            approval_outdated(),
            needs_person(page),
            needs_owner_in_person(page),
            permissions_missing(&[]),
            each_letter_asks(),
            texts_unread(183, 10),
            check_covers(Vec::new()),
        ];
        let read: Vec<(u16, &str)> = all.iter().map(|one| (one.status, &*one.code)).collect();
        let expected = [
            (409, "changed_since_read"),
            (409, "approval_outdated"),
            (403, "needs_person"),
            (403, "needs_person"),
            (403, "permission_required"),
            (409, "each_letter_asks"),
            (409, "texts_unread"),
            (400, "validation_failed"),
        ];
        assert_eq!(read, expected);
        let sentence = format!("A person approves this. Open {page}.");
        assert_eq!(all[2].message, sentence);
        assert_eq!(all[2].more["approveAt"], page);
        let of_an_owner = "Only an owner does this, and never through an assistant.";
        assert_eq!(all[3].message, format!("{of_an_owner} Open {page}."));
        assert_eq!(needs_owner_in_person("/").message, of_an_owner);
        let without_an_address = needs_person("/projects/7/content");
        assert_eq!(without_an_address.message, "A person approves this.");
        assert_eq!(without_an_address.more["approveAt"], "/projects/7/content");
    }
}
