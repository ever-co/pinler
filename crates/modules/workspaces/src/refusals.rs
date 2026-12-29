// SPDX-License-Identifier: Apache-2.0
//! What people read when something is refused.
use ever_pinler_core::problem::Problem;

/// The rules for a new key, in one sentence for every mistake.
pub(crate) const KEY_RULES: &str =
    "Enter a name of 1–80 characters, a read or research scope and 1–365 days.";
pub(crate) fn key_rules() -> Problem {
    Problem::bad_request(KEY_RULES)
}

/// The same for the id of a key.
pub(crate) const KEY_ID: &str = "Supply an integration key identifier.";

pub(crate) fn no_key_id() -> Problem {
    Problem::bad_request(KEY_ID)
}

/// For a body that does not say whether the key may approve.
pub(crate) const APPROVAL_RULES: &str = "Say whether this key may approve: true or false.";

pub(crate) fn approval_rules() -> Problem {
    Problem::bad_request(APPROVAL_RULES)
}

/// A key that opens nothing any more, which an owner lets approve.
pub(crate) fn key_ended() -> Problem {
    let message = "This key has ended. Make a new one.";
    Problem::conflict("key_ended", message)
}

/// For a caller that is no person, such as a key of the operator.
pub(crate) const NO_PERSON: &str = "Sign in to manage the members of a workspace.";

pub(crate) fn not_an_owner() -> Problem {
    let message = "Only an owner of this workspace can manage its members.";
    Problem::forbidden("owner_required", message)
}

/// For an owner who would leave a workspace that nobody else owns.
pub(crate) fn last_owner() -> Problem {
    let message = "You are the only owner of this workspace. Make somebody else an owner first.";
    Problem::conflict("last_owner", message)
}

pub(crate) fn unknown_member_id() -> Problem {
    Problem::bad_request("Unknown member id.")
}

/// Also for the person whose personal workspace it is, who cannot be changed, removed or leave.
pub(crate) fn no_member() -> Problem {
    Problem::not_found("This person is not a member of this workspace.")
}

pub(crate) fn no_invitation() -> Problem {
    Problem::not_found("This invitation was not found.")
}

/// One sentence for a link that was used, was revoked, has ended or never existed.
pub(crate) fn link_is_spent() -> Problem {
    let message =
        "This invitation link is no longer valid. Ask the person who sent it for a new one.";
    Problem::not_found(message)
}

pub(crate) fn own_workspace() -> Problem {
    Problem::conflict("own_workspace", "This workspace is already yours.")
}

pub(crate) fn member_already() -> Problem {
    let message = "You are already a member of this workspace.";
    Problem::conflict("member_already", message)
}

pub(crate) fn too_many_invitations() -> Problem {
    let message =
        "This workspace already has 50 open invitations. Revoke some before sending more.";
    Problem::conflict("invitation_limit", message)
}

/// Also for a key of somebody else.
pub(crate) fn no_key() -> Problem {
    Problem::not_found("Integration key not found.")
}

#[cfg(test)]
mod tests {
    use ever_pinler_test_utils::is_old_sentence;

    use super::*;

    #[test]
    fn every_sentence_is_the_one_people_know() {
        let refusals = [
            not_an_owner(),
            unknown_member_id(),
            no_member(),
            no_invitation(),
            link_is_spent(),
            own_workspace(),
            member_already(),
            too_many_invitations(),
            no_key(),
        ];
        let sentences = refusals.iter().map(|refusal| refusal.message.as_str());
        let new = sentences.chain([NO_PERSON, KEY_RULES, KEY_ID]);
        let new: Vec<_> = new.filter(|one| !is_old_sentence(one)).collect();
        assert_eq!(new, Vec::<&str>::new());
    }
}
