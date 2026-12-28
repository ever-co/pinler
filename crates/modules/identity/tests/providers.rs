// SPDX-License-Identifier: Apache-2.0
//! Signing in with the account of another server and connecting one, held to the recorded cases of
//! `identity/providers.json`, `identity/surface.json` and `identity/issuer-down.json`. The providers are stand-ins that
//! keep to the contract: each code is good once, with the proof key of its start.

#![expect(clippy::expect_used, reason = "a test stops where it fails")]

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_core::env::Env;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_http::ClientAddress;
use ever_pinler_identity_provider_api::{
    AddressProof, IdentityProvider, Profile, ProviderDescription, ProviderTokens, Return,
    ReturnRefused, SignOut, Start, Token,
};
use ever_pinler_mod_identity::IdentityModule;
use ever_pinler_module_api::Module as _;
use ever_pinler_module_api::testing::TestHost;
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use time::Duration;
use url::Url;

const APP: &str = "http://localhost:4311";
const ISSUER: &str = "https://id.example.test";
const NOT_PROVEN: &str = "/sign-in?error=email_not_verified&error_description=Verify+your+email+address+with+your+identity+provider.";

/// A provider of the tests. It gives the codes it was told to give, each once.
#[derive(Clone)]
struct Elsewhere {
    description: ProviderDescription,
    inner: Arc<Mutex<Inner>>,
    down: Arc<AtomicBool>,
}

#[derive(Default)]
struct Inner {
    /// The starts it saw, by their state.
    started: HashMap<String, Start>,
    /// What each code gives, and the state of the start it belongs to.
    codes: HashMap<String, (String, Result<Profile, ReturnRefused>)>,
}

impl Elsewhere {
    fn new(id: &str, address_proof: AddressProof, opens_accounts: bool) -> Self {
        let description = ProviderDescription {
            id: id.to_owned(),
            label: id.to_owned(),
            scopes: vec!["openid".to_owned()],
            address_proof,
            opens_accounts,
            uses_proof_key: true,
            uses_nonce: true,
            has_registration: id == "ever-id",
        };
        Self {
            description,
            inner: Arc::default(),
            down: Arc::default(),
        }
    }

    fn inner(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The person comes back from the start of this state with a code.
    fn sends_back(&self, state: &str, came: Result<Profile, ReturnRefused>) -> String {
        let code = format!("code-{}", self.inner().codes.len());
        let kept = (state.to_owned(), came);
        self.inner().codes.insert(code.clone(), kept);
        code
    }

    fn start_of(&self, state: &str) -> Start {
        self.inner().started.get(state).cloned().expect("a start")
    }
}

#[async_trait]
impl IdentityProvider for Elsewhere {
    async fn describe(&self, _: &Call, _: Nothing) -> Answer<ProviderDescription> {
        Ok(self.description.clone())
    }

    async fn start(&self, _: &Call, start: Start) -> Answer<Url> {
        if self.down.load(Ordering::SeqCst) {
            return Err(CallError::retry(
                "not_reached",
                "the made-up provider is down",
            ));
        }
        let mut address = Url::parse(ISSUER).expect("an address");
        address.set_path(&format!("/{}/authorize", self.description.id));
        address
            .query_pairs_mut()
            .append_pair("state", start.state.reveal())
            .append_pair("redirect_uri", start.callback.as_str());
        let state = start.state.reveal().to_owned();
        self.inner().started.insert(state, start);
        Ok(address)
    }

    async fn finish(&self, _: &Call, back: Return) -> Answer<Result<Profile, ReturnRefused>> {
        if back
            .issuer
            .as_deref()
            .is_some_and(|issuer| issuer != ISSUER)
        {
            return Ok(Err(ReturnRefused::IssuerMismatch));
        }
        let given = self.inner().codes.remove(back.code.reveal());
        let Some((state, came)) = given else {
            return Ok(Err(ReturnRefused::InvalidCode));
        };
        let start = self.start_of(&state);
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(back.proof_key.reveal()));
        let is_tied = challenge == start.challenge && back.nonce == start.nonce;
        if !is_tied || back.callback != start.callback {
            return Ok(Err(ReturnRefused::InvalidCode));
        }
        Ok(came)
    }

