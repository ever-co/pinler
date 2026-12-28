// SPDX-License-Identifier: Apache-2.0
//! LinkedIn passes the suite of its contract over a provider in memory that answers in LinkedIn's shapes, and keeps
//! what the old server sent.
#![expect(clippy::expect_used, reason = "a test stops where it fails")]

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::contract::{Answer, Call, Nothing};
use ever_pinler_core::env::Env;
use ever_pinler_identity_provider_api::testing::conformance::{self, Account, Bench, ServerAnswer};
use ever_pinler_identity_provider_api::{
    AddressProof, IdentityProvider, Profile, ProviderDescription, Return, ReturnRefused, SignOut,
    Start, Token,
};
use ever_pinler_oidc::testing::{Person, StandInProvider};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::outbound::HttpRequest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar, registration_problems};
use ever_pinler_plugin_identity_linkedin::{CLIENT_ID, CLIENT_SECRET, LinkedIn, TOKEN, USERINFO};
use ever_pinler_test_utils::{TEST_NOW, call_in, two_workspaces};
use serde_json::{Value, json};
use url::Url;

const SECRET: &str = "made-up-client-secret";
const CALLBACK: &str = "http://localhost:4311/api/auth/callback/linkedin";
/// Its profile answers 500.
const BROKEN_PROFILE: &str = "5000";
/// Its profile names nobody.
const NOBODY: &str = "0";

/// What LinkedIn answers: the profile of the person, as the old fixture had it.
fn documents(request: &HttpRequest, person: &Person) -> (u16, Value) {
    let mut address = request.url.clone();
    address.set_query(None);
    if address.as_str() != USERINFO {
        return (404, json!({"message": "Not Found"}));
    }
    match person.subject.as_str() {
        BROKEN_PROFILE => (500, json!({"message": "down"})),
        NOBODY => (200, json!({"sub": "", "name": person.name})),
        subject => {
            let profile = json!({
                "sub": subject,
                "name": person.name,
                "email": person.email,
                "email_verified": person.email_proven,
            });
            (200, profile)
        }
    }
}

struct LinkedInBench {
    stand_in: StandInProvider,
    provider: Arc<dyn IdentityProvider>,
}

impl LinkedInBench {
    fn new() -> Self {
        let stand_in = StandInProvider::new(TOKEN, "made-up-linkedin", SECRET, documents);
        let provider = provider(&stand_in);
        Self { stand_in, provider }
    }

    /// Somebody with this subject signs in and comes back.
    async fn returned(&self, subject: &str) -> Answer<Result<Profile, ReturnRefused>> {
        let address = self.provider.start(&call(), start()).await;
        let person = Person {
            subject: subject.to_owned(),
            email: Some("ada@example.com".to_owned()),
            email_proven: true,
            name: Some("Ada".to_owned()),
        };
        let code = self.stand_in.visit(&address.expect("an address"), &person);
        self.provider.finish(&call(), back(&code)).await
    }
}

fn provider(stand_in: &StandInProvider) -> Arc<dyn IdentityProvider> {
    let manifest = LinkedIn.manifest();
    let pairs = [(CLIENT_ID, "made-up-linkedin"), (CLIENT_SECRET, SECRET)];
    let source: HashMap<String, String> = pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect();
    let env = Env::from_source(source).declared(&manifest.env);
    let host = HostHandle::builder(manifest.id, Arc::new(FixedClock::at(TEST_NOW)))
        .env(env.expect("declared"))
        .outbound(Arc::new(stand_in.clone()))
        .build();
    let mut registrar = Registrar::default();
    LinkedIn.register(&mut registrar);
    let registration = registrar.into_registrations().remove(0);
    let contract = (registration.factory)(host).expect("the provider");
    contract
        .get::<dyn IdentityProvider>()
        .expect("an identity provider")
}

fn call() -> Call {
    let [acme, _] = two_workspaces();
    call_in(&acme)
}

fn start() -> Start {
    Start {
        callback: Url::parse(CALLBACK).expect("an address"),
        state: Token::new("s"),
        nonce: Token::new("n"),
        challenge: "c".to_owned(),
        registration: false,
    }
}

fn back(code: &str) -> Return {
    Return {
        code: Token::new(code),
        callback: Url::parse(CALLBACK).expect("an address"),
        proof_key: Token::new("p"),
        nonce: Token::new("n"),
        issuer: None,
    }
}

#[async_trait]
impl Bench for LinkedInBench {
    fn provider(&self) -> Arc<dyn IdentityProvider> {
        Arc::clone(&self.provider)
    }

    fn expected(&self) -> ProviderDescription {
        ProviderDescription {
            id: "linkedin".to_owned(),
            label: "LinkedIn".to_owned(),
            scopes: ["profile", "email", "openid"].map(str::to_owned).to_vec(),
            address_proof: AddressProof::Claim,
            opens_accounts: true,
            uses_proof_key: false,
            uses_nonce: false,
            has_registration: false,
        }
    }

    fn client_secret(&self) -> String {
        SECRET.to_owned()
    }

    async fn visit(&self, address: &Url, account: &Account, _: ServerAnswer) -> Token {
        let person = Person {
            subject: account.number.clone(),
            email: account.email.clone(),
            email_proven: account.email_proven,
            name: Some(account.name.clone()),
        };
        Token::new(self.stand_in.visit(address, &person))
    }
}

#[tokio::test]
async fn linkedin_keeps_the_rules_of_a_provider() {
    conformance::provider(&LinkedInBench::new()).await;
}

#[test]
fn its_manifest_and_its_registration_hold() {
    assert_eq!(registration_problems(&LinkedIn), Vec::<String>::new());
}

/// The start of `identity/providers.json`, with its members in the order the old server wrote them: no proof key.
#[tokio::test]
async fn a_start_is_written_as_before() {
    let bench = LinkedInBench::new();
    let described = bench.provider.describe(&call(), Nothing {}).await;
    assert_eq!(described.expect("a provider").id, "linkedin");
    let address = bench.provider.start(&call(), start()).await;
    let expected = "https://www.linkedin.com/oauth/v2/authorization?response_type=code&client_id=made-up-linkedin\
                    &state=s&scope=profile+email+openid\
                    &redirect_uri=http%3A%2F%2Flocalhost%3A4311%2Fapi%2Fauth%2Fcallback%2Flinkedin";
    assert_eq!(address.expect("an address").as_str(), expected);
}

/// A profile that cannot be read, or that names nobody, brings nobody in.
#[tokio::test]
async fn a_profile_that_cannot_be_read_or_names_nobody_brings_nobody_in() {
    let bench = LinkedInBench::new();
    let broken = bench.returned(BROKEN_PROFILE).await;
    assert!(broken.is_err(), "{broken:?}");
    let nobody = bench.returned(NOBODY).await;
    let refused = nobody.expect("an answer").expect_err("nobody");
    assert_eq!(refused, ReturnRefused::UnableToGetUserInfo);
    let somebody = bench.returned("4711").await;
    let profile = somebody.expect("an answer").expect("somebody came back");
    assert_eq!(profile.subject, "4711");
}

#[tokio::test]
async fn linkedin_has_no_address_that_ends_its_session() {
    let bench = LinkedInBench::new();
    let sign_out = SignOut {
        identity: None,
        return_to: Url::parse("http://localhost:4311/").expect("an address"),
    };
    let address = bench.provider.sign_out(&call(), sign_out).await;
    assert_eq!(address.expect("an answer"), None);
}
