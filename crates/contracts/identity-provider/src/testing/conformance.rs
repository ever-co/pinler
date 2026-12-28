// SPDX-License-Identifier: Apache-2.0
//! What every provider holds to.
//!
//! ```ignore
//! #[tokio::test]
//! async fn it_keeps_the_rules_of_a_provider() {
//!     conformance::provider(&GoogleBench::new()).await;
//! }
//! ```

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::contract::{Call, Nothing};
use ever_pinler_test_utils::{call_in, two_workspaces};
use url::Url;

use crate::{
    AddressProof, IdentityProvider, Profile, ProviderDescription, Return, ReturnRefused, SignOut,
    Start, Token,
};

/// Somebody with an account at the other server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    /// What tells it from every other one there: digits only, because one of the servers has numbers.
    pub number: String,
    /// Their address there.
    pub email: Option<String>,
    /// Whether the server says that the address was checked.
    pub email_proven: bool,
    /// How they are called there.
    pub name: String,
}

/// How the other server answers one return.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerAnswer {
    /// As it should.
    Sound,
    /// With the nonce of somebody else's start in its signed token.
    ForeignNonce,
    /// With a signed token that names no nonce.
    NoNonce,
}

/// What a suite needs of the provider it tests.
#[async_trait]
pub trait Bench: Send + Sync {
    /// The provider under test, with made-up settings.
    fn provider(&self) -> Arc<dyn IdentityProvider>;

    /// What the provider has to say about itself.
    fn expected(&self) -> ProviderDescription;

    /// The secret of this installation at the other server, as the settings have it.
    fn client_secret(&self) -> String;

    /// Lets somebody sign in at the other server, to which `address` led, and gives the code the browser comes back with.
    /// The server takes a code once, and where the provider uses a proof key only with the one behind the challenge in
    /// `address`.
    async fn visit(&self, address: &Url, account: &Account, answer: ServerAnswer) -> Token;
}

const CALLBACK: &str = "https://app.example.com/api/auth/callback/made-up";

/// The challenge of [`PROOF_KEY`], from the example in RFC 7636.
const CHALLENGE: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";
const PROOF_KEY: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";

fn call() -> Call {
    let [acme, _] = two_workspaces();
    Call {
        workspace: None,
        ..call_in(&acme)
    }
}

fn url(text: &str) -> Url {
    Url::parse(text).expect("an address")
}

fn ada() -> Account {
    Account {
        number: "4711".to_owned(),
        email: Some("ada@example.com".to_owned()),
        email_proven: true,
        name: "Ada".to_owned(),
    }
}

fn start() -> Start {
    Start {
        callback: url(CALLBACK),
        state: Token::new("made-up-state"),
        nonce: Token::new("made-up-nonce"),
        challenge: CHALLENGE.to_owned(),
        registration: false,
    }
}

fn back_with(code: Token) -> Return {
    Return {
        callback: url(CALLBACK),
        code,
        issuer: None,
        nonce: start().nonce,
        proof_key: Token::new(PROOF_KEY),
    }
}

/// Everything below, one after the other.
pub async fn provider(bench: &impl Bench) {
    description(bench).await;
    start_address(bench).await;
    people(bench).await;
    proof_of_an_address(bench).await;
    refused_returns(bench).await;
    signing_out(bench).await;
}

async fn described(bench: &impl Bench) -> ProviderDescription {
    let described = bench.provider().describe(&call(), Nothing {}).await;
    described.expect("a provider says what it is")
}

/// A provider says what it is, and an unproven address opens no account.
pub async fn description(bench: &impl Bench) {
    let found = described(bench).await;
    assert_eq!(found, bench.expected());
    let is_word = |word: &str| {
        let plain = |one: char| one.is_ascii_lowercase() || one.is_ascii_digit();
        !word.is_empty() && word.chars().all(plain)
    };
    assert!(found.id.split('-').all(is_word), "the id {}", found.id);
    assert!(!found.label.trim().is_empty(), "a button needs a name");
    let scopes: BTreeSet<&String> = found.scopes.iter().collect();
    assert_eq!(scopes.len(), found.scopes.len(), "every scope once");
    let may_open = found.opens_accounts && found.address_proof == AddressProof::Never;
    assert!(!may_open, "an unproven address opens no account");
}

async fn address(bench: &impl Bench, start: Start) -> Url {
    let address = bench.provider().start(&call(), start).await;
    address.expect("an address")
}

fn members(address: &Url) -> BTreeMap<String, String> {
    let members: Vec<(String, String)> = address.query_pairs().into_owned().collect();
    let named: BTreeMap<String, String> = members.iter().cloned().collect();
    assert_eq!(named.len(), members.len(), "every member once");
    named
}

/// The address at the provider ties the return to its start and gives nothing away.
pub async fn start_address(bench: &impl Bench) {
    let described = described(bench).await;
    let plain = address(bench, start()).await;
    assert_eq!(plain.scheme(), "https", "a browser signs in over https");
    let found = members(&plain);
    let member = |name: &str| found.get(name).map(String::as_str);
    assert_eq!(member("response_type"), Some("code"));
    assert_eq!(member("redirect_uri"), Some(CALLBACK));
    assert_eq!(member("state"), Some("made-up-state"));
    let client = member("client_id").unwrap_or_default();
    assert!(!client.is_empty(), "the installation is named");
    let scope = member("scope").unwrap_or_default();
    let asked: BTreeSet<&str> = scope.split([' ', ',']).collect();
    let declared: BTreeSet<&str> = described.scopes.iter().map(String::as_str).collect();
    assert_eq!(asked, declared, "it asks for what it declares");

    let challenge = described.uses_proof_key.then_some(CHALLENGE);
    assert_eq!(member("code_challenge"), challenge);
    let method = described.uses_proof_key.then_some("S256");
    assert_eq!(member("code_challenge_method"), method);
    let nonce = described.uses_nonce.then_some("made-up-nonce");
    assert_eq!(member("nonce"), nonce, "the nonce travels with the start");
    let secret = bench.client_secret();
    assert!(!plain.as_str().contains(&secret), "the secret stays here");

    let registration = Start {
        registration: true,
        ..start()
    };
    let registration = members(&address(bench, registration).await);
    let mut expected = found.clone();
    if described.has_registration {
        expected.insert("prompt".to_owned(), "create".to_owned());
    }
    assert_eq!(registration, expected);
}