    async fn sign_out(&self, _: &Call, sign_out: SignOut) -> Answer<Option<Url>> {
        let Some(identity) = sign_out.identity else {
            return Ok(None);
        };
        let mut address = Url::parse(ISSUER).expect("an address");
        address.set_path("/logout");
        address
            .query_pairs_mut()
            .append_pair("id_token_hint", identity.reveal())
            .append_pair("post_logout_redirect_uri", sign_out.return_to.as_str());
        Ok(Some(address))
    }
}

/// A person at a provider.
fn person(subject: &str, email: Option<&str>, proven: bool) -> Profile {
    Profile {
        subject: subject.to_owned(),
        email: email.map(str::to_owned),
        email_proven: proven,
        name: Some("Made Up".to_owned()),
        picture: None,
        tokens: ProviderTokens {
            access: Token::new(format!("access-of-{subject}")),
            refresh: None,
            identity: Some(Token::new(format!("signed-{subject}"))),
            scope: Some("openid".to_owned()),
            access_ends_at: None,
            refresh_ends_at: None,
        },
    }
}

struct Answered {
    status: StatusCode,
    headers: HeaderMap,
    body: Value,
}

impl Answered {
    fn location(&self) -> &str {
        let location = self.headers.get(header::LOCATION).expect("a location");
        location.to_str().expect("a text")
    }

    fn cookies(&self) -> Vec<&str> {
        let all = self.headers.get_all(header::SET_COOKIE).iter();
        all.map(|value| value.to_str().expect("a text")).collect()
    }

    /// The value of the cookie of this name the answer set.
    fn cookie(&self, name: &str) -> String {
        let prefix = format!("{name}=");
        let found = self
            .cookies()
            .into_iter()
            .find(|one| one.starts_with(&prefix));
        let found = found.expect("the cookie");
        let value = found.trim_start_matches(&prefix);
        value.split(';').next().expect("a value").to_owned()
    }

    /// The state the provider was given.
    fn state(&self) -> String {
        let url = self.body["url"].as_str().expect("an address");
        let url = Url::parse(url).expect("an address");
        let mut pairs = url.query_pairs();
        let state = pairs.find(|(name, _)| name == "state").expect("a state");
        state.1.into_owned()
    }
}

struct Server {
    _database: TestDatabase,
    host: TestHost,
    networks: AtomicU8,
    ever_id: Elsewhere,
    google: Elsewhere,
    github: Elsewhere,
    facebook: Elsewhere,
}

async fn server() -> Server {
    let database = TestDatabase::migrated(IdentityModule.migrations()).await;
    let values = [
        (
            "PINLER_AUTH_SECRET",
            "made-up-sign-in-secret-of-the-tests-00",
        ),
        ("PINLER_AUTH_EMAIL_PASSWORD", "false"),
        ("PINLER_AUTH_MAGIC_LINK", "false"),
        ("PINLER_EVER_ID_ISSUER", ISSUER),
        ("PINLER_EVER_ID_CLIENT_ID", "pinler"),
        ("PINLER_EVER_ID_CLIENT_SECRET", "made-up-client-secret"),
        ("PINLER_AUTH_GOOGLE_CLIENT_ID", "made-up-google"),
        ("PINLER_AUTH_GOOGLE_CLIENT_SECRET", "made-up-secret"),
        ("PINLER_AUTH_GITHUB_CLIENT_ID", "made-up-github"),
        ("PINLER_AUTH_GITHUB_CLIENT_SECRET", "made-up-secret"),
        ("PINLER_AUTH_FACEBOOK_CLIENT_ID", "made-up-facebook"),
        ("PINLER_AUTH_FACEBOOK_CLIENT_SECRET", "made-up-secret"),
    ];
    let values = values.map(|(name, value)| (name.to_owned(), value.to_owned()));
    let env = Env::from_source(values.into_iter().collect::<HashMap<_, _>>());
    let env = env.declared(&IdentityModule.manifest().env);
    let env = env.expect("the settings");
    let ever_id = Elsewhere::new("ever-id", AddressProof::Claim, true);
    let google = Elsewhere::new("google", AddressProof::Claim, true);
    let github = Elsewhere::new("github", AddressProof::AddressList, true);
    let facebook = Elsewhere::new("facebook", AddressProof::Never, false);
    let mut host = TestHost::new(database.app().await)
        .env(env)
        .public_url(APP.parse().expect("an address"));
    for provider in [&ever_id, &google, &github, &facebook] {
        let offered: Arc<dyn IdentityProvider> = Arc::new(provider.clone());
        host = host.offer::<dyn IdentityProvider>(offered);
    }
    Server {
        _database: database,
        host,
        networks: AtomicU8::new(1),
        ever_id,
        google,
        github,
        facebook,
    }
}

