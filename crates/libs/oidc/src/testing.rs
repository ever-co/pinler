// SPDX-License-Identifier: Apache-2.0
//! An issuer in memory, for tests of a provider: it serves its discovery document, its keys, the token endpoint and the
//! profile endpoint, as a real issuer does, to whoever asks through it as through the guarded client.
//!
//! A test lets somebody sign in with [`StandInIssuer::visit`] and gets the code the browser comes back with. A code works
//! once, for the address it was given for and, when a challenge came with the start, for the proof key behind it.
//! [`StandInProvider`] does the same for a provider of plain OAuth 2.0.
#![expect(
    clippy::expect_used,
    clippy::missing_panics_doc,
    reason = "only tests use this module, and a test stops where it fails"
)]

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use ever_pinler_plugin_api::outbound::{
    BodyReader, HttpRequest, HttpStream, Outbound, OutboundError, Reason,
};
use ring::digest::{SHA256, digest};
use ring::rand::SystemRandom;
use ring::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair as _};
use serde_json::{Value, json};
use time::OffsetDateTime;
use time::macros::datetime;
use url::Url;
use url::form_urlencoded::parse;

mod provider;

pub use provider::{Documents, StandInProvider};

/// The time its tokens are made at until a test sets another: the time the tests of the product start at.
const STARTS_AT: OffsetDateTime = datetime!(2026-03-02 09:00 UTC);
/// How long a signed token of the stand-in lasts.
const TOKEN_SECONDS: i64 = 600;

/// Somebody with an account at the issuer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    /// What tells the account from every other one there.
    pub subject: String,
    /// Their address there.
    pub email: Option<String>,
    /// Whether the issuer says that the address was checked.
    pub email_proven: bool,
    /// How they are called there.
    pub name: Option<String>,
}

/// How the issuer answers one sign-in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answering {
    /// As it should.
    Sound,
    /// With the nonce of somebody else's start in the signed token.
    ForeignNonce,
    /// With a signed token that names no nonce.
    NoNonce,
    /// With a token signed by a key the issuer never published.
    UnknownKey,
    /// With a token for another client.
    OtherAudience,
    /// With a token whose end has passed by more than the tolerance.
    Ended,
}

/// The issuer. A copy is the same issuer.
#[derive(Clone)]
pub struct StandInIssuer {
    state: Arc<Mutex<State>>,
}

impl std::fmt::Debug for StandInIssuer {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("StandInIssuer")
            .finish_non_exhaustive()
    }
}

struct State {
    issuer: Url,
    client_id: String,
    client_secret: String,
    key: SigningKey,
    grants: BTreeMap<String, Grant>,
    people: BTreeMap<String, Person>,
    given: u64,
    turns: u64,
    down: bool,
    address_in_profile_only: bool,
    with_sign_out: bool,
    reads: BTreeMap<String, u64>,
    now: OffsetDateTime,
}

struct Grant {
    person: Person,
    callback: String,
    challenge: Option<String>,
    nonce: Option<String>,
    answering: Answering,
}

struct SigningKey {
    id: String,
    pair: EcdsaKeyPair,
}

impl SigningKey {
    fn new(id: String) -> Self {
        let random = SystemRandom::new();
        let made = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &random);
        let made = made.expect("a key in memory");
        let pair =
            EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, made.as_ref(), &random);
        let pair = pair.expect("the key just made");
        Self { id, pair }
    }

    fn published(&self) -> Value {
        let point = self.pair.public_key().as_ref();
        json!({
            "kty": "EC",
            "crv": "P-256",
            "use": "sig",
            "alg": "ES256",
            "kid": self.id,
            "x": URL_SAFE_NO_PAD.encode(&point[1..33]),
            "y": URL_SAFE_NO_PAD.encode(&point[33..65]),
        })
    }

    fn signed(&self, claims: &Value) -> String {
        let header = json!({"alg": "ES256", "kid": self.id, "typ": "JWT"});
        let encode = |value: &Value| URL_SAFE_NO_PAD.encode(value.to_string());
        let message = format!("{}.{}", encode(&header), encode(claims));
        let signature = self.pair.sign(&SystemRandom::new(), message.as_bytes());
        let signature = signature.expect("a signature in memory");
        format!("{message}.{}", URL_SAFE_NO_PAD.encode(signature.as_ref()))
    }
}