async fn returned(
    bench: &impl Bench,
    account: &Account,
    answer: ServerAnswer,
) -> Result<Profile, ReturnRefused> {
    let address = address(bench, start()).await;
    let code = bench.visit(&address, account, answer).await;
    finish(bench, back_with(code)).await
}

async fn profile_of(bench: &impl Bench, account: &Account) -> Profile {
    let returned = returned(bench, account, ServerAnswer::Sound).await;
    returned.expect("somebody came back")
}

/// A person is always the same one, also with another name and address, and never somebody else.
pub async fn people(bench: &impl Bench) {
    let ada = ada();
    let first = profile_of(bench, &ada).await;
    assert!(!first.subject.is_empty(), "somebody came back");
    assert_eq!(first.email, ada.email);
    assert_eq!(first.name.as_deref(), Some("Ada"));
    assert_ne!(first.tokens.access.reveal(), "");
    let printed = format!("{first:?}");
    let token = first.tokens.access.reveal();
    assert!(!printed.contains(token), "a token is never in a log");

    let moved = Account {
        email: Some("ada@example.net".to_owned()),
        name: "Ada L.".to_owned(),
        ..ada.clone()
    };
    let moved = profile_of(bench, &moved).await;
    assert_eq!(moved.subject, first.subject, "the same account");
    let other = Account {
        number: "4712".to_owned(),
        ..ada
    };
    let other = profile_of(bench, &other).await;
    assert_ne!(
        other.subject, first.subject,
        "another account, same address"
    );
}

/// An address is proven when the other server says so, and never otherwise.
pub async fn proof_of_an_address(bench: &impl Bench) {
    let gives_proof = described(bench).await.address_proof != AddressProof::Never;
    let proven = profile_of(bench, &ada()).await;
    assert_eq!(proven.email_proven, gives_proof, "what the server says");
    let unproven = Account {
        email_proven: false,
        ..ada()
    };
    let unproven = profile_of(bench, &unproven).await;
    assert!(!unproven.email_proven, "nobody has proven this address");
    let without = Account {
        email: None,
        ..ada()
    };
    let without = profile_of(bench, &without).await;
    assert_eq!(without.email, None);
    assert!(!without.email_proven, "there is no address to prove");
}

async fn finish(bench: &impl Bench, back: Return) -> Result<Profile, ReturnRefused> {
    let finished = bench.provider().finish(&call(), back).await;
    finished.expect("an answer")
}

async fn fresh_code(bench: &impl Bench) -> Token {
    let address = address(bench, start()).await;
    bench.visit(&address, &ada(), ServerAnswer::Sound).await
}

/// A return that does not belong to its start brings nobody in.
pub async fn refused_returns(bench: &impl Bench) {
    let described = described(bench).await;
    let unknown = back_with(Token::new("a-code-nobody-got"));
    let refused = finish(bench, unknown).await;
    assert_eq!(refused, Err(ReturnRefused::InvalidCode));

    let once = back_with(fresh_code(bench).await);
    let first = finish(bench, once.clone()).await;
    assert!(first.is_ok(), "the code is good");
    let again = finish(bench, once).await;
    let again = again.expect_err("a code is good for one exchange");
    assert_eq!(again, ReturnRefused::InvalidCode);

    if described.uses_proof_key {
        let stolen = Return {
            proof_key: Token::new("the-proof-key-of-somebody-else"),
            ..back_with(fresh_code(bench).await)
        };
        let refused = finish(bench, stolen).await;
        let refused = refused.expect_err("the proof key is sent along");
        assert_eq!(refused, ReturnRefused::InvalidCode);
    }
    if described.uses_nonce {
        let mixed_up = Return {
            issuer: Some("https://accounts.example.net".to_owned()),
            ..back_with(fresh_code(bench).await)
        };
        let refused = finish(bench, mixed_up).await;
        let refused = refused.expect_err("the issuer is compared");
        assert_eq!(refused, ReturnRefused::IssuerMismatch);
        for answer in [ServerAnswer::ForeignNonce, ServerAnswer::NoNonce] {
            let refused = returned(bench, &ada(), answer).await;
            let refused = refused.expect_err("the nonce is compared");
            assert_eq!(refused, ReturnRefused::UnableToGetUserInfo);
        }
    }
}

/// A provider with an address for signing out sends the browser back here.
pub async fn signing_out(bench: &impl Bench) {
    const HOME: &str = "https://app.example.com/";
    let profile = profile_of(bench, &ada()).await;
    let sign_out = SignOut {
        identity: profile.tokens.identity,
        return_to: url(HOME),
    };
    let address = bench.provider().sign_out(&call(), sign_out).await;
    if let Some(address) = address.expect("an answer") {
        assert_eq!(address.scheme(), "https");
        let back = members(&address);
        let back = back.get("post_logout_redirect_uri");
        assert_eq!(back.map(String::as_str), Some(HOME));
    }
}