impl Server {
    async fn send(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
        cookies: &[&str],
    ) -> Answered {
        let network = self.networks.fetch_add(1, Ordering::SeqCst);
        let network = IpAddr::V4(Ipv4Addr::new(198, 18, 2, network));
        let mut request = Request::builder().method(method).uri(path);
        if !cookies.is_empty() {
            request = request.header(header::COOKIE, cookies.join("; "));
        }
        let body = match body {
            Some(body) => {
                request = request.header(header::ORIGIN, APP);
                request = request.header(header::CONTENT_TYPE, "application/json");
                Body::from(body.to_string())
            }
            None => Body::empty(),
        };
        let mut request = request.body(body).expect("a request");
        request.extensions_mut().insert(ClientAddress(network));
        let answer = self.host.send(&IdentityModule, None, request).await;
        let status = answer.status();
        let headers = answer.headers().clone();
        let bytes = to_bytes(answer.into_body(), 100_000).await.expect("a body");
        let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        Answered {
            status,
            headers,
            body,
        }
    }

    /// `POST /api/auth/sign-in/social` as the sign-in page sends it.
    async fn start(&self, provider: &str) -> Answered {
        let body = json!({
            "provider": provider,
            "callbackURL": "/projects",
            "errorCallbackURL": "/sign-in",
            "disableRedirect": true,
        });
        self.send(Method::POST, "/api/auth/sign-in/social", Some(body), &[])
            .await
    }

    /// `POST /api/auth/link-social` as the page of the settings sends it.
    async fn connect(&self, provider: &str, session: &str) -> Answered {
        let body = json!({
            "provider": provider,
            "callbackURL": "/settings",
            "errorCallbackURL": "/settings?failed=1",
            "disableRedirect": true,
        });
        let cookie = format!("pinler-id.session_token={session}");
        self.send(
            Method::POST,
            "/api/auth/link-social",
            Some(body),
            &[&cookie],
        )
        .await
    }

    /// The browser comes back with this query, and with the cookie of the attempt where it has one.
    async fn back(&self, provider: &str, query: &str, state_cookie: Option<&str>) -> Answered {
        let path = format!("/api/auth/callback/{provider}?{query}");
        let cookie = state_cookie.map(|state| format!("pinler-id.state={state}"));
        let cookies: Vec<&str> = cookie.iter().map(String::as_str).collect();
        self.send(Method::GET, &path, None, &cookies).await
    }

    /// A start and a return with this person, in the same browser.
    async fn signed_in(&self, provider: &Elsewhere, came: Profile) -> Answered {
        let started = self.start(&provider.description.id).await;
        let state = started.state();
        let code = provider.sends_back(&state, Ok(came));
        let query = format!("code={code}&state={state}");
        let id = &provider.description.id;
        self.back(id, &query, Some(&started.cookie("pinler-id.state")))
            .await
    }

    async fn methods(&self, session: &str) -> Value {
        let cookie = format!("pinler-id.session_token={session}");
        let cookies = [cookie.as_str()];
        let answer = self.send(Method::GET, "/api/auth/list-accounts", None, &cookies);
        let providers = answer.await.body;
        let providers = providers.as_array().expect("a list").iter();
        providers.map(|one| one["providerId"].clone()).collect()
    }

    fn later(&self, by: Duration) {
        self.host.clock().advance(by);
    }
}

