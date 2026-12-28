// SPDX-License-Identifier: Apache-2.0
//! The fake passes the suite of its contract, and the suite finds each planted mistake.

use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call, Contract, Nothing};
use ever_pinler_identity_provider_api::testing::conformance::{self, Account, Bench, ServerAnswer};
use ever_pinler_identity_provider_api::{
    AddressProof, IdentityProvider, Profile, ProviderDescription, Return, ReturnRefused, SignOut,
    Start, Token,
};
use ever_pinler_plugin_api::plugin::{Plugin, registration_problems};
use ever_pinler_plugin_identity_fake::{FakeAccount, FakeProvider, IdentityFake};
use url::Url;

struct FakeBench {
    fake: FakeProvider,
    description: ProviderDescription,
    provider: Arc<dyn IdentityProvider>,
}

impl FakeBench {
    fn new(change: impl FnOnce(&mut ProviderDescription)) -> Self {
        let mut description = ProviderDescription {
            id: "made-up".to_owned(),
            label: "Made-up".to_owned(),
            scopes: vec!["profile".to_owned(), "email".to_owned()],
            address_proof: AddressProof::Claim,
            opens_accounts: true,
            uses_proof_key: true,
            uses_nonce: true,
            has_registration: true,
        };
        change(&mut description);
        let fake = FakeProvider::new(description.clone());
        Self {
            provider: Arc::new(fake.clone()),
            fake,
            description,
        }
    }

    fn with(mistake: Mistake) -> Self {
        let sound = Self::new(|_| ());
        let wrong = Wrong {
            sound: sound.fake.clone(),
            mistake,
        };
        Self {
            provider: Arc::new(wrong),
            ..sound
        }
    }
}

#[async_trait]
impl Bench for FakeBench {
    fn provider(&self) -> Arc<dyn IdentityProvider> {
        Arc::clone(&self.provider)
    }

    fn expected(&self) -> ProviderDescription {
        self.description.clone()
    }

    fn client_secret(&self) -> String {
        "made-up-client-secret".to_owned()
    }

    async fn visit(&self, address: &Url, account: &Account, answer: ServerAnswer) -> Token {
        let account = FakeAccount {
            subject: account.number.clone(),
            email: account.email.clone(),
            email_proven: account.email_proven,
            name: Some(account.name.clone()),
        };
        match answer {
            ServerAnswer::Sound => self.fake.visit(address, account),
            ServerAnswer::ForeignNonce => {
                let foreign = Some("the-nonce-of-somebody-else".to_owned());
                self.fake.visit_with_nonce(address, account, foreign)
            }
            ServerAnswer::NoNonce => self.fake.visit_with_nonce(address, account, None),
        }
    }
}

/// What a provider could do wrong.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mistake {
    AddressAsSubject,
    NoNonceAtStart,
    NonceNotCompared,
    IssuerNotCompared,
    ProofKeyNotSent,
    EveryAddressProven,
    SecretInAddress,
}

/// The fake with one mistake.
struct Wrong {
    sound: FakeProvider,
    mistake: Mistake,
}

#[async_trait]
impl IdentityProvider for Wrong {
    async fn describe(&self, call: &Call, input: Nothing) -> Answer<ProviderDescription> {
        self.sound.describe(call, input).await
    }

    async fn start(&self, call: &Call, start: Start) -> Answer<Url> {
        let mut address = self.sound.start(call, start).await?;
        let left_out: &[&str] = match self.mistake {
            Mistake::NoNonceAtStart => &["nonce"],
            Mistake::ProofKeyNotSent => &["code_challenge", "code_challenge_method"],
            _ => &[],
        };
        let members: Vec<_> = address.query_pairs().into_owned().collect();
        let kept = members
            .into_iter()
            .filter(|(name, _)| !left_out.contains(&name.as_str()));
        address.query_pairs_mut().clear().extend_pairs(kept);
        if self.mistake == Mistake::SecretInAddress {
            let mut members = address.query_pairs_mut();
            members.append_pair("client_secret", "made-up-client-secret");
        }
        Ok(address)
    }