impl StandInIssuer {
    /// An issuer at this address, that knows this installation by this id and secret.
    #[must_use]
    pub fn new(issuer: &str, client_id: &str, client_secret: &str) -> Self {
        let issuer = Url::parse(issuer).expect("an address");
        let state = State {
            issuer,
            client_id: client_id.to_owned(),
            client_secret: client_secret.to_owned(),
            key: SigningKey::new("stand-in-1".to_owned()),
            grants: BTreeMap::new(),
            people: BTreeMap::new(),
            given: 0,
            turns: 0,
            down: false,
            address_in_profile_only: false,
            with_sign_out: true,
            reads: BTreeMap::new(),
            now: STARTS_AT,
        };
        Self {
            state: Arc::new(Mutex::new(state)),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The time its tokens are made at. A test that moves its own clock moves this one too.
    pub fn set_now(&self, now: OffsetDateTime) {
        self.state().now = now;
    }

    /// Whether it answers no call at all.
    pub fn set_down(&self, down: bool) {
        self.state().down = down;
    }

    /// Puts the address and its proof in the profile only, not in the signed token.
    pub fn put_address_in_profile_only(&self) {
        self.state().address_in_profile_only = true;
    }

    /// Serves no address that ends a session.
    pub fn without_sign_out(&self) {
        self.state().with_sign_out = false;
    }

    /// Signs with a new key from now on, and publishes only that one.
    pub fn turn_keys(&self) {
        let mut state = self.state();
        state.turns += 1;
        let next = format!("stand-in-{}", state.turns + 1);
        state.key = SigningKey::new(next);
    }

    /// How often a path was read.
    #[must_use]
    pub fn reads(&self, path: &str) -> u64 {
        self.state().reads.get(path).copied().unwrap_or_default()
    }

    /// Lets somebody sign in, to which `address` led, and gives the code the browser comes back with.
    #[must_use]
    pub fn visit(&self, address: &Url, person: &Person, answering: Answering) -> String {
        let member = |name: &str| {
            let mut members = address.query_pairs();
            members
                .find(|(member, _)| member == name)
                .map(|(_, value)| value.into_owned())
        };
        let grant = Grant {
            person: person.clone(),
            callback: member("redirect_uri").unwrap_or_default(),
            challenge: member("code_challenge"),
            nonce: member("nonce"),
            answering,
        };
        let mut state = self.state();
        state.given += 1;
        let code = format!("stand-in-code-{}", state.given);
        state.grants.insert(code.clone(), grant);
        code
    }

    /// The address of a path at the issuer.
    #[must_use]
    pub fn at(&self, path: &str) -> Url {
        let issuer = self.state().issuer.clone();
        let address = format!("{}{path}", issuer.as_str().trim_end_matches('/'));
        Url::parse(&address).expect("an address")
    }

    fn answer(&self, request: &HttpRequest) -> (u16, Value) {
        let issuer = self.state().issuer.clone();
        let base = issuer.as_str().trim_end_matches('/');
        let path = request.url.as_str().split('?').next().unwrap_or_default();
        let path = path.strip_prefix(base).unwrap_or(path).to_owned();
        *self.state().reads.entry(path.clone()).or_default() += 1;
        match path.as_str() {
            "/.well-known/openid-configuration" => (200, self.discovery()),
            "/keys" => (200, json!({"keys": [self.state().key.published()]})),
            "/tokens" => self.token(request),
            "/userinfo" => self.profile(request),
            _ => (404, json!({"error": "not_found"})),
        }
    }

    fn discovery(&self) -> Value {
        let state = self.state();
        let issuer = state.issuer.as_str().trim_end_matches('/');
        let mut document = json!({
            "issuer": issuer,
            "authorization_endpoint": format!("{issuer}/authorize"),
            "token_endpoint": format!("{issuer}/tokens"),
            "jwks_uri": format!("{issuer}/keys"),
            "userinfo_endpoint": format!("{issuer}/userinfo"),
            "response_types_supported": ["code"],
            "code_challenge_methods_supported": ["S256"],
        });
        if state.with_sign_out {
            document["end_session_endpoint"] = json!(format!("{issuer}/logout"));
        }
        document
    }

    fn token(&self, request: &HttpRequest) -> (u16, Value) {
        let sent: BTreeMap<String, String> = parse(&request.body.0).into_owned().collect();
        let mut state = self.state();
        if !state.knows_client(request, &sent) {
            return (401, json!({"error": "invalid_client"}));
        }
        let code = sent.get("code").cloned().unwrap_or_default();
        let Some(grant) = state.grants.remove(&code) else {
            return (400, json!({"error": "invalid_grant"}));
        };
        let verifier = sent.get("code_verifier").map_or_default(String::as_str);
        let challenge = URL_SAFE_NO_PAD.encode(digest(&SHA256, verifier.as_bytes()));
        let is_tied = grant
            .challenge
            .as_ref()
            .is_none_or(|asked| *asked == challenge);
        let is_back = sent.get("redirect_uri") == Some(&grant.callback);
        if !is_tied || !is_back {
            return (400, json!({"error": "invalid_grant"}));
        }
        state.given += 1;
        let access = format!("stand-in-access-{}", state.given);
        let signed = state.identity_token(&grant);
        state.people.insert(access.clone(), grant.person);
        let granted = json!({
            "access_token": access,
            "token_type": "Bearer",
            "expires_in": TOKEN_SECONDS,
            "id_token": signed,
            "scope": "openid profile email",
        });
        (200, granted)
    }

    fn profile(&self, request: &HttpRequest) -> (u16, Value) {
        let bearer = request
            .headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("authorization"));
        let access = bearer.and_then(|(_, value)| value.strip_prefix("Bearer "));
        let state = self.state();
        let Some(person) = access.and_then(|access| state.people.get(access)) else {
            return (401, json!({"error": "invalid_token"}));
        };
        let profile = json!({
            "sub": person.subject,
            "email": person.email,
            "email_verified": person.email_proven,
            "name": person.name,
        });
        (200, profile)
    }
}

impl State {
    /// The client named in the header or in the form, with its secret.
    fn knows_client(&self, request: &HttpRequest, sent: &BTreeMap<String, String>) -> bool {
        let header = request
            .headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("authorization"));
        let basic = header.and_then(|(_, value)| value.strip_prefix("Basic "));
        let named = match basic {
            Some(basic) => from_basic(basic),
            None => (
                sent.get("client_id").cloned(),
                sent.get("client_secret").cloned(),
            ),
        };
        named
            == (
                Some(self.client_id.clone()),
                Some(self.client_secret.clone()),
            )
    }