/// The recorded cases "the start gives the address of the issuer and a cookie of the attempt", "the issuer sends a new
/// person back, an account opens", "the same return a second time" and "the same identity opens the same account".
#[tokio::test]
async fn a_new_person_comes_in_with_a_provider_and_comes_back_as_the_same_person() {
    let server = server().await;
    let started = server.start("ever-id").await;
    assert_eq!(started.status, StatusCode::OK);
    assert_eq!(started.body["redirect"], false);
    let state = started.state();
    let cookie = started.cookies();
    let expected = format!("pinler-id.state={state}; Max-Age=300; Path=/; HttpOnly; SameSite=Lax");
    assert_eq!(cookie, [expected.as_str()]);
    let start = server.ever_id.start_of(&state);
    assert_eq!(
        start.callback.as_str(),
        "http://localhost:4311/api/auth/callback/ever-id"
    );
    assert!(!start.registration);

    let came = person("ada", Some("ada@example.test"), true);
    let code = server.ever_id.sends_back(&state, Ok(came.clone()));
    let query = format!("code={code}&state={state}&iss={ISSUER}");
    let back = server.back("ever-id", &query, Some(&state)).await;
    assert_eq!(back.status, StatusCode::FOUND);
    assert_eq!(back.location(), "/projects");
    let cookies = back.cookies();
    assert_eq!(
        cookies[0],
        "pinler-id.state=; Max-Age=0; Path=/; HttpOnly; SameSite=Lax"
    );
    assert!(cookies[1].ends_with("; Max-Age=28800; Path=/; HttpOnly; SameSite=Lax"));
    let session = back.cookie("pinler-id.session_token");
    assert_eq!(server.methods(&session).await, json!(["ever-id"]));

    let again = server.back("ever-id", &query, None).await;
    let refused = "http://localhost:4311/api/auth/error?error=state_mismatch";
    assert_eq!(
        (again.status, again.location()),
        (StatusCode::FOUND, refused)
    );
    assert_eq!(again.cookies(), [] as [&str; 0]);

    let second = server.signed_in(&server.ever_id, came).await;
    assert_eq!(second.location(), "/projects");
    let second = second.cookie("pinler-id.session_token");
    assert_eq!(server.methods(&second).await, json!(["ever-id"]));
}

/// The recorded returns of `identity/providers.json` that go to the error address, each with its code.
#[tokio::test]
async fn a_return_goes_to_the_error_address_with_the_code_of_what_went_wrong() {
    let server = server().await;
    let taken = server.signed_in(
        &server.google,
        person("grace", Some("grace@example.test"), true),
    );
    assert_eq!(taken.await.location(), "/projects");
    let cases = [
        (
            "error=access_denied&error_description=The+person+pressed+Cancel.",
            None,
            "/sign-in?error=access_denied&error_description=The+person+pressed+Cancel.",
        ),
        ("", None, "/sign-in?error=no_code"),
        ("code=never-given", None, "/sign-in?error=invalid_code"),
        (
            "code={code}&iss=https%3A%2F%2Fissuer.example.test",
            Some(person("eve", Some("eve@example.test"), true)),
            "/sign-in?error=issuer_mismatch",
        ),
        (
            "code={code}",
            Some(person("una", Some("una@example.test"), false)),
            NOT_PROVEN,
        ),
        (
            "code={code}",
            Some(person("other", Some("Grace@example.test"), true)),
            "/sign-in?error=account_not_linked",
        ),
        (
            "code={code}",
            Some(person("nobody", None, true)),
            "/sign-in?error=email_not_found",
        ),
    ];
    for (query, came, expected) in cases {
        let started = server.start("ever-id").await;
        let state = started.state();
        let code = came.map(|came| server.ever_id.sends_back(&state, Ok(came)));
        let query = query.replace("{code}", code.as_deref().unwrap_or_default());
        let query = format!("{query}&state={state}");
        let back = server.back("ever-id", &query, Some(&state)).await;
        assert_eq!(back.location(), expected, "{query}");
        assert_eq!(
            back.cookies(),
            ["pinler-id.state=; Max-Age=0; Path=/; HttpOnly; SameSite=Lax"]
        );
    }
    let refused = server.signed_in(
        &server.ever_id,
        person("ida", Some("ida@example.test"), true),
    );
    let refused = refused.await;
    assert_eq!(refused.location(), "/projects");

    let page = "http://localhost:4311/api/auth/error?error=";
    let unknown = server
        .back(
            "ever-id",
            "code=x&state=UnknownStateOfThirtyTwoSignsAbcd",
            None,
        )
        .await;
    assert_eq!(unknown.location(), format!("{page}state_mismatch"));
    let none = server.back("ever-id", "code=x", None).await;
    assert_eq!(none.location(), format!("{page}state_not_found"));
    let twice = server.back("ever-id", "code=x&state=a&state=b", None).await;
    assert_eq!(twice.status, StatusCode::BAD_REQUEST);
    assert_eq!(twice.body["code"], "VALIDATION_ERROR");
    let message = "[query.state] Invalid input: expected string, received array";
    assert_eq!(twice.body["message"], message);

    let started = server.start("ever-id").await;
    let state = started.state();
    let other_browser = server
        .back("ever-id", &format!("code=x&state={state}"), None)
        .await;
    assert_eq!(other_browser.location(), "/sign-in?error=state_mismatch");
    assert_eq!(other_browser.cookies(), [] as [&str; 0]);
}

