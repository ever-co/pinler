// SPDX-License-Identifier: Apache-2.0
//! The plain code flow over a provider in memory: the start, one exchange for each code, and the documents of the
//! holder of the token.

use serde_json::{Value, json};
use time::macros::datetime;

use super::*;
use crate::testing::{Person, StandInProvider};

const NOW: OffsetDateTime = datetime!(2026-03-02 09:00 UTC);
const TOKEN: &str = "https://provider.example.com/token";
const PROFILE: &str = "https://api.provider.example.com/me";
const SECRET: &str = "made-up-client-secret";
/// The proof key of RFC 7636 and its challenge.
const PROOF_KEY: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
const CHALLENGE: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";
const CALLBACK: &str = "https://app.example.com/api/auth/callback/made-up";

fn url(text: &str) -> Url {
    Url::parse(text).expect("an address")
}

fn client(uses_proof_key: bool) -> OAuthClient {
    OAuthClient::new(OAuthSettings {
        authorization: url("https://provider.example.com/authorize"),
        token: url(TOKEN),
        client_id: "made-up-client".to_owned(),
        client_secret: Secret::new(SECRET),
        uses_proof_key,
    })
}

/// The profile answers 500 for Bob and 403 for Eve.
fn provider() -> StandInProvider {
    StandInProvider::new(TOKEN, "made-up-client", SECRET, |_, person| {
        match person.subject.as_str() {
            "bob" => (500, json!({"error": "down"})),
            "eve" => (403, json!({"error": "forbidden"})),
            subject => (200, json!({"id": subject, "name": person.name})),
        }
    })
}

fn person(subject: &str) -> Person {
    Person {
        subject: subject.to_owned(),
        email: Some(format!("{subject}@example.com")),
        email_proven: true,
        name: Some("Ada".to_owned()),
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

fn back(code: &str) -> Return {
    Return {
        code: Token::new(code),
        callback: url(CALLBACK),
        proof_key: Token::new(PROOF_KEY),
        nonce: Token::new("made-up-nonce"),
        issuer: None,
    }
}

fn scopes() -> Vec<String> {
    vec!["read".to_owned(), "email".to_owned()]
}

#[test]
fn a_start_carries_a_challenge_only_where_the_provider_takes_one() {
    let with = client(true).start(&start(), &scopes());
    let expected = "https://provider.example.com/authorize?response_type=code&client_id=made-up-client\
                    &state=made-up-state&scope=read+email\
                    &redirect_uri=https%3A%2F%2Fapp.example.com%2Fapi%2Fauth%2Fcallback%2Fmade-up\
                    &code_challenge_method=S256&code_challenge=E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";
    assert_eq!(with.as_str(), expected);
    let without = client(false).start(&start(), &scopes());
    let plain = expected.split("&code_challenge_method").next();
    assert_eq!(Some(without.as_str()), plain);
    assert!(!without.as_str().contains(SECRET), "the secret stays here");
}

#[tokio::test]
async fn a_code_is_exchanged_once_and_only_with_its_proof_key() {
    let provider = provider();
    let client = client(true);
    let address = client.start(&start(), &scopes());
    let code = provider.visit(&address, &person("ada"));
    let tokens = client.exchange(&provider, NOW, &back(&code)).await;
    let tokens = tokens.expect("an answer").expect("the code is good");
    assert!(tokens.access.reveal().starts_with("stand-in-access-"));
    assert_eq!(tokens.identity, None, "no signed token");

    let again = client.exchange(&provider, NOW, &back(&code)).await;
    assert_eq!(again.expect("an answer"), Err(ReturnRefused::InvalidCode));
    let stolen = Return {
        proof_key: Token::new("the-proof-key-of-somebody-else"),
        ..back(&provider.visit(&address, &person("ada")))
    };
    let stolen = client.exchange(&provider, NOW, &stolen).await;
    assert_eq!(stolen.expect("an answer"), Err(ReturnRefused::InvalidCode));
}

/// A provider that answers 200 with an error and no token takes nobody in.
#[tokio::test]
async fn a_refusal_with_ok_takes_nobody_in() {
    let provider = provider();
    provider.refuse_with_ok();
    let refused = client(false)
        .exchange(&provider, NOW, &back("a-code-nobody-got"))
        .await;
    assert_eq!(refused.expect("an answer"), Err(ReturnRefused::InvalidCode));
}

#[tokio::test]
async fn the_documents_of_the_holder_of_the_token_are_read_and_a_failure_there_is_tried_again() {
    let provider = provider();
    let client = client(false);
    let address = client.start(&start(), &scopes());
    let mut accesses = Vec::new();
    for subject in ["ada", "bob", "eve"] {
        let code = provider.visit(&address, &person(subject));
        let tokens = client.exchange(&provider, NOW, &back(&code)).await;
        let tokens = tokens.expect("an answer").expect("the code is good");
        accesses.push(tokens.access);
    }
    let [ada, bob, eve] = <[Token; 3]>::try_from(accesses).expect("three tokens");

    let read: Option<Value> = client
        .read(&provider, url(PROFILE), &ada)
        .await
        .expect("an answer");
    assert_eq!(read, Some(json!({"id": "ada", "name": "Ada"})));
    let failed = client.read::<Value>(&provider, url(PROFILE), &bob).await;
    assert_eq!(failed.expect_err("tried again").code, "issuer_unavailable");
    let refused = client.read::<Value>(&provider, url(PROFILE), &eve).await;
    assert_eq!(refused.expect("an answer"), None);
    let nobody = client
        .read::<Value>(&provider, url(PROFILE), &Token::new("made-up"))
        .await;
    assert_eq!(nobody.expect("an answer"), None);
    assert_eq!(provider.reads(PROFILE), 4);

    provider.set_down(true);
    let down = client.exchange(&provider, NOW, &back("any")).await;
    assert!(down.is_err(), "a provider that is down is tried again");
}
