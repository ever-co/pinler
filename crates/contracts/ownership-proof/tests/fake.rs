// SPDX-License-Identifier: Apache-2.0
//! The made-up proof keeps the rules, and the suite finds a proof that breaks one.

use std::panic::AssertUnwindSafe;
use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_ownership_proof_api::testing::conformance::{self, Bench, HOST, State};
use ever_pinler_ownership_proof_api::testing::fake::{FakeSites, Place};
use ever_pinler_ownership_proof_api::{Claim, Marker, OwnershipProof, Proof, ProofToken};

struct FakeBench(Place);

#[async_trait]
impl Bench for FakeBench {
    async fn proof(&self, state: State) -> Arc<dyn OwnershipProof> {
        let sites = FakeSites::default();
        match state {
            State::Marked(token) => sites.mark(self.0, HOST, token.as_str()),
            State::Silent => sites.fall_silent(self.0),
            State::Bare => (),
        }
        Arc::new(sites.proof(self.0))
    }
}

/// One rule a proof breaks.
#[derive(Debug, Clone, Copy)]
enum Mistake {
    MarkerWithoutToken,
    AnyTokenProves,
    NothingProves,
    SentenceWithoutSite,
    SilenceIsMissing,
}

struct Wrong(Mistake, Arc<dyn OwnershipProof>);

#[async_trait]
impl OwnershipProof for Wrong {
    async fn instructions(&self, call: &Call, token: ProofToken) -> Answer<Marker> {
        if matches!(self.0, Mistake::MarkerWithoutToken) {
            let value = "pinler-site-verification".to_owned();
            return Ok(Marker::Record { value });
        }
        self.1.instructions(call, token).await
    }

    async fn check(&self, call: &Call, mut claim: Claim) -> Answer<Proof> {
        match self.0 {
            Mistake::AnyTokenProves => {
                claim.token = conformance::token(1);
                self.1.check(call, claim).await
            }
            Mistake::NothingProves => Ok(Proof::missing(format!("{HOST} has nothing."))),
            Mistake::SentenceWithoutSite => {
                let found = self.1.check(call, claim).await?;
                let is_proven = found == Proof::Proven;
                Ok(if is_proven {
                    found
                } else {
                    Proof::missing("Nothing is there.")
                })
            }
            Mistake::SilenceIsMissing => {
                let found = self.1.check(call, claim).await?;
                Ok(match found {
                    Proof::NotLooked { why } => Proof::Missing { why },
                    other => other,
                })
            }
            Mistake::MarkerWithoutToken => self.1.check(call, claim).await,
        }
    }
}

struct WrongBench(Mistake);

#[async_trait]
impl Bench for WrongBench {
    async fn proof(&self, state: State) -> Arc<dyn OwnershipProof> {
        let right = FakeBench(Place::Record).proof(state).await;
        Arc::new(Wrong(self.0, right))
    }
}

#[tokio::test]
async fn the_made_up_proofs_keep_the_rules() {
    conformance::proof(&FakeBench(Place::Record)).await;
    conformance::proof(&FakeBench(Place::Tag)).await;
}

#[test]
fn a_broken_rule_is_found() {
    for mistake in [
        Mistake::MarkerWithoutToken,
        Mistake::AnyTokenProves,
        Mistake::NothingProves,
        Mistake::SentenceWithoutSite,
        Mistake::SilenceIsMissing,
    ] {
        let suite = AssertUnwindSafe(|| {
            let runtime = tokio::runtime::Builder::new_current_thread().build();
            let runtime = runtime.expect("a runtime");
            runtime.block_on(conformance::proof(&WrongBench(mistake)));
        });
        assert!(std::panic::catch_unwind(suite).is_err(), "{mistake:?}");
    }
}