/// The recorded cases "after 5 minutes with the cookie still sent" and "the attempt has ended after 10 minutes": a return
/// after 9 minutes signs in, after 11 it does not.
#[tokio::test]
async fn an_attempt_lasts_ten_minutes() {
    let server = server().await;
    for (minutes, expected) in [(9, "/projects"), (11, "/sign-in?error=state_mismatch")] {
        let started = server.start("google").await;
        let state = started.state();
        let subject = format!("person-{minutes}");
        let address = format!("{subject}@example.test");
        let came = person(&subject, Some(&address), true);
        let code = server.google.sends_back(&state, Ok(came));
        server.later(Duration::minutes(minutes));
        let query = format!("code={code}&state={state}");
        let back = server.back("google", &query, Some(&state)).await;
        assert_eq!(back.location(), expected, "{minutes} minutes");
    }
}

/// The recorded cases of a start in `identity/surface.json` and `identity/issuer-down.json`.
#[tokio::test]
async fn a_start_is_refused_as_before() {
    let server = server().await;
    let not_found = json!({"code": "PROVIDER_NOT_FOUND", "message": "Provider not found"});
    let unknown = server.start("linkedin").await;
    assert_eq!(unknown.status, StatusCode::NOT_FOUND);
    assert_eq!(unknown.body["code"], not_found["code"]);
    assert_eq!(unknown.body["message"], not_found["message"]);
    server.github.down.store(true, Ordering::SeqCst);
    let down = server.start("github").await;
    assert_eq!(down.status, StatusCode::NOT_FOUND);
    assert_eq!(down.body["code"], not_found["code"]);

    let path = "/api/auth/sign-in/social";
    let create = json!({"provider": "ever-id", "additionalParams": {"prompt": "create"}, "callbackURL": "/projects", "disableRedirect": true});
    let created = server.send(Method::POST, path, Some(create), &[]).await;
    assert_eq!(created.status, StatusCode::OK);
    assert!(server.ever_id.start_of(&created.state()).registration);
    let invalid = [
        json!({"provider": "ever-id", "additionalParams": {"prompt": "login"}}),
        json!({"provider": "ever-id", "additionalParams": {"prompt": "create", "login_hint": "one@example.test"}}),
        json!({"provider": "ever-id", "additionalParams": ["create"]}),
        json!({"provider": "ever-id", "additionalParams": null}),
        json!({"provider": "google", "additionalParams": {"prompt": "create"}}),
    ];
    for body in invalid {
        let refused = server
            .send(Method::POST, path, Some(body.clone()), &[])
            .await;
        assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(refused.body["message"], "Invalid sign-in request.");
    }
    let elsewhere = json!({"provider": "google", "errorCallbackURL": "https://other.example.test/", "disableRedirect": true});
    let elsewhere = server.send(Method::POST, path, Some(elsewhere), &[]).await;
    assert_eq!(elsewhere.status, StatusCode::BAD_REQUEST);
    assert_eq!(
        elsewhere.body["message"],
        "Use a destination on this workspace."
    );

    let nowhere = server.back("unknown", "code=x&state=y", None).await;
    assert_eq!(nowhere.status, StatusCode::NOT_FOUND);
}

