// SPDX-License-Identifier: Apache-2.0
//! Why a site did not do what it was asked.
//!
//! | Kind | Codes | What the caller does |
//! |---|---|---|
//! | retry | `deadline_passed`, `not_reached`, `no_answer`, `refused_for_now`, `no_post`, `cover_not_read` | tries again later |
//! | permanent | `outcome_unknown` | keeps the note that a post is being made, tries again after [`SETTLE_SECONDS`](crate::SETTLE_SECONDS) and looks the slug up first |
//! | permanent | `not_allowed`, `bad_address`, `other_address`, `not_public`, `no_interface`, `refused`, `cover_refused` | tells the person |
//! | halt | `sign_in_incomplete`, `sign_in_refused` | tells the person, who changes the account |
//! | halt | `host_not_granted` | tells the person; the host did not let the plugin ask this address |
//!
//! After every failure of a `create` but `outcome_unknown` the note is
//! [`Kept::before_creating`](crate::Kept::before_creating): [`may_have_been_made`] tells the two apart.

use ever_pinler_core::contract::{CallError, Failure};

/// The codes of a failed call.
pub mod codes {
    /// The caller stopped waiting before the request left.
    pub const DEADLINE_PASSED: &str = "deadline_passed";
    /// No connection was made. Nothing was sent.
    pub const NOT_REACHED: &str = "not_reached";
    /// The request may have arrived, and no answer came that can be read. A repeat does no harm.
    pub const NO_ANSWER: &str = "no_answer";
    /// The site did not do it now, for example because it is busy. It said so, so nothing was made.
    pub const REFUSED_FOR_NOW: &str = "refused_for_now";
    /// The site answered without the post it was asked for.
    pub const NO_POST: &str = "no_post";
    /// A new post may be on the site or not. The core gives this code to a lost answer of an operation that is never
    /// repeated.
    pub const OUTCOME_UNKNOWN: &str = "outcome_unknown";
    /// The account lacks a part of the sign-in, or a part cannot be one.
    pub const SIGN_IN_INCOMPLETE: &str = "sign_in_incomplete";
    /// The site refused the sign-in.
    pub const SIGN_IN_REFUSED: &str = "sign_in_refused";
    /// The account may not do this step.
    pub const NOT_ALLOWED: &str = "not_allowed";
    /// The site answered from another address.
    pub const OTHER_ADDRESS: &str = "other_address";
    /// The account holds something that cannot be the address of a site.
    pub const BAD_ADDRESS: &str = "bad_address";
    /// The address of the site leads into a private network.
    pub const NOT_PUBLIC: &str = "not_public";
    /// The host did not let the plugin ask this address. The host gives this code, and nothing was sent.
    pub const HOST_NOT_GRANTED: &str = "host_not_granted";
    /// Nothing at this address speaks the language of the content system.
    pub const NO_INTERFACE: &str = "no_interface";
    /// The site refused the step for good.
    pub const REFUSED: &str = "refused";
    /// The picture could not be read now.
    pub const COVER_NOT_READ: &str = "cover_not_read";
    /// The picture cannot be a cover.
    pub const COVER_REFUSED: &str = "cover_refused";
    /// The caller asked for a new post without looking at its slug. A mistake in the program.
    pub const NOT_LOOKED_UP: &str = "not_looked_up";
}

/// Whether a later attempt can work, as the first release decided it. A new post with an unknown outcome is one of
/// these: the next attempt finds it by its slug or makes it.
#[must_use]
pub fn is_worth_another_try(error: &CallError) -> bool {
    error.kind == Failure::Retry || error.code == codes::OUTCOME_UNKNOWN
}

/// Whether a new post can be on the site although `create` failed. The caller then keeps its note that it is making one,
/// so [`Kept::Creating`](crate::Kept::Creating) takes the post at the slug for its own at the next attempt. After every
/// other failure the note is [`Kept::before_creating`](crate::Kept::before_creating), also when an earlier attempt had left
/// it. With it, the next attempt would take a post of somebody else at that slug for its own and write over it.
#[must_use]
pub fn may_have_been_made(error: &CallError) -> bool {
    [codes::OUTCOME_UNKNOWN, CallError::ANSWER_LOST].contains(&&*error.code)
}

/// Whether the step never left Pinler, so the post on the site is as it was. Its cover can be there already: the next
/// attempt finds the copy and makes no second one.
#[must_use]
pub fn nothing_was_sent(error: &CallError) -> bool {
    let before_it_left = [
        codes::DEADLINE_PASSED,
        codes::NOT_REACHED,
        codes::BAD_ADDRESS,
        codes::NOT_PUBLIC,
        codes::HOST_NOT_GRANTED,
        codes::SIGN_IN_INCOMPLETE,
        codes::NOT_LOOKED_UP,
    ];
    before_it_left.contains(&&*error.code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unknown_outcome_is_tried_again_and_a_refusal_is_not() {
        let unknown = CallError::outcome_unknown("the answer was lost");
        assert_eq!(unknown.code, codes::OUTCOME_UNKNOWN);
        assert!(is_worth_another_try(&unknown) && !nothing_was_sent(&unknown));
        assert!(may_have_been_made(&unknown));
        assert!(may_have_been_made(&CallError::answer_lost("no answer")));
        let waiting = CallError::retry(codes::NOT_REACHED, "no connection");
        assert!(!may_have_been_made(&waiting));
        assert!(is_worth_another_try(&waiting) && nothing_was_sent(&waiting));
        let late = CallError::retry(codes::DEADLINE_PASSED, "too late");
        assert!(is_worth_another_try(&late) && nothing_was_sent(&late));
        for final_one in [
            CallError::permanent(codes::REFUSED, "no"),
            CallError::halt(codes::SIGN_IN_REFUSED, "no"),
        ] {
            assert!(!is_worth_another_try(&final_one) && !nothing_was_sent(&final_one));
            assert!(!may_have_been_made(&final_one));
        }
        let private = CallError::permanent(codes::NOT_PUBLIC, "a private address");
        assert!(!is_worth_another_try(&private) && nothing_was_sent(&private));
    }
}
