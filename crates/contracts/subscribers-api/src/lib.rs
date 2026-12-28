// SPDX-License-Identifier: Apache-2.0
//! What other modules ask the module `subscribers`.
//!
//! It is the only one that writes a membership or a consent. The others ask it who may get the mail of an audience, and
//! get a [`ConsentProof`] for each: `subscribers.consent@1` answers for people somebody names, and
//! `subscribers.audience@1` for everybody who is subscribed. `subscribers.signup@1` takes somebody who wants to join.

mod audience;
mod consent;
mod event;
mod membership;
mod proof;
mod signup;
#[cfg(feature = "testing")]
pub mod testing;

pub use audience::{
    AskRecipients, Audience, AudiencePurpose, ListAudiences, RecipientPage, SubscriberAudiences,
};
pub use consent::{
    AskProofs, MAX_PEOPLE, MayGet, ProofFor, StillHold, SubscriberConsent, Visit, Withdraw,
    WithdrawnHow, at_most_500, audience_not_found, membership_not_found,
};
pub use event::{
    MembershipConfirmed, MembershipUnsubscribed, PersonErased, PersonImported, PersonSuppressed,
    ProfileUpdated, SignupOutcome, SignupReceived, SuppressedBecause, outside_events,
};
pub use membership::{AudienceId, ConfirmationId, Membership, MembershipId, MembershipState};
pub use proof::{ConsentProof, NoConsent};
pub use signup::{
    Agreed, AskConsentTexts, ConsentText, ConsentTextId, Join, SIGNUP_KEY_LENGTH, SignupEvidence,
    SubscriberSignup, audience_closed, signup_key_in_use, unknown_consent_text,
};