/// The recorded cases of connecting in `identity/providers.json`: the same proven address is connected, another one is
/// refused, an identity of another person is refused, and the session that began must still live at the return.
#[tokio::test]
async fn connecting_needs_the_same_address_and_a_session_that_lives() {
    let server = server().await;
    let other = server.signed_in(
        &server.github,
        person("other", Some("other@example.test"), true),
    );
    assert_eq!(other.await.location(), "/projects");
    let ada = person("ada", Some("ada@example.test"), true);
    let session = server.signed_in(&server.ever_id, ada).await;
    let session = session.cookie("pinler-id.session_token");

    let cases = [
        (
            &server.google,
            person("ada-at-google", Some("ADA@example.test"), true),
            "/settings",
        ),
        (
            &server.github,
            person("ada-at-github", Some("ada.other@example.test"), true),
            "/settings?failed=1&error=email_does_not_match",
        ),
        (
            &server.github,
            person("other", Some("ada@example.test"), true),
            "/settings?failed=1&error=account_already_linked_to_different_user",
        ),
    ];
    for (provider, came, expected) in cases {
        let started = server.connect(&provider.description.id, &session).await;
        assert_eq!(started.status, StatusCode::OK);
        let state = started.state();
        let code = provider.sends_back(&state, Ok(came));
        let query = format!("code={code}&state={state}");
        let back = server
            .back(&provider.description.id, &query, Some(&state))
            .await;
        assert_eq!(back.location(), expected);
        assert_eq!(
            back.cookies(),
            ["pinler-id.state=; Max-Age=0; Path=/; HttpOnly; SameSite=Lax"]
        );
    }
    assert_eq!(server.methods(&session).await, json!(["ever-id", "google"]));

    let anonymous = server.send(
        Method::POST,
        "/api/auth/link-social",
        Some(json!({"provider": "google"})),
        &[],
    );
    let anonymous = anonymous.await;
    assert_eq!(anonymous.status, StatusCode::UNAUTHORIZED);
    assert_eq!(
        anonymous.body["message"],
        "Sign in with your verified account."
    );

    let started = server.connect("github", &session).await;
    let state = started.state();
    let came = person("ada-later", Some("ada@example.test"), true);
    let code = server.github.sends_back(&state, Ok(came));
    let cookie = format!("pinler-id.session_token={session}");
    let cookies = [cookie.as_str()];
    let ended = server.send(
        Method::POST,
        "/api/auth/sign-out",
        Some(json!({})),
        &cookies,
    );
    assert_eq!(ended.await.status, StatusCode::OK);
    let back = server
        .back(
            "github",
            &format!("code={code}&state={state}"),
            Some(&state),
        )
        .await;
    assert_eq!(
        back.location(),
        "/settings?failed=1&error=unable_to_link_account"
    );

    let fresh = server.signed_in(
        &server.ever_id,
        person("ada", Some("ada@example.test"), true),
    );
    let fresh = fresh.await.cookie("pinler-id.session_token");
    server.later(Duration::minutes(15) + Duration::SECOND);
    let old = server.connect("github", &fresh).await;
    assert_eq!(old.status, StatusCode::FORBIDDEN);
    assert_eq!(old.body["code"], "SESSION_NOT_FRESH");
}

