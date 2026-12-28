// SPDX-License-Identifier: Apache-2.0
//! Facebook passes the suite of its contract over a provider in memory that answers in Facebook's shapes, and keeps
//! what the old server sent. Somebody comes in only with a token of this app, and only as the person it was given to.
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
use ever_pinler_plugin_identity_facebook::{
    CLIENT_ID, CLIENT_SECRET, DEBUG_TOKEN, Facebook, ME, TOKEN,
};
use ever_pinler_test_utils::{TEST_NOW, call_in, two_workspaces};
use serde_json::{Value, json};
use url::Url;

const SECRET: &str = "made-up-client-secret";
const CALLBACK: &str = "http://localhost:4311/api/auth/callback/facebook";
const CLIENT: &str = "made-up-facebook";
/// Facebook answers 500 when asked whom the token was given to.
const BROKEN_CHECK: &str = "5000";
/// The token was given to another app.
const OTHER_APP: &str = "7001";
/// The token is no longer valid.
const NOT_VALID: &str = "7002";
/// The profile is the one of somebody else.
const SOMEBODY_ELSE: &str = "7003";

/// What Facebook answers: whom a token was given to, asked with the token of this app, and the profile of the person.
fn documents(request: &HttpRequest, person: &Person) -> (u16, Value) {
    let mut address = request.url.clone();
    address.set_query(None);
    let query: Vec<(String, String)> = request.url.query_pairs().into_owned().collect();
    let has = |name: &str, value: &str| {
        query
            .iter()
            .any(|(key, given)| key == name && given == value)
    };
    let subject = person.subject.as_str();
    match address.as_str() {
        DEBUG_TOKEN if !has("access_token", &format!("{CLIENT}|{SECRET}")) => (
            400,
            json!({"error": {"message": "Invalid OAuth access token"}}),
        ),
        DEBUG_TOKEN if subject == BROKEN_CHECK => (500, json!({"error": {"message": "down"}})),
        DEBUG_TOKEN => {
            let app_id = if subject == OTHER_APP {
                "another-app"
            } else {
                CLIENT
            };
            let data =
                json!({"app_id": app_id, "is_valid": subject != NOT_VALID, "user_id": subject});
            (200, json!({ "data": data }))
        }
        ME if !has("fields", "id,name,email,picture") => {
            (400, json!({"error": {"message": "fields"}}))
        }
        ME => {
            let id = if subject == SOMEBODY_ELSE {
                "8008"
            } else {
                subject
            };
            let picture = json!({"data": {"url": "https://example.com/ada.png"}});
            let me =
                json!({"id": id, "name": person.name, "email": person.email, "picture": picture});
            (200, me)
        }
        _ => (404, json!({"error": {"message": "Unknown path"}})),
    }
}

struct FacebookBench {
    stand_in: StandInProvider,
    provider: Arc<dyn IdentityProvider>,
}

impl FacebookBench {
    fn new() -> Self {
        let stand_in = StandInProvider::new(TOKEN, CLIENT, SECRET, documents);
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
    let manifest = Facebook.manifest();
    let pairs = [(CLIENT_ID, CLIENT), (CLIENT_SECRET, SECRET)];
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
    Facebook.register(&mut registrar);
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
impl Bench for FacebookBench {
    fn provider(&self) -> Arc<dyn IdentityProvider> {
        Arc::clone(&self.provider)
    }

    fn expected(&self) -> ProviderDescription {
        ProviderDescription {
            id: "facebook".to_owned(),
            label: "Facebook".to_owned(),
            scopes: ["email", "public_profile"].map(str::to_owned).to_vec(),
            address_proof: AddressProof::Never,
            opens_accounts: false,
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
async fn facebook_keeps_the_rules_of_a_provider() {
    conformance::provider(&FacebookBench::new()).await;
}

#[test]
fn its_manifest_and_its_registration_hold() {
    assert_eq!(registration_problems(&Facebook), Vec::<String>::new());
}

/// The start of `identity/providers.json`, with its members in the order the old server wrote them: no proof key.
#[tokio::test]
async fn a_start_is_written_as_before() {
    let bench = FacebookBench::new();
    let described = bench.provider.describe(&call(), Nothing {}).await;
    assert_eq!(described.expect("a provider").id, "facebook");
    let address = bench.provider.start(&call(), start()).await;
    let expected = "https://www.facebook.com/v24.0/dialog/oauth?response_type=code&client_id=made-up-facebook\
                    &state=s&scope=email+public_profile\
                    &redirect_uri=http%3A%2F%2Flocalhost%3A4311%2Fapi%2Fauth%2Fcallback%2Ffacebook";
    assert_eq!(address.expect("an address").as_str(), expected);
}

/// The profile of the person comes with its picture, and with an address nobody has proven.
#[tokio::test]
async fn the_person_the_token_was_given_to_comes_in() {
    let bench = FacebookBench::new();
    let returned = bench.returned("4711").await;
    let profile = returned.expect("an answer").expect("somebody came back");
    assert_eq!(profile.subject, "4711");
    assert_eq!(profile.email.as_deref(), Some("ada@example.com"));
    assert!(!profile.email_proven);
    let picture = profile.picture.map(String::from);
    assert_eq!(picture.as_deref(), Some("https://example.com/ada.png"));
    assert_eq!(bench.stand_in.reads(DEBUG_TOKEN), 1);
}

/// A token of another app, one that is no longer valid, or a profile of somebody else brings nobody in.
#[tokio::test]
async fn a_token_of_another_app_or_person_brings_nobody_in() {
    let bench = FacebookBench::new();
    for subject in [OTHER_APP, NOT_VALID, SOMEBODY_ELSE] {
        let returned = bench.returned(subject).await;
        let refused = returned.expect("an answer").expect_err(subject);
        assert_eq!(refused, ReturnRefused::UnableToGetUserInfo, "{subject}");
    }
    assert_eq!(
        bench.stand_in.reads(ME),
        1,
        "only the profile of somebody else is read"
    );
}

/// Facebook failing on its side is a sign-in to try again.
#[tokio::test]
async fn a_check_that_fails_on_its_side_can_be_tried_again() {
    let bench = FacebookBench::new();
    let returned = bench.returned(BROKEN_CHECK).await;
    assert!(returned.is_err(), "{returned:?}");
}

#[tokio::test]
async fn facebook_has_no_address_that_ends_its_session() {
    let bench = FacebookBench::new();
    let sign_out = SignOut {
        identity: None,
        return_to: Url::parse("http://localhost:4311/").expect("an address"),
    };
    let address = bench.provider.sign_out(&call(), sign_out).await;
    assert_eq!(address.expect("an answer"), None);
}