    async fn finish(&self, call: &Call, back: Return) -> Answer<Result<Profile, ReturnRefused>> {
        let code = back.code.clone();
        let mut answer = self.sound.finish(call, back).await?;
        let overlooked = match self.mistake {
            Mistake::NonceNotCompared => Some(ReturnRefused::UnableToGetUserInfo),
            Mistake::IssuerNotCompared => Some(ReturnRefused::IssuerMismatch),
            _ => None,
        };
        if overlooked.is_some() && overlooked == answer.as_ref().err().copied() {
            answer = Ok(somebody(&code));
        }
        if let Ok(profile) = &mut answer {
            match (self.mistake, &profile.email) {
                (Mistake::AddressAsSubject, Some(email)) => profile.subject.clone_from(email),
                (Mistake::EveryAddressProven, _) => profile.email_proven = true,
                _ => {}
            }
        }
        Ok(answer)
    }

    async fn sign_out(&self, call: &Call, sign_out: SignOut) -> Answer<Option<Url>> {
        self.sound.sign_out(call, sign_out).await
    }
}

/// A person a careless provider believes in.
fn somebody(code: &Token) -> Profile {
    Profile {
        subject: "4711".to_owned(),
        email: None,
        email_proven: false,
        name: None,
        picture: None,
        tokens: ever_pinler_identity_provider_api::ProviderTokens {
            access: code.clone(),
            refresh: None,
            identity: None,
            scope: None,
            access_ends_at: None,
            refresh_ends_at: None,
        },
    }
}

#[tokio::test]
async fn the_fake_keeps_the_rules_of_a_provider() {
    conformance::provider(&FakeBench::new(|_| ())).await;
}

#[tokio::test]
async fn it_keeps_them_through_the_json_form() {
    let plain = FakeBench::new(|_| ());
    let endpoint = <dyn IdentityProvider as Contract>::endpoint(plain.provider);
    let over_json = FakeBench {
        provider: <dyn IdentityProvider as Contract>::remote(endpoint),
        ..plain
    };
    conformance::provider(&over_json).await;
}

#[tokio::test]
async fn it_stands_in_for_a_provider_that_proves_no_address() {
    let bench = FakeBench::new(|description| {
        description.address_proof = AddressProof::Never;
        description.opens_accounts = false;
        description.uses_proof_key = false;
        description.uses_nonce = false;
        description.has_registration = false;
    });
    conformance::provider(&bench).await;
}

#[tokio::test]
#[should_panic(expected = "the same account")]
async fn an_address_as_subject_is_found() {
    conformance::people(&FakeBench::with(Mistake::AddressAsSubject)).await;
}

#[tokio::test]
#[should_panic(expected = "the nonce travels with the start")]
async fn a_missing_nonce_is_found() {
    conformance::start_address(&FakeBench::with(Mistake::NoNonceAtStart)).await;
}

#[tokio::test]
#[should_panic(expected = "the nonce is compared")]
async fn a_nonce_nobody_compares_is_found() {
    conformance::refused_returns(&FakeBench::with(Mistake::NonceNotCompared)).await;
}

#[tokio::test]
#[should_panic(expected = "the issuer is compared")]
async fn an_issuer_nobody_compares_is_found() {
    conformance::refused_returns(&FakeBench::with(Mistake::IssuerNotCompared)).await;
}

#[tokio::test]
#[should_panic(expected = "the proof key is sent along")]
async fn a_start_without_a_challenge_is_found() {
    conformance::refused_returns(&FakeBench::with(Mistake::ProofKeyNotSent)).await;
}

#[tokio::test]
#[should_panic(expected = "nobody has proven this address")]
async fn an_address_nobody_has_proven_is_found() {
    conformance::proof_of_an_address(&FakeBench::with(Mistake::EveryAddressProven)).await;
}

#[tokio::test]
#[should_panic(expected = "the secret stays here")]
async fn a_secret_in_the_address_is_found() {
    conformance::start_address(&FakeBench::with(Mistake::SecretInAddress)).await;
}

#[tokio::test]
#[should_panic(expected = "an unproven address opens no account")]
async fn an_account_for_an_unproven_address_is_found() {
    let bench = FakeBench::new(|description| description.address_proof = AddressProof::Never);
    conformance::description(&bench).await;
}

#[test]
fn the_manifest_matches_what_is_registered() {
    let plugin = IdentityFake::default();
    assert!(plugin.manifest().fake, "nobody takes it for a real one");
    assert_eq!(registration_problems(&plugin), Vec::<String>::new());
}