/// The recorded case "a new person whose address the provider does not prove", and the rule that only a connected
/// account of such a provider comes in.
#[tokio::test]
async fn a_provider_that_proves_no_address_opens_no_account() {
    let server = server().await;
    let unproven = person("fay", Some("fay@example.test"), false);
    let refused = server.signed_in(&server.facebook, unproven.clone()).await;
    assert_eq!(refused.location(), NOT_PROVEN);

    let fay = person("fay-at-ever-id", Some("fay@example.test"), true);
    let session = server.signed_in(&server.ever_id, fay).await;
    let session = session.cookie("pinler-id.session_token");
    let started = server.connect("facebook", &session).await;
    let state = started.state();
    let code = server.facebook.sends_back(&state, Ok(unproven.clone()));
    let back = server
        .back(
            "facebook",
            &format!("code={code}&state={state}"),
            Some(&state),
        )
        .await;
    assert_eq!(back.location(), "/settings");

    let welcome = server.signed_in(&server.facebook, unproven).await;
    assert_eq!(welcome.location(), "/projects");
    let stranger = person("stranger", Some("stranger@example.test"), true);
    let closed = server.signed_in(&server.facebook, stranger).await;
    assert_eq!(closed.location(), "/sign-in?error=signup_disabled");
}

/// The recorded cases "an Ever ID person signs out" and "a Google person signs out".
/// T834: with passwords off, asking for a new password and setting one answer as a sign-in with a password does, where
/// the old server said a mail was on its way and blamed the link (`identity/no-mail.json`).
#[tokio::test]
async fn with_passwords_off_a_new_password_is_refused_as_a_sign_in_is() {
    let server = server().await;
    let calls = [
        (
            "/api/auth/sign-in/email",
            json!({"email": "ana@example.test", "password": "twelve chars"}),
        ),
        (
            "/api/auth/request-password-reset",
            json!({"email": "ana@example.test", "redirectTo": "/reset-password"}),
        ),
        (
            "/api/auth/reset-password",
            json!({"token": "NoSuchToken0000000000", "newPassword": "twelve chars"}),
        ),
    ];
    for (path, body) in calls {
        let answer = server.send(Method::POST, path, Some(body), &[]).await;
        let said = (answer.status, answer.body.clone());
        let message = "Email and password is not enabled";
        let off = json!({"status": 400, "code": "EMAIL_PASSWORD_DISABLED", "message": message});
        assert_eq!(said, (StatusCode::BAD_REQUEST, off), "{path}");
    }
}

/// The recorded cases "a mail link with the method off" and "opening a mail link with the method off" of
/// `identity/no-mail.json`. The old server answered 404 without a word; the new one says what is off.
#[tokio::test]
async fn with_mail_links_off_asking_for_one_and_opening_one_say_so() {
    let server = server().await;
    let asked = Some(json!({"email": "ana@example.test", "callbackURL": "/"}));
    let asking = "/api/auth/sign-in/magic-link";
    let opening = "/api/auth/magic-link/verify?token=NoSuchToken0000000000&callbackURL=%2F";
    for (method, path, body) in [(Method::POST, asking, asked), (Method::GET, opening, None)] {
        let answer = server.send(method, path, body, &[]).await;
        let said = (answer.status, answer.body.clone());
        let message = "Signing in with a link by mail is not enabled";
        let off = json!({"status": 404, "code": "MAIL_LINK_DISABLED", "message": message});
        assert_eq!(said, (StatusCode::NOT_FOUND, off), "{path}");
    }
}

#[tokio::test]
async fn a_sign_out_ends_the_session_at_ever_id_too() {
    let server = server().await;
    let ever_id = server.signed_in(
        &server.ever_id,
        person("ada", Some("ada@example.test"), true),
    );
    let ever_id = ever_id.await.cookie("pinler-id.session_token");
    let cookie = format!("pinler-id.session_token={ever_id}");
    let body = Some(json!({"disableRedirect": true}));
    let out = server
        .send(Method::POST, "/api/auth/sign-out", body.clone(), &[&cookie])
        .await;
    let logout = "https://id.example.test/logout?id_token_hint=signed-ada&post_logout_redirect_uri=http%3A%2F%2Flocalhost%3A4311%2F";
    assert_eq!(
        out.body,
        json!({"success": true, "url": logout, "redirect": false})
    );

    let google = server.signed_in(
        &server.google,
        person("gus", Some("gus@example.test"), true),
    );
    let google = google.await.cookie("pinler-id.session_token");
    let cookie = format!("pinler-id.session_token={google}");
    let out = server
        .send(Method::POST, "/api/auth/sign-out", body, &[&cookie])
        .await;
    assert_eq!(out.body, json!({"success": true}));
}
