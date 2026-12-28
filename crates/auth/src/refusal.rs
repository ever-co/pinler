// SPDX-License-Identifier: Apache-2.0
//! The sentences somebody reads who may not call an operation, with their codes. Clients know them, so they stay.

use ever_pinler_core::problem::Problem;

use crate::native::WorkspaceRefusal;

/// The code of the refusal for somebody who does not work in the workspace they ask for, or no longer.
pub const NOT_A_MEMBER: &str = "not_a_member";

/// No credential, or one that belongs to nobody.
#[must_use]
pub fn no_credential() -> Problem {
    Problem::unauthorized("A valid project tenant credential is required.")
}

/// Nobody is signed in with this browser.
#[must_use]
pub fn reconnect() -> Problem {
    Problem::unauthorized("Reconnect to your workspace.")
}

/// The module that knows sessions or keys does not answer. That says nothing about the credential.
/// A route for a kind of link that no installed module opens.
pub(crate) fn link_unknown() -> Problem {
    Problem::not_found("This link opens nothing.")
}

pub(crate) fn sign_in_unavailable() -> Problem {
    Problem::unavailable("sign_in_unavailable", "The sign-in service is unavailable.")
}

/// The workspace a person asks for is not theirs to work in.
pub(crate) fn workspace(refusal: WorkspaceRefusal) -> Problem {
    let sentence = refusal.sentence();
    match refusal {
        WorkspaceRefusal::Malformed => Problem::new(400, "workspace_malformed", sentence),
        WorkspaceRefusal::NotJoined => Problem::forbidden(NOT_A_MEMBER, sentence),
    }
}

pub(crate) fn key_refused() -> Problem {
    let message = "This integration key does not have access to this operation.";
    Problem::forbidden("key_not_allowed", message)
}

pub(crate) fn account_required(action: &str) -> Problem {
    Problem::forbidden("ACCOUNT_REQUIRED", format!("Sign up to {action}."))
}

pub(crate) fn viewers_read() -> Problem {
    let message = "Viewers can read this workspace but not change it.";
    Problem::forbidden("viewer_read_only", message)
}

pub(crate) fn owners_only() -> Problem {
    let message = "Only an owner of this workspace can change its connections and keys.";
    Problem::forbidden("owner_required", message)
}

pub(crate) fn operators_only() -> Problem {
    let message = "Only whoever runs this installation can do this.";
    Problem::forbidden("operator_required", message)
}

pub(crate) fn permission_missing() -> Problem {
    let message = "Your role in this workspace does not allow this.";
    Problem::forbidden("permission_required", message)
}

pub(crate) fn not_in_demo(sentence: &str) -> Problem {
    Problem::forbidden("DEMO_UNAVAILABLE", sentence)
}
