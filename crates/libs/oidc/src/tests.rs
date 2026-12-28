// SPDX-License-Identifier: Apache-2.0
use base64::Engine as _;
use ever_pinler_identity_provider_api::Token;
use time::Duration;
use time::macros::datetime;

use super::*;
use crate::testing::{Answering, Person, StandInIssuer};

const ISSUER: &str = "https://id.example.test";
const CLIENT: &str = "pinler";
const SECRET: &str = "made-up-client-secret";
const CALLBACK: &str = "http://localhost:4311/api/auth/callback/ever-id";
const NOW: OffsetDateTime = datetime!(2026-03-02 09:00 UTC);
/// The proof key of the example in RFC 7636, with its challenge.
const PROOF_KEY: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
const CHALLENGE: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";

struct Bench {
    issuer: StandInIssuer,
    client: Client,
}

impl Bench {
    fn new(secret_in: SecretIn) -> Self {
        let issuer = StandInIssuer::new(ISSUER, CLIENT, SECRET);
        issuer.set_now(NOW);
        let settings = ClientSettings {
            issuer: Url::parse(ISSUER).expect("an address"),
            client_id: CLIENT.to_owned(),
            client_secret: Secret::new(SECRET),
            secret_in,
        };
        Self {
            issuer,
            client: Client::new(settings),
        }
    }

    async fn start(&self, now: OffsetDateTime) -> Answer<Url> {
        let start = Start {
            callback: Url::parse(CALLBACK).expect("an address"),
            state: Token::new("made-up-state"),
            nonce: Token::new(format!("nonce-at-{}", now.unix_timestamp())),
            challenge: CHALLENGE.to_owned(),
            registration: false,
        };
        let scopes = ["openid", "profile", "email"].map(str::to_owned);
        self.client
            .start(&self.issuer, now, &start, &scopes, &[])
            .await
    }

    /// A start, a sign-in at the issuer answered so, and the return.
    async fn sign_in(
        &self,
        now: OffsetDateTime,
        answering: Answering,
    ) -> Result<Identity, ReturnRefused> {
        let address = self.start(now).await.expect("a start");
        let code = self.issuer.visit(&address, &ada(), answering);
        self.finish(now, &code, PROOF_KEY).await.expect("an answer")
    }

    async fn finish(
        &self,
        now: OffsetDateTime,
        code: &str,
        proof_key: &str,
    ) -> Answer<Result<Identity, ReturnRefused>> {
        let back = Return {
            callback: Url::parse(CALLBACK).expect("an address"),
            code: Token::new(code),
            issuer: None,
            nonce: Token::new(format!("nonce-at-{}", now.unix_timestamp())),
            proof_key: Token::new(proof_key),
        };
        self.client.finish(&self.issuer, now, &back).await
    }
}

fn ada() -> Person {
    Person {
        subject: "ada-at-the-issuer".to_owned(),
        email: Some("ada@example.test".to_owned()),
        email_proven: true,
        name: Some("Ada Example".to_owned()),
    }
}

#[tokio::test]
async fn a_start_carries_its_members_in_the_old_order() {
    let bench = Bench::new(SecretIn::Header);
    let address = bench.start(NOW).await.expect("a start");
    let callback = "http%3A%2F%2Flocalhost%3A4311%2Fapi%2Fauth%2Fcallback%2Fever-id";
    let expected = format!(
        "{ISSUER}/authorize?response_type=code&client_id=pinler&state=made-up-state&scope=openid+profile+email\
         &redirect_uri={callback}&nonce=nonce-at-{}&code_challenge_method=S256&code_challenge={CHALLENGE}",
        NOW.unix_timestamp()
    );
    assert_eq!(address.as_str(), expected);
}