    fn identity_token(&self, grant: &Grant) -> String {
        let now = self.now.unix_timestamp();
        let issuer = self.issuer.as_str().trim_end_matches('/');
        let mut claims = json!({
            "iss": issuer,
            "aud": self.client_id,
            "sub": grant.person.subject,
            "name": grant.person.name,
            "nonce": grant.nonce,
            "iat": now,
            "exp": now + TOKEN_SECONDS,
        });
        if !self.address_in_profile_only {
            claims["email"] = json!(grant.person.email);
            claims["email_verified"] = json!(grant.person.email_proven);
        }
        match grant.answering {
            Answering::Sound | Answering::UnknownKey => {}
            Answering::ForeignNonce => claims["nonce"] = json!("somebody-elses-nonce"),
            Answering::NoNonce => drop(claims.as_object_mut().map(|claims| claims.remove("nonce"))),
            Answering::OtherAudience => claims["aud"] = json!("another-client"),
            Answering::Ended => claims["exp"] = json!(now - 31),
        }
        if grant.answering == Answering::UnknownKey {
            return SigningKey::new("never-published".to_owned()).signed(&claims);
        }
        self.key.signed(&claims)
    }
}

fn from_basic(basic: &str) -> (Option<String>, Option<String>) {
    let decoded = STANDARD
        .decode(basic)
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok());
    let Some((id, secret)) = decoded.as_deref().and_then(|text| text.split_once(':')) else {
        return (None, None);
    };
    let plain = |part: &str| {
        parse(format!("v={part}").as_bytes())
            .next()
            .map(|(_, value)| value.into_owned())
    };
    (plain(id), plain(secret))
}

/// A body that comes in one piece.
struct Whole(Option<Vec<u8>>);

#[async_trait]
impl BodyReader for Whole {
    async fn next(&mut self) -> Result<Option<Vec<u8>>, OutboundError> {
        Ok(self.0.take())
    }
}

#[async_trait]
impl Outbound for StandInIssuer {
    async fn open(&self, request: HttpRequest) -> Result<HttpStream, OutboundError> {
        if self.state().down {
            return Err(OutboundError::new(
                Reason::ConnectionRefused,
                "the stand-in issuer is down",
            ));
        }
        let (status, body) = self.answer(&request);
        Ok(HttpStream {
            status,
            url: request.url,
            headers: vec![("content-type".to_owned(), "application/json".to_owned())],
            body: Box::new(Whole(Some(body.to_string().into_bytes()))),
        })
    }

    async fn text_records(&self, _: &str) -> Result<Vec<String>, OutboundError> {
        Ok(Vec::new())
    }
}
