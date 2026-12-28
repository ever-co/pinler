// SPDX-License-Identifier: Apache-2.0
//! The suite every way of proving a site passes.
//!
//! A proof's test builds a [`Bench`]: the proof beside a made-up site in one [`State`]. [`proof`] runs every promise below
//! on it, as it is and behind its JSON form.

use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::contract::{Call, Contract};
use ever_pinler_test_utils::{call_in, two_workspaces};

use crate::{Claim, Marker, NAME, OwnershipProof, Proof, ProofToken};

/// The host of the made-up site.
pub const HOST: &str = "slotwise.example";

/// What stands at the made-up site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    /// The marker of a project with this token, as [`OwnershipProof::instructions`] asks for it.
    Marked(ProofToken),
    /// Nothing of Pinler.
    Bare,
    /// Nobody answers.
    Silent,
}

/// What a suite needs of the proof it tests.
#[async_trait]
pub trait Bench: Send + Sync {
    /// The proof, beside the site in this state.
    async fn proof(&self, state: State) -> Arc<dyn OwnershipProof>;
}

/// A made-up token.
#[must_use]
pub fn token(number: u8) -> ProofToken {
    ProofToken::new(format!("made-up_token_{number:010}")).expect("a token")
}

/// A call as the module of projects makes it.
#[must_use]
pub fn call() -> Call {
    let [acme, _] = two_workspaces();
    call_in(&acme)
}

/// Whether the site belongs to the project with this token.
pub async fn check(proof: &Arc<dyn OwnershipProof>, token: ProofToken) -> Proof {
    let host = HOST.to_owned();
    let answer = proof.check(&call(), Claim { host, token }).await;
    answer.expect("not proven is an answer, never an error")
}

/// Everything below, on the proof itself and behind its JSON form.
pub async fn proof(bench: &impl Bench) {
    let forms: [Form; 2] = [as_it_is, behind_json];
    for form in forms {
        the_marker_carries_the_name_and_the_token(bench, form).await;
        the_marker_of_the_project_proves_it(bench, form).await;
        the_marker_of_another_project_proves_nothing(bench, form).await;
        a_site_without_a_marker_says_what_is_missing(bench, form).await;
        a_site_that_does_not_answer_was_not_looked_at(bench, form).await;
    }
}

/// How a proof is called.
pub type Form = fn(Arc<dyn OwnershipProof>) -> Arc<dyn OwnershipProof>;

/// In this program.
#[must_use]
pub fn as_it_is(proof: Arc<dyn OwnershipProof>) -> Arc<dyn OwnershipProof> {
    proof
}

/// As another process calls it.
#[must_use]
pub fn behind_json(proof: Arc<dyn OwnershipProof>) -> Arc<dyn OwnershipProof> {
    let endpoint = <dyn OwnershipProof as Contract>::endpoint(proof);
    <dyn OwnershipProof as Contract>::remote(endpoint)
}

/// A person finds both in what they are asked to put there.
pub async fn the_marker_carries_the_name_and_the_token(bench: &impl Bench, form: Form) {
    let proof = form(bench.proof(State::Bare).await);
    let marker = proof.instructions(&call(), token(1)).await;
    let written = match marker.expect("a marker") {
        Marker::Record { value } => value,
        Marker::Tag { html } => html,
    };
    assert!(written.contains(NAME), "{written}");
    assert!(written.contains(token(1).as_str()), "{written}");
}

/// What the instructions ask for is what the check looks for.
pub async fn the_marker_of_the_project_proves_it(bench: &impl Bench, form: Form) {
    let proof = form(bench.proof(State::Marked(token(1))).await);
    assert_eq!(check(&proof, token(1)).await, Proof::Proven);
}

/// Whoever proved a site for their project did not prove it for the project of somebody else.
pub async fn the_marker_of_another_project_proves_nothing(bench: &impl Bench, form: Form) {
    let proof = form(bench.proof(State::Marked(token(1))).await);
    require_missing(check(&proof, token(2)).await);
}

/// Nothing there is an answer the owner can act on.
pub async fn a_site_without_a_marker_says_what_is_missing(bench: &impl Bench, form: Form) {
    let proof = form(bench.proof(State::Bare).await);
    require_missing(check(&proof, token(1)).await);
}

/// Nobody there is an answer too, and it does not say that the marker is gone.
pub async fn a_site_that_does_not_answer_was_not_looked_at(bench: &impl Bench, form: Form) {
    let proof = form(bench.proof(State::Silent).await);
    let found = check(&proof, token(1)).await;
    let Proof::NotLooked { why } = found else {
        panic!("a site that did not answer was looked at: {found:?}");
    };
    require_sentence(&why);
}

fn require_missing(found: Proof) {
    let Proof::Missing { why } = found else {
        panic!("a site that has no marker of the project was not found without it: {found:?}");
    };
    require_sentence(&why);
}

fn require_sentence(why: &str) {
    assert!(why.contains(HOST), "it names no site: {why}");
    assert!(why.ends_with('.'), "it is no sentence: {why}");
}