#[tokio::test]
async fn a_person_comes_back_with_a_token_that_holds() {
    for secret_in in [SecretIn::Header, SecretIn::Body] {
        let bench = Bench::new(secret_in);
        let identity = bench
            .sign_in(NOW, Answering::Sound)
            .await
            .expect("an identity");
        assert_eq!(identity.issuer, ISSUER);
        assert_eq!(identity.subject(), "ada-at-the-issuer");
        assert_eq!(identity.text("email"), Some("ada@example.test"));
        assert!(identity.email_proven());
        assert_eq!(identity.name().as_deref(), Some("Ada Example"));
        assert!(identity.tokens.identity.is_some());
        assert_eq!(
            identity.tokens.access_ends_at,
            Some(NOW + Duration::minutes(10))
        );
    }
}

#[tokio::test]
async fn a_token_that_does_not_hold_names_nobody() {
    let bench = Bench::new(SecretIn::Header);
    let refused = [
        Answering::ForeignNonce,
        Answering::NoNonce,
        Answering::OtherAudience,
        Answering::Ended,
        Answering::UnknownKey,
    ];
    for answering in refused {
        let answer = bench.sign_in(NOW, answering).await;
        assert_eq!(
            answer,
            Err(ReturnRefused::UnableToGetUserInfo),
            "{answering:?}"
        );
    }
}

#[tokio::test]
async fn a_code_works_once_and_with_its_proof_key() {
    let bench = Bench::new(SecretIn::Header);
    let address = bench.start(NOW).await.expect("a start");
    let code = bench.issuer.visit(&address, &ada(), Answering::Sound);
    let wrong_key = bench.finish(NOW, &code, "another-proof-key").await;
    assert_eq!(
        wrong_key.expect("an answer"),
        Err(ReturnRefused::InvalidCode)
    );
    let code = bench.issuer.visit(&address, &ada(), Answering::Sound);
    assert!(
        bench
            .finish(NOW, &code, PROOF_KEY)
            .await
            .expect("an answer")
            .is_ok()
    );
    let again = bench.finish(NOW, &code, PROOF_KEY).await;
    assert_eq!(again.expect("an answer"), Err(ReturnRefused::InvalidCode));
}

#[tokio::test]
async fn a_return_that_names_another_issuer_is_refused_before_the_exchange() {
    let bench = Bench::new(SecretIn::Header);
    let address = bench.start(NOW).await.expect("a start");
    let code = bench.issuer.visit(&address, &ada(), Answering::Sound);
    let back = Return {
        callback: Url::parse(CALLBACK).expect("an address"),
        code: Token::new(code),
        issuer: Some("https://other.example.test".to_owned()),
        nonce: Token::new(format!("nonce-at-{}", NOW.unix_timestamp())),
        proof_key: Token::new(PROOF_KEY),
    };
    let answer = bench.client.finish(&bench.issuer, NOW, &back).await;
    assert_eq!(
        answer.expect("an answer"),
        Err(ReturnRefused::IssuerMismatch)
    );
    assert_eq!(bench.issuer.reads("/tokens"), 0);
}

#[tokio::test]
async fn an_issuer_that_was_down_at_the_start_works_once_it_is_back() {
    let bench = Bench::new(SecretIn::Header);
    bench.issuer.set_down(true);
    let failed = bench.start(NOW).await.expect_err("no start");
    assert_eq!(failed.code, "not_reached");
    bench.issuer.set_down(false);
    assert!(bench.start(NOW + Duration::SECOND).await.is_ok());
    let discovery = "/.well-known/openid-configuration";
    assert_eq!(bench.issuer.reads(discovery), 1);
    assert!(bench.start(NOW + Duration::MINUTE).await.is_ok());
    assert_eq!(bench.issuer.reads(discovery), 1, "kept for an hour");
    assert!(
        bench
            .start(NOW + Duration::HOUR + Duration::SECOND)
            .await
            .is_ok()
    );
    assert_eq!(bench.issuer.reads(discovery), 2, "read again after an hour");
}

