// SPDX-License-Identifier: Apache-2.0
//! The fake passes its own suite, directly and through the JSON form of the contract.

use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::contract::Contract;
use ever_pinler_core::id::{PersonId, WorkspaceId};
use ever_pinler_identity_api::testing::FakeIdentity;
use ever_pinler_identity_api::testing::conformance::{self, Bench};
use ever_pinler_identity_api::{
    Accounts, People, PersonCard, SessionDigest, Sessions, SignIn, SignInOffer, Visitors,
};
use ever_pinler_test_utils::{FakeTransaction, FakeTransactions, Transactions};
use time::OffsetDateTime;
use url::Url;

/// The fake, with its answers read back from JSON or not.
#[derive(Default)]
struct FakeBench {
    fake: FakeIdentity,
    as_json: bool,
}

impl FakeBench {
    fn over_json() -> Self {
        Self {
            as_json: true,
            ..Self::default()
        }
    }

    fn offered<C: Contract + ?Sized>(&self, service: Arc<C>) -> Arc<C> {
        if self.as_json {
            return C::remote(C::endpoint(service));
        }
        service
    }
}

#[async_trait]
impl Transactions for FakeBench {
    type Transaction = FakeTransaction;

    async fn begin(&self, workspace: WorkspaceId) -> FakeTransaction {
        FakeTransactions.begin(workspace).await
    }

    async fn keep(&self, transaction: FakeTransaction) {
        FakeTransactions.keep(transaction).await;
    }

    async fn undo(&self, transaction: FakeTransaction) {
        FakeTransactions.undo(transaction).await;
    }
}

#[async_trait]
impl Bench for FakeBench {
    fn sessions(&self) -> Arc<dyn Sessions> {
        self.offered(Arc::new(self.fake.clone()))
    }

    fn people(&self) -> Arc<dyn People> {
        self.offered(Arc::new(self.fake.clone()))
    }

    /// Never over JSON: a transaction stays in the program.
    fn visitors(&self) -> Arc<dyn Visitors> {
        Arc::new(self.fake.clone())
    }

    fn sign_in(&self, offer: &SignInOffer) -> Arc<dyn SignIn> {
        self.fake.set_offer(offer.clone());
        self.offered(Arc::new(self.fake.clone()))
    }

    fn accounts(&self, offer: &SignInOffer, app: &Url) -> Arc<dyn Accounts> {
        self.fake.set_offer(offer.clone());
        self.fake.set_app_address(app);
        self.offered(Arc::new(self.fake.clone()))
    }

    async fn add_person(&self, person: &PersonCard) {
        self.fake.add_person(person.clone());
    }

    async fn add_session(
        &self,
        digest: SessionDigest,
        person: PersonId,
        started_at: OffsetDateTime,
        ends_at: OffsetDateTime,
    ) {
        self.fake.add_session(digest, person, started_at, ends_at);
    }

    async fn add_browser_session(
        &self,
        value: &str,
        person: PersonId,
        started_at: OffsetDateTime,
        ends_at: OffsetDateTime,
    ) {
        self.fake
            .add_browser_session(value, person, started_at, ends_at);
    }

    async fn sign_out_browser(&self, value: &str) {
        self.fake.end_browser_session(value);
    }
}

#[tokio::test]
async fn sessions_are_found_by_their_digest() {
    conformance::sessions(&FakeBench::default()).await;
    conformance::sessions(&FakeBench::over_json()).await;
}

#[tokio::test]
async fn whoever_signs_out_of_a_key_session_ends_it() {
    conformance::key_sessions(&FakeBench::default()).await;
    conformance::key_sessions(&FakeBench::over_json()).await;
}

#[tokio::test]
async fn people_are_found_by_their_ids_and_workspaces() {
    conformance::people(&FakeBench::default()).await;
    conformance::people(&FakeBench::over_json()).await;
}

#[tokio::test]
async fn visitors_get_their_places_and_no_more() {
    conformance::visitors(&FakeBench::default()).await;
}

#[tokio::test]
async fn a_browser_is_signed_in_to_a_proven_account() {
    conformance::accounts(&FakeBench::default()).await;
    conformance::accounts(&FakeBench::over_json()).await;
}

#[tokio::test]
async fn the_ways_in_are_those_the_operator_opened() {
    conformance::sign_in(&FakeBench::default()).await;
    conformance::sign_in(&FakeBench::over_json()).await;
}

#[test]
fn a_digest_is_not_written_into_a_log() {
    let digest = SessionDigest([7; 32]);
    assert_eq!(format!("{digest:?}"), "SessionDigest(..)");
}
