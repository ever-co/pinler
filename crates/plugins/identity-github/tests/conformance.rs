// SPDX-License-Identifier: Apache-2.0
//! GitHub passes the suite of its contract over a provider in memory that answers in GitHub's shapes, and keeps what
//! the old server sent and read.
#![expect(clippy::expect_used, reason = "a test stops where it fails")]

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::contract::Nothing;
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
use ever_pinler_plugin_identity_github::{CLIENT_ID, CLIENT_SECRET, EMAILS, GitHub, TOKEN, USER};
use ever_pinler_test_utils::{TEST_NOW, call_in, two_workspaces};
use serde_json::{Value, json};
use url::Url;

const SECRET: &str = "made-up-client-secret";
const CALLBACK: &str = "http://localhost:4311/api/auth/callback/github";
/// The proof key of the example in RFC 7636, and its challenge.
const PROOF_KEY: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
const CHALLENGE: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";
/// Its profile answers 500, as in the recorded case.
const BROKEN_PROFILE: &str = "5000";
/// Its address list answers 500; its profile names its address.
const BROKEN_LIST: &str = "5030";
/// Two addresses: one proven that is not the primary one, and the primary one, not proven.
const TWO_ADDRESSES: &str = "4800";

/// What GitHub answers: the profile names no address, as the old fixture had it, and the list names the address of
/// the person as primary, proven as the person is.
fn documents(request: &HttpRequest, person: &Person) -> (u16, Value) {
    let mut address = request.url.clone();
    address.set_query(None);
    let number: u64 = person.subject.parse().expect("the number of an account");
    let subject = person.subject.as_str();
    match (address.as_str(), subject) {
        (USER, BROKEN_PROFILE) | (EMAILS, BROKEN_LIST) => (500, json!({"message": "down"})),
        (USER, BROKEN_LIST) => {
            let account =
                json!({"id": number, "login": "ada", "name": person.name, "email": person.email});
            (200, account)
        }
        (USER, _) => {
            let account = json!({"id": number, "login": "ada", "name": person.name, "email": null, "avatar_url": null});
            (200, account)
        }
        (EMAILS, TWO_ADDRESSES) => {
            let list = json!([
                {"email": "ada@example.net", "primary": false, "verified": true},
                {"email": "ada@example.com", "primary": true, "verified": false},
            ]);
            (200, list)
        }
        (EMAILS, _) => {
            let entry = |email: &String| json!({"email": email, "primary": true, "verified": person.email_proven});
            (200, Value::Array(person.email.iter().map(entry).collect()))
        }
        _ => (404, json!({"message": "Not Found"})),
    }
}

struct GitHubBench {
    stand_in: StandInProvider,
    provider: Arc<dyn IdentityProvider>,
}

impl GitHubBench {
    fn new() -> Self {
        let stand_in = StandInProvider::new(TOKEN, "made-up-github", SECRET, documents);
        let provider = provider(&stand_in);
        Self { stand_in, provider }
    }

    /// The person signs in and comes back.
    async fn returned(&self, person: &Person) -> Answer {
        let address = self.provider.start(&call(), start()).await;
        let address = address.expect("an address");
        let code = self.stand_in.visit(&address, person);
        let back = Return {
            code: Token::new(code),
            callback: Url::parse(CALLBACK).expect("an address"),
            proof_key: Token::new(PROOF_KEY),
            nonce: Token::new("n"),
            issuer: None,
        };
        self.provider.finish(&call(), back).await
    }
}

type Answer = ever_pinler_core::contract::Answer<Result<Profile, ReturnRefused>>;

fn provider(stand_in: &StandInProvider) -> Arc<dyn IdentityProvider> {
    let manifest = GitHub.manifest();
    let pairs = [(CLIENT_ID, "made-up-github"), (CLIENT_SECRET, SECRET)];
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
    GitHub.register(&mut registrar);
    let registration = registrar.into_registrations().remove(0);
    let contract = (registration.factory)(host).expect("the provider");
    contract
        .get::<dyn IdentityProvider>()
        .expect("an identity provider")
}

fn call() -> ever_pinler_core::contract::Call {
    let [acme, _] = two_workspaces();
    call_in(&acme)
}

/// A start with made-up values, its challenge the one of [`PROOF_KEY`].
fn start() -> Start {
    Start {
        callback: Url::parse(CALLBACK).expect("an address"),
        state: Token::new("s"),
        nonce: Token::new("n"),
        challenge: CHALLENGE.to_owned(),
        registration: false,
    }
}

