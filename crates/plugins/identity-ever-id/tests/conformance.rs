// SPDX-License-Identifier: Apache-2.0
//! Ever ID passes the suite of its contract over an issuer in memory, and keeps what the old server sent.
#![expect(clippy::expect_used, reason = "a test stops where it fails")]

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::contract::Nothing;
use ever_pinler_core::env::Env;
use ever_pinler_identity_provider_api::testing::conformance::{self, Account, Bench, ServerAnswer};
use ever_pinler_identity_provider_api::{
    AddressProof, IdentityProvider, ProviderDescription, Start, Token,
};
use ever_pinler_oidc::testing::{Answering, Person, StandInIssuer};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar, registration_problems};
use ever_pinler_plugin_identity_ever_id::{CLIENT_ID, CLIENT_SECRET, EverId, ISSUER};
use ever_pinler_test_utils::{TEST_NOW, call_in, two_workspaces};
use url::Url;

const AT: &str = "https://id.example.test";
const SECRET: &str = "made-up-client-secret";

struct EverIdBench {
    issuer: StandInIssuer,
    provider: Arc<dyn IdentityProvider>,
}

impl EverIdBench {
    fn new() -> Self {
        let issuer = StandInIssuer::new(AT, "pinler", SECRET);
        issuer.set_now(TEST_NOW);
        let provider = provider(&issuer);
        Self { issuer, provider }
    }
}

fn provider(issuer: &StandInIssuer) -> Arc<dyn IdentityProvider> {
    let manifest = EverId.manifest();
    let pairs = [(ISSUER, AT), (CLIENT_ID, "pinler"), (CLIENT_SECRET, SECRET)];
    let source: HashMap<String, String> = pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect();
    let env = Env::from_source(source).declared(&manifest.env);
    let host = HostHandle::builder(manifest.id, Arc::new(FixedClock::at(TEST_NOW)))
        .env(env.expect("declared"))
        .outbound(Arc::new(issuer.clone()))
        .build();
    let mut registrar = Registrar::default();
    EverId.register(&mut registrar);
    let registration = registrar.into_registrations().remove(0);
    let contract = (registration.factory)(host).expect("the provider");
    contract
        .get::<dyn IdentityProvider>()
        .expect("an identity provider")
}

#[async_trait]
impl Bench for EverIdBench {
    fn provider(&self) -> Arc<dyn IdentityProvider> {
        Arc::clone(&self.provider)
    }

    fn expected(&self) -> ProviderDescription {
        ProviderDescription {
            id: "ever-id".to_owned(),
            label: "Ever ID".to_owned(),
            scopes: ["openid", "profile", "email"].map(str::to_owned).to_vec(),
            address_proof: AddressProof::Claim,
            opens_accounts: true,
            uses_proof_key: true,
            uses_nonce: true,
            has_registration: true,
        }
    }

    fn client_secret(&self) -> String {
        SECRET.to_owned()
    }

    async fn visit(&self, address: &Url, account: &Account, answer: ServerAnswer) -> Token {
        let person = Person {
            subject: account.number.clone(),
            email: account.email.clone(),
            email_proven: account.email_proven,
            name: Some(account.name.clone()),
        };
        let answering = match answer {
            ServerAnswer::Sound => Answering::Sound,
            ServerAnswer::ForeignNonce => Answering::ForeignNonce,
            ServerAnswer::NoNonce => Answering::NoNonce,
        };
        Token::new(self.issuer.visit(address, &person, answering))
    }
}

#[tokio::test]
async fn ever_id_keeps_the_rules_of_a_provider() {
    conformance::provider(&EverIdBench::new()).await;
}

#[test]
fn its_manifest_and_its_registration_hold() {
    assert_eq!(registration_problems(&EverId), Vec::<String>::new());
}

/// The start of `identity/providers.json` and the registration of `identity/surface.json`, as the old server wrote them.
#[tokio::test]
async fn a_start_is_written_as_before() {
    let bench = EverIdBench::new();
    let [acme, _] = two_workspaces();
    let call = call_in(&acme);
    let described = bench
        .provider
        .describe(&call, Nothing {})
        .await
        .expect("a provider");
    assert_eq!(described.id, "ever-id");
    let start = Start {
        callback: Url::parse("http://localhost:4311/api/auth/callback/ever-id")
            .expect("an address"),
        state: Token::new("s"),
        nonce: Token::new("n"),
        challenge: "c".to_owned(),
        registration: true,
    };
    let address = bench
        .provider
        .start(&call, start)
        .await
        .expect("an address");
    let expected = "https://id.example.test/authorize?response_type=code&client_id=pinler&state=s\
                    &scope=openid+profile+email&redirect_uri=http%3A%2F%2Flocalhost%3A4311%2Fapi%2Fauth%2Fcallback%2Fever-id\
                    &nonce=n&code_challenge_method=S256&code_challenge=c&prompt=create";
    assert_eq!(address.as_str(), expected);
}

/// The issuer of `identity/issuer-down.json`: down when the first start comes, and working again once it is back.
#[tokio::test]
async fn an_issuer_that_is_down_fails_the_start_until_it_is_back() {
    let bench = EverIdBench::new();
    bench.issuer.set_down(true);
    let [acme, _] = two_workspaces();
    let start = Start {
        callback: Url::parse("https://app.example.com/api/auth/callback/ever-id")
            .expect("an address"),
        state: Token::new("s"),
        nonce: Token::new("n"),
        challenge: "c".to_owned(),
        registration: false,
    };
    let call = call_in(&acme);
    assert!(bench.provider.start(&call, start.clone()).await.is_err());
    bench.issuer.set_down(false);
    assert!(bench.provider.start(&call, start).await.is_ok());
}