#[tokio::test]
async fn new_keys_are_read_at_once_and_unknown_ones_once_a_minute() {
    let bench = Bench::new(SecretIn::Header);
    assert!(bench.sign_in(NOW, Answering::Sound).await.is_ok());
    assert_eq!(bench.issuer.reads("/keys"), 1);
    bench.issuer.turn_keys();
    assert!(
        bench.sign_in(NOW, Answering::Sound).await.is_ok(),
        "the new key is read"
    );
    assert_eq!(bench.issuer.reads("/keys"), 2);
    for _ in 0..3 {
        let answer = bench
            .sign_in(NOW + Duration::SECOND, Answering::UnknownKey)
            .await;
        assert_eq!(answer, Err(ReturnRefused::UnableToGetUserInfo));
    }
    assert_eq!(
        bench.issuer.reads("/keys"),
        2,
        "no reading within a minute of the last"
    );
    let answer = bench
        .sign_in(NOW + Duration::MINUTE, Answering::UnknownKey)
        .await;
    assert_eq!(answer, Err(ReturnRefused::UnableToGetUserInfo));
    assert_eq!(bench.issuer.reads("/keys"), 3);
}

#[tokio::test]
async fn the_address_comes_from_the_profile_where_the_token_lacks_it() {
    let bench = Bench::new(SecretIn::Header);
    bench.issuer.put_address_in_profile_only();
    let identity = bench
        .sign_in(NOW, Answering::Sound)
        .await
        .expect("an identity");
    assert_eq!(identity.text("email"), Some("ada@example.test"));
    assert!(identity.email_proven());
    assert_eq!(bench.issuer.reads("/userinfo"), 1);
}

#[tokio::test]
async fn signing_out_goes_through_the_issuer_where_it_has_an_address_for_it() {
    let bench = Bench::new(SecretIn::Header);
    let sign_out = SignOut {
        identity: Some(Token::new("signed-token")),
        return_to: Url::parse("http://localhost:4311/").expect("an address"),
    };
    let address = bench.client.sign_out(&bench.issuer, NOW, &sign_out).await;
    let expected = format!(
        "{ISSUER}/logout?id_token_hint=signed-token&post_logout_redirect_uri=http%3A%2F%2Flocalhost%3A4311%2F\
         &client_id=pinler"
    );
    assert_eq!(
        address.expect("an answer").map(String::from),
        Some(expected)
    );
    let without = Bench::new(SecretIn::Header);
    without.issuer.without_sign_out();
    let address = without
        .client
        .sign_out(&without.issuer, NOW, &sign_out)
        .await;
    assert_eq!(address.expect("an answer"), None);
}

#[test]
fn the_secret_in_the_header_is_written_as_in_a_form() {
    let settings = ClientSettings {
        issuer: Url::parse(ISSUER).expect("an address"),
        client_id: "a b".to_owned(),
        client_secret: Secret::new("s:e"),
        secret_in: SecretIn::Header,
    };
    let encoded = base64::engine::general_purpose::STANDARD.encode("a+b:s%3Ae");
    assert_eq!(exchange::basic(&settings), format!("Basic {encoded}"));
}

#[test]
fn a_token_without_a_signature_of_a_key_never_counts() {
    let encode = |value: &str| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(value);
    let claims = encode(r#"{"iss":"https://id.example.test","sub":"x"}"#);
    let keys: keys::Jwks =
        serde_json::from_str(r#"{"keys":[{"kty":"oct","k":"c2VjcmV0"}]}"#).expect("keys");
    for header in [r#"{"alg":"none"}"#, r#"{"alg":"HS256"}"#] {
        let token = format!("{}.{claims}.", encode(header));
        assert_eq!(
            keys::verify(&token, &keys),
            Err(keys::Unverified::Refused),
            "{header}"
        );
    }
    assert_eq!(
        keys::verify("one.two", &keys),
        Err(keys::Unverified::Refused)
    );
}