fn ada(subject: &str) -> Person {
    Person {
        subject: subject.to_owned(),
        email: Some("ada@example.com".to_owned()),
        email_proven: true,
        name: Some("Ada".to_owned()),
    }
}

#[async_trait]
impl Bench for GitHubBench {
    fn provider(&self) -> Arc<dyn IdentityProvider> {
        Arc::clone(&self.provider)
    }

    fn expected(&self) -> ProviderDescription {
        ProviderDescription {
            id: "github".to_owned(),
            label: "GitHub".to_owned(),
            scopes: ["read:user", "user:email"].map(str::to_owned).to_vec(),
            address_proof: AddressProof::AddressList,
            opens_accounts: true,
            uses_proof_key: true,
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
async fn github_keeps_the_rules_of_a_provider() {
    conformance::provider(&GitHubBench::new()).await;
}

#[test]
fn its_manifest_and_its_registration_hold() {
    assert_eq!(registration_problems(&GitHub), Vec::<String>::new());
}

/// The start of `identity/providers.json`, with its members in the order the old server wrote them.
#[tokio::test]
async fn a_start_is_written_as_before() {
    let bench = GitHubBench::new();
    let described = bench.provider.describe(&call(), Nothing {}).await;
    assert_eq!(described.expect("a provider").id, "github");
    let start = Start {
        challenge: "c".to_owned(),
        ..start()
    };
    let address = bench.provider.start(&call(), start).await;
    let expected = "https://github.com/login/oauth/authorize?response_type=code&client_id=made-up-github&state=s\
                    &scope=read%3Auser+user%3Aemail&redirect_uri=http%3A%2F%2Flocalhost%3A4311%2Fapi%2Fauth%2Fcallback%2Fgithub\
                    &code_challenge_method=S256&code_challenge=c";
    assert_eq!(address.expect("an address").as_str(), expected);
}

/// The recorded case "GitHub: the profile of the person answers 500": nobody comes in.
#[tokio::test]
async fn a_profile_that_cannot_be_read_brings_nobody_in() {
    let bench = GitHubBench::new();
    let returned = bench.returned(&ada(BROKEN_PROFILE)).await;
    assert!(returned.is_err(), "{returned:?}");
}

/// The first entry of the list with the address of the person says whether it is proven, not the first proven one.
#[tokio::test]
async fn the_primary_address_of_the_list_comes_with_its_own_proof() {
    let bench = GitHubBench::new();
    let returned = bench.returned(&ada(TWO_ADDRESSES)).await;
    let profile = returned.expect("an answer").expect("somebody came back");
    assert_eq!(profile.subject, TWO_ADDRESSES);
    assert_eq!(profile.email.as_deref(), Some("ada@example.com"));
    assert!(!profile.email_proven, "the primary address is not proven");
}

/// An address list that cannot be read leaves the address of the profile, which nobody has proven then.
#[tokio::test]
async fn without_the_list_the_address_of_the_profile_stays_unproven() {
    let bench = GitHubBench::new();
    let returned = bench.returned(&ada(BROKEN_LIST)).await;
    let profile = returned.expect("an answer").expect("somebody came back");
    assert_eq!(profile.email.as_deref(), Some("ada@example.com"));
    assert!(!profile.email_proven);
    assert_eq!(bench.stand_in.reads(EMAILS), 1);
}

/// GitHub answers a code it does not take with 200 and an error, and nobody comes in.
#[tokio::test]
async fn a_refusal_with_ok_brings_nobody_in() {
    let bench = GitHubBench::new();
    bench.stand_in.refuse_with_ok();
    let back = Return {
        code: Token::new("a-code-nobody-got"),
        callback: Url::parse(CALLBACK).expect("an address"),
        proof_key: Token::new(PROOF_KEY),
        nonce: Token::new("n"),
        issuer: None,
    };
    let refused = bench.provider.finish(&call(), back).await;
    assert_eq!(refused.expect("an answer"), Err(ReturnRefused::InvalidCode));
}

#[tokio::test]
async fn github_has_no_address_that_ends_its_session() {
    let bench = GitHubBench::new();
    let sign_out = SignOut {
        identity: None,
        return_to: Url::parse("http://localhost:4311/").expect("an address"),
    };
    let address = bench.provider.sign_out(&call(), sign_out).await;
    assert_eq!(address.expect("an answer"), None);
}
