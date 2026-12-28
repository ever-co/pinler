// SPDX-License-Identifier: Apache-2.0
//! Google passes the suite of its contract over an issuer in memory, and keeps what the old server sent.
#![expect(clippy::expect_used, reason = "a test stops where it fails")]

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::contract::Nothing;
use ever_pinler_core::env::Env;
use ever_pinler_identity_provider_api::testing::conformance::{self, Account, Bench, ServerAnswer};
use ever_pinler_identity_provider_api::{
    AddressProof, IdentityProvider, ProviderDescription, SignOut, Start, Token,
};
use ever_pinler_oidc::testing::{Answering, Person, StandInIssuer};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar, registration_problems};
use ever_pinler_plugin_identity_google::{CLIENT_ID, CLIENT_SECRET, Google, ISSUER};
use ever_pinler_test_utils::{TEST_NOW, call_in, two_workspaces};
use url::Url;

const SECRET: &str = "made-up-client-secret";

struct GoogleBench {
    issuer: StandInIssuer,
    provider: Arc<dyn IdentityProvider>,
}

impl GoogleBench {
    fn new() -> Self {
        let issuer = StandInIssuer::new(ISSUER, "made-up-google", SECRET);
        issuer.without_sign_out();
        issuer.set_now(TEST_NOW);
        let provider = provider(&issuer);
        Self { issuer, provider }
    }
}

fn provider(issuer: &StandInIssuer) -> Arc<dyn IdentityProvider> {
    let manifest = Google.manifest();
    let pairs = [(CLIENT_ID, "made-up-google"), (CLIENT_SECRET, SECRET)];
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
    Google.register(&mut registrar);
    let registration = registrar.into_registrations().remove(0);
    let contract = (registration.factory)(host).expect("the provider");
    contract
        .get::<dyn IdentityProvider>()
        .expect("an identity provider")
}

#[async_trait]
impl Bench for GoogleBench {
    fn provider(&self) -> Arc<dyn IdentityProvider> {
        Arc::clone(&self.provider)
    }

    fn expected(&self) -> ProviderDescription {
        ProviderDescription {
            id: "google".to_owned(),
            label: "Google".to_owned(),
            scopes: ["openid", "profile", "email"].map(str::to_owned).to_vec(),
            address_proof: AddressProof::Claim,
            opens_accounts: true,
            uses_proof_key: true,
            uses_nonce: true,
            has_registration: false,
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
async fn google_keeps_the_rules_of_a_provider() {
    conformance::provider(&GoogleBench::new()).await;
}

#[test]
fn its_manifest_and_its_registration_hold() {
    assert_eq!(registration_problems(&Google), Vec::<String>::new());
}

/// The start of `identity/providers.json`, with its members in the order the old server wrote them. The path of the
/// address comes from the discovery document of the issuer, here the one of the stand-in.
#[tokio::test]
async fn a_start_is_written_as_before() {
    let bench = GoogleBench::new();
    let [acme, _] = two_workspaces();
    let call = call_in(&acme);
    let described = bench
        .provider
        .describe(&call, Nothing {})
        .await
        .expect("a provider");
    assert_eq!(described.id, "google");
    let start = Start {
        callback: Url::parse("http://localhost:4311/api/auth/callback/google").expect("an address"),
        state: Token::new("s"),
        nonce: Token::new("n"),
        challenge: "c".to_owned(),
        registration: false,
    };
    let address = bench
        .provider
        .start(&call, start)
        .await
        .expect("an address");
    let expected = "https://accounts.google.com/authorize?response_type=code&client_id=made-up-google&state=s\
                    &scope=openid+profile+email&redirect_uri=http%3A%2F%2Flocalhost%3A4311%2Fapi%2Fauth%2Fcallback%2Fgoogle\
                    &nonce=n&code_challenge_method=S256&code_challenge=c";
    assert_eq!(address.as_str(), expected);
}

/// The recorded case "a Google person signs out": Google has no address that ends its session.
#[tokio::test]
async fn google_has_no_address_that_ends_its_session() {
    let bench = GoogleBench::new();
    let [acme, _] = two_workspaces();
    let call = call_in(&acme);
    let sign_out = SignOut {
        identity: Some(Token::new("a-signed-token")),
        return_to: Url::parse("http://localhost:4311/").expect("an address"),
    };
    let address = bench.provider.sign_out(&call, sign_out).await;
    assert_eq!(address.expect("an answer"), None);
}
