// SPDX-License-Identifier: Apache-2.0
//! What a person who manages the keys of their account gets. These operations stand among the sign-in addresses, which
//! the host does not check: each refusal of that surface is tested here, in its order.
#![expect(clippy::expect_used, reason = "a test stops where it fails")]

use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode, header};
use ever_pinler_core::principal::Workspace;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_db::{Db, workspaces};
use ever_pinler_identity_api::testing::{FakeIdentity, person, visitor};
use ever_pinler_identity_api::{
    Accounts, People, PersonCard, PersonKind, SECURE_PREFIX, SESSION_COOKIE, SignIn, SignInMethods,
    SignInOffer,
};
use ever_pinler_mod_workspaces::WorkspacesModule;
use ever_pinler_module_api::Module as _;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_test_utils::TEST_NOW;
use ever_pinler_vault::fingerprint;
use ever_pinler_workspaces_api::{IntegrationKeys, KeyDigest};
use serde_json::{Value, json};
use time::Duration;
use url::Url;

const APP: &str = "https://app.example.com";
const LIST: &str = "/api/auth/integration-keys";
const CREATE: &str = "/api/auth/create-integration-key";
const REVOKE: &str = "/api/auth/revoke-integration-key";
const APPROVAL: &str = "/api/auth/integration-key-approval";

const NO_ACCOUNT: &str = "Sign in with your verified account.";
const KEY_RULES: &str = "Enter a name of 1–80 characters, a read or research scope and 1–365 days.";

struct Server {
    _database: TestDatabase,
    db: Db,
    host: TestHost,
    identity: FakeIdentity,
}

/// What came back.
struct Answer {
    status: StatusCode,
    cache: Option<String>,
    referrer: Option<String>,
    body: Value,
}

/// A request as a browser sends it from a page of the app.
struct Sent<'a> {
    method: Method,
    path: &'a str,
    cookie: Option<String>,
    origin: Option<&'a str>,
    body: Option<String>,
}

impl<'a> Sent<'a> {
    fn get(path: &'a str, cookie: Option<&str>) -> Self {
        Self {
            method: Method::GET,
            path,
            cookie: cookie.map(str::to_owned),
            origin: None,
            body: None,
        }
    }

    fn post(path: &'a str, cookie: Option<&str>, body: &Value) -> Self {
        Self {
            method: Method::POST,
            path,
            cookie: cookie.map(str::to_owned),
            origin: Some(APP),
            body: Some(body.to_string()),
        }
    }

    fn sent_from(mut self, origin: Option<&'a str>) -> Self {
        self.origin = origin;
        self
    }
}

fn open_offer() -> SignInOffer {
    let methods = SignInMethods {
        magic_link: true,
        ..SignInMethods::default()
    };
    SignInOffer {
        methods,
        demo: None,
    }
}

async fn server_at(address: Option<&str>) -> Server {
    let database = TestDatabase::migrated(WorkspacesModule.migrations()).await;
    let db = database.app().await;
    let identity = FakeIdentity::new();
    identity.set_offer(open_offer());
    let people: Arc<dyn People> = Arc::new(identity.clone());
    let accounts: Arc<dyn Accounts> = Arc::new(identity.clone());
    let sign_in: Arc<dyn SignIn> = Arc::new(identity.clone());
    let host = TestHost::new(db.clone())
        .offer::<dyn People>(people)
        .offer::<dyn Accounts>(accounts)
        .offer::<dyn SignIn>(sign_in);
    let host = match address {
        Some(address) => {
            let address: Url = address.parse().expect("an address");
            identity.set_app_address(&address);
            host.public_url(address)
        }
        None => host,
    };
    Server {
        _database: database,
        db,
        host,
        identity,
    }
}

async fn server() -> Server {
    server_at(Some(APP)).await
}

impl Server {
    /// A person the sign-in knows, with their own workspace.
    async fn known(&self, card: PersonCard) -> PersonCard {
        self.add_workspace(&card.own_workspace).await;
        self.identity.add_person(card.clone());
        card
    }

    async fn add_workspace(&self, workspace: &Workspace) {
        let txn = self.db.plain_txn().await.expect("a transaction");
        let added = workspaces::add(&txn, workspace, TEST_NOW).await;
        added.expect("an answer");
        txn.commit().await.expect("what was done is kept");
    }

    /// The `Cookie` header of a browser in which the person signed in at `started`, until `ends`.
    fn browser(&self, card: &PersonCard, started: Duration, ends: Duration) -> String {
        let value = format!("session-of-{}-made-up-for-a-test", card.id.uuid());
        let (started, ends) = (TEST_NOW + started, TEST_NOW + ends);
        self.identity
            .add_browser_session(&value, card.id, started, ends);
        format!("theme=dark; {SECURE_PREFIX}{SESSION_COOKIE}={value}")
    }

    /// Signed in a minute ago, for a day.
    fn signed_in(&self, card: &PersonCard) -> String {
        self.browser(card, -Duration::MINUTE, Duration::DAY)
    }

    async fn send(&self, sent: Sent<'_>) -> Answer {
        let mut request = Request::builder().method(sent.method).uri(sent.path);
        if let Some(cookie) = sent.cookie {
            request = request.header(header::COOKIE, cookie);
        }
        if let Some(origin) = sent.origin {
            request = request.header(header::ORIGIN, origin);
        }
        let request = match sent.body {
            Some(body) => {
                let request = request.header(header::CONTENT_TYPE, "application/json");
                request.body(Body::from(body))
            }
            None => request.body(Body::empty()),
        };
        let request = request.expect("a request");
        let answer = self.host.send(&WorkspacesModule, None, request).await;
        let status = answer.status();
        let text = |name: header::HeaderName| {
            let value = answer.headers().get(name);
            value.map(|value: &header::HeaderValue| value.to_str().expect("a text").to_owned())
        };
        let (cache, referrer) = (text(header::CACHE_CONTROL), text(header::REFERRER_POLICY));
        let bytes = to_bytes(answer.into_body(), 100_000).await.expect("a body");
        let body = serde_json::from_slice(&bytes).expect("json");
        Answer {
            status,
            cache,
            referrer,
            body,
        }
    }

    async fn list(&self, cookie: &str) -> Answer {
        self.send(Sent::get(LIST, Some(cookie))).await
    }

    async fn create(&self, cookie: &str, body: &Value) -> Answer {
        self.send(Sent::post(CREATE, Some(cookie), body)).await
    }

    async fn revoke(&self, cookie: &str, id: &Value) -> Answer {
        let body = json!({ "id": id });
        self.send(Sent::post(REVOKE, Some(cookie), &body)).await
    }

    fn later(&self, minutes: i64) {
        self.host.clock().advance(Duration::minutes(minutes));
    }
}

fn names(listed: &Answer) -> Vec<&str> {
    let listed = listed.body.as_array().expect("a list");
    listed
        .iter()
        .map(|key| key["name"].as_str().expect("a name"))
        .collect()
}

#[tokio::test]
async fn a_new_key_keeps_the_old_rules() {
    let server = server().await;
    let ada = server.known(person(1)).await;
    let owner = server.signed_in(&ada);
    let input = json!({ "name": "  Works  ", "scope": "read" });
    let with = |member: &str, value: Value| {
        let mut changed = input.clone();
        changed[member] = value;
        changed
    };
    let mut invalid = vec![
        with("scope", json!("admin")),
        with("name", json!("  ")),
        with("name", json!("a".repeat(81))),
        with("name", json!("prefix\0suffix")),
    ];
    let days = [json!(null), json!(0), json!(1.25), json!(366), json!("1")];
    invalid.extend(days.into_iter().map(|days| with("expiresInDays", days)));
    for body in invalid {
        let refused = server.create(&owner, &body).await;
        assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(refused.body["message"], KEY_RULES, "{body}");
    }
    let unknown = server
        .create(&owner, &with("tenant", json!("operator")))
        .await;
    let refusal = (unknown.status, &unknown.body["message"]);
    assert_eq!(
        refusal,
        (StatusCode::BAD_REQUEST, &json!("Invalid sign-in request."))
    );
}

/// The recorded cases "41 pictures that are two units each" (refused), "40 pictures that are two units each" (made),
/// "41 letters with a separate accent each" (refused) and "40 letters with a separate accent each" (made): a name is
/// counted as the old code counted it, a picture beyond 16 bits twice.
#[tokio::test]
async fn a_name_is_counted_in_the_units_of_the_old_code() {
    let server = server().await;
    let ada = server.known(person(1)).await;
    let owner = server.signed_in(&ada);
    let named = |name: String| json!({ "name": name, "scope": "read" });
    let (picture, accented) = ("\u{1F600}", "e\u{301}");
    for one in [picture, accented] {
        let refused = server.create(&owner, &named(one.repeat(41))).await;
        let refusal = (refused.status, &refused.body["message"]);
        assert_eq!(
            refusal,
            (StatusCode::BAD_REQUEST, &json!(KEY_RULES)),
            "{one}"
        );
        let made = server.create(&owner, &named(one.repeat(40))).await;
        assert_eq!(made.status, StatusCode::CREATED, "{one}: {}", made.body);
        assert_eq!(made.body["record"]["name"], json!(one.repeat(40)));
    }
}

/// The recorded cases "no id", "an id that is no uuid", "an id that is a uuid of version 1" (each "Supply an integration
/// key identifier."), "an id in capitals revokes the key" and "an unknown id" (404). The recorded case "an id that is a
/// uuid of version 7" is the one difference: new keys have such ids, so they are taken.
#[tokio::test]
async fn a_key_is_revoked_by_its_uuid_in_either_case() {
    let server = server().await;
    let ada = server.known(person(1)).await;
    let owner = server.signed_in(&ada);
    let spare = server
        .create(&owner, &json!({ "name": "Spare", "scope": "read" }))
        .await;
    let id = spare.body["record"]["id"].as_str().expect("an id");
    let not_ids = [
        json!(null),
        json!("not-a-uuid"),
        json!("00000000-0000-1000-8000-000000000000"),
        json!("01890a5d-ac96-374b-bcce-b302099a8057"),
        json!(id.replace('-', "")),
        json!(format!("{{{id}}}")),
    ];
    for not_an_id in not_ids {
        let refused = server.revoke(&owner, &not_an_id).await;
        let refusal = (refused.status, &refused.body["message"]);
        let sentence = json!("Supply an integration key identifier.");
        assert_eq!(refusal, (StatusCode::BAD_REQUEST, &sentence), "{not_an_id}");
    }
    let unknown = [
        "00000000-0000-4000-8000-000000000000",
        "01890a5d-ac96-774b-bcce-b302099a8057",
    ];
    for unknown in unknown {
        let refused = server.revoke(&owner, &json!(unknown)).await;
        let refusal = (refused.status, &refused.body["message"]);
        let sentence = json!("Integration key not found.");
        assert_eq!(refusal, (StatusCode::NOT_FOUND, &sentence), "{unknown}");
    }
    let capitals = server.revoke(&owner, &json!(id.to_uppercase())).await;
    let done = (capitals.status, &capitals.body);
    assert_eq!(done, (StatusCode::OK, &json!({ "status": true })));
    let listed = server.list(&owner).await;
    assert!(listed.body[0]["revokedAt"].is_string(), "{}", listed.body);
}

/// The recorded case "a body that is no JSON is refused": the parser of the old server answered first, with its own
/// sentence, before the origin, the session or the rules of the body were looked at.
#[tokio::test]
async fn a_body_that_ends_too_soon_hears_the_sentence_of_the_parser() {
    let server = server().await;
    let ada = server.known(person(1)).await;
    let owner = server.signed_in(&ada);
    let broken = [
        (CREATE, r#"{"name":"#, Some(APP)),
        (CREATE, "   ", Some(APP)),
        (REVOKE, r#"{"id":"#, None),
    ];
    for (path, body, origin) in broken {
        let mut sent = Sent::post(path, Some(&owner), &json!({})).sent_from(origin);
        sent.body = Some(body.to_owned());
        let refused = server.send(sent).await;
        let refusal = (refused.status, &refused.body["message"]);
        let sentence = json!("Unexpected end of JSON input");
        assert_eq!(
            refusal,
            (StatusCode::BAD_REQUEST, &sentence),
            "{path} {body}"
        );
    }
}

/// An empty body sent as JSON was an empty object to the parser of the old server, so it broke the rules of a key and
/// of a revocation; sent as anything else it was no sign-in request.
#[tokio::test]
async fn an_empty_body_is_an_empty_object() {
    let server = server().await;
    let ada = server.known(person(1)).await;
    let owner = server.signed_in(&ada);
    let expected = [
        (CREATE, KEY_RULES),
        (REVOKE, "Supply an integration key identifier."),
    ];
    for (path, sentence) in expected {
        let mut sent = Sent::post(path, Some(&owner), &json!({}));
        sent.body = Some(String::new());
        let refused = server.send(sent).await;
        let refusal = (refused.status, &refused.body["message"]);
        assert_eq!(
            refusal,
            (StatusCode::BAD_REQUEST, &json!(sentence)),
            "{path}"
        );
    }
}

/// A new key answers as before: its text once, and a record of six fields. Gives back the text.
fn shown_once(first: &Answer) -> &str {
    assert_eq!(first.status, StatusCode::CREATED, "{}", first.body);
    let headers = (first.cache.as_deref(), first.referrer.as_deref());
    assert_eq!(headers, (Some("no-store"), Some("no-referrer")));
    let members: Vec<&String> = first.body.as_object().expect("an object").keys().collect();
    assert_eq!(members, ["key", "record"]);
    let record = &first.body["record"];
    let mut fields: Vec<&String> = record.as_object().expect("an object").keys().collect();
    fields.sort();
    let old_fields = ["createdAt", "expiresAt", "id", "name", "revokedAt", "scope"];
    assert_eq!(fields, old_fields);
    let key = first.body["key"].as_str().expect("the key");
    let random = key.strip_prefix("pnl_").expect("the mark of a key");
    let fits = |one: u8| one.is_ascii_alphanumeric() || b"-_".contains(&one);
    assert!(random.len() == 43 && random.bytes().all(fits), "{key}");
    key
}

#[tokio::test]
async fn a_verified_account_makes_lists_and_revokes_its_keys() {
    let server = server().await;
    let ada = server.known(person(1)).await;
    let ben = server.known(person(2)).await;
    let (owner, other) = (server.signed_in(&ada), server.signed_in(&ben));

    let first = server
        .create(&owner, &json!({ "name": "  Works  ", "scope": "read" }))
        .await;
    let key = shown_once(&first);
    let record = &first.body["record"];
    assert_eq!(
        (&record["name"], &record["scope"]),
        (&json!("Works"), &json!("read"))
    );
    assert_eq!(record["revokedAt"], Value::Null);
    // Written as in the recorded case "a read key for 90 days, its name trimmed" (G25, integration-keys.json).
    let times = (&record["createdAt"], &record["expiresAt"]);
    let expected = (
        &json!("2026-03-02T09:00:00.000Z"),
        &json!("2026-05-31T09:00:00.000Z"),
    );
    assert_eq!(times, expected);
    let keys = server
        .host
        .service::<dyn IntegrationKeys>(&WorkspacesModule);
    let call = server
        .host
        .context(&WorkspacesModule)
        .call(&ada.own_workspace);
    let found = keys.find(&call, KeyDigest(fingerprint(key))).await;
    let found = found
        .expect("an answer")
        .expect("its digest leads to the key");
    let expected = (ada.id, ada.own_workspace.id);
    assert_eq!((found.person, found.workspace), expected);

    let listed = server.list(&owner).await;
    let answer = (listed.status, listed.cache.as_deref());
    assert_eq!(answer, (StatusCode::OK, Some("no-store")));
    assert_eq!(listed.body, json!([record]));
    assert_eq!(server.list(&other).await.body, json!([]));
    let theirs = server.revoke(&other, &record["id"]).await;
    let refusal = (theirs.status, &theirs.body["message"]);
    let expected = (StatusCode::NOT_FOUND, &json!("Integration key not found."));
    assert_eq!(refusal, expected);

    server.later(1);
    let research = json!({ "name": "Research client", "scope": "research", "expiresInDays": 1 });
    let second = server.create(&owner, &research).await;
    shown_once(&second);
    let times = (
        &second.body["record"]["createdAt"],
        &second.body["record"]["expiresAt"],
    );
    let expected = (
        &json!("2026-03-02T09:01:00.000Z"),
        &json!("2026-03-03T09:01:00.000Z"),
    );
    assert_eq!(times, expected);
    let listed = server.list(&owner).await;
    let newest_first = names(&listed);
    assert_eq!(newest_first, ["Research client", "Works"]);

    for _ in 0..2 {
        let revoked = server.revoke(&owner, &record["id"]).await;
        let answer = (revoked.status, revoked.body.clone());
        assert_eq!(answer, (StatusCode::OK, json!({ "status": true })));
        server.later(1);
    }
    let after = server.list(&owner).await;
    let first_time = &after.body[1]["revokedAt"];
    assert_eq!(
        first_time, "2026-03-02T09:01:00.000Z",
        "the first revocation stays"
    );
}

#[tokio::test]
async fn making_or_revoking_a_key_wants_a_recent_sign_in() {
    let server = server().await;
    let ada = server.known(person(1)).await;
    let owner = server.signed_in(&ada);
    let input = json!({ "name": "Works", "scope": "read" });
    let made = server.create(&owner, &input).await;
    let id = made.body["record"]["id"].clone();
    server.later(15);
    assert_eq!(server.list(&owner).await.status, StatusCode::OK);
    let not_fresh = [
        server.create(&owner, &input).await,
        server.revoke(&owner, &id).await,
    ];
    for refused in not_fresh {
        assert_eq!(refused.status, StatusCode::FORBIDDEN);
        assert_eq!(refused.body["code"], "SESSION_NOT_FRESH");
        let sentence = "Sign in again to change your account settings.";
        assert_eq!(refused.body["message"], sentence);
    }
}

#[tokio::test]
async fn no_session_is_refused() {
    let server = server().await;
    let guest = server.known(visitor(1)).await;
    let unproven = PersonCard {
        kind: PersonKind::Account {
            email_proven: false,
        },
        ..person(2)
    };
    let unproven = server.known(unproven).await;
    let ada = server.known(person(3)).await;
    let cookie = server.signed_in(&ada);
    let made = server
        .create(&cookie, &json!({ "name": "Works", "scope": "read" }))
        .await;
    let id = made.body["record"]["id"].clone();
    let key = made.body["key"].as_str().expect("the key").to_owned();

    let ended = server.browser(&ada, -Duration::MINUTE, -Duration::SECOND);
    let bea = server.known(person(4)).await;
    let plain_name = format!("{SECURE_PREFIX}{SESSION_COOKIE}=");
    let without_encryption = server
        .signed_in(&bea)
        .replace(&plain_name, &format!("{SESSION_COOKIE}="));
    let browsers = [
        None,
        Some(server.signed_in(&guest)),
        Some(server.signed_in(&unproven)),
        Some(ended),
        Some(format!(
            "{SECURE_PREFIX}{SESSION_COOKIE}=nobody-has-this-made-up-session-value"
        )),
        Some(without_encryption),
    ];
    let input = json!({ "name": "Works", "scope": "read" });
    for cookie in browsers {
        let cookie = cookie.as_deref();
        let sent = [
            Sent::get(LIST, cookie),
            Sent::post(CREATE, cookie, &input),
            Sent::post(REVOKE, cookie, &json!({ "id": id })),
        ];
        for one in sent {
            let refused = server.send(one).await;
            assert_eq!(refused.status, StatusCode::UNAUTHORIZED, "{cookie:?}");
            assert_eq!(refused.body["message"], NO_ACCOUNT);
        }
    }

    let request = Request::builder()
        .uri(LIST)
        .header(header::AUTHORIZATION, format!("Bearer {key}"));
    let answer = server.host.send(
        &WorkspacesModule,
        None,
        request.body(Body::empty()).expect("a request"),
    );
    assert_eq!(
        answer.await.status(),
        StatusCode::UNAUTHORIZED,
        "a key does not manage keys"
    );
}

#[tokio::test]
async fn a_page_of_another_site_is_refused_before_the_rest() {
    let server = server().await;
    let ada = server.known(person(1)).await;
    let owner = server.signed_in(&ada);
    let input = json!({ "name": "Works", "scope": "read" });
    let broken = json!({ "tenant": "operator" });
    let elsewhere = [
        Some("https://other.example.com"),
        None,
        Some("http://app.example.com"),
    ];
    for origin in elsewhere {
        for (path, body) in [(CREATE, &input), (REVOKE, &broken)] {
            let refused = server
                .send(Sent::post(path, None, body).sent_from(origin))
                .await;
            assert_eq!(refused.status, StatusCode::FORBIDDEN, "{origin:?} {path}");
            assert_eq!(refused.body["code"], "foreign_origin");
            assert_eq!(refused.body["message"], "Invalid sign-in origin.");
        }
    }
    let read = server
        .send(Sent::get(LIST, Some(owner.as_str())).sent_from(Some("https://other.example.com")));
    assert_eq!(
        read.await.status,
        StatusCode::OK,
        "only a change has to come from the app"
    );
}

#[tokio::test]
async fn the_body_is_read_before_the_session_and_its_rules_after() {
    let server = server().await;
    let unknown = server.send(Sent::post(CREATE, None, &json!({ "tenant": "operator" })));
    let unknown = unknown.await;
    assert_eq!(
        (unknown.status, &unknown.body["message"]),
        (StatusCode::BAD_REQUEST, &json!("Invalid sign-in request."))
    );
    let bodies = [
        json!([]),
        json!("text"),
        json!({ "name": "a".repeat(16_400), "scope": "read" }),
    ];
    for body in bodies {
        let refused = server.send(Sent::post(CREATE, None, &body)).await;
        assert_eq!(refused.status, StatusCode::BAD_REQUEST);
    }
    let mut not_json = Sent::post(REVOKE, None, &json!({}));
    not_json.body = Some("id=1".to_owned());
    let refused = server.send(not_json).await;
    assert_eq!(refused.status, StatusCode::BAD_REQUEST);

    let rules = server
        .send(Sent::post(CREATE, None, &json!({ "scope": "admin" })))
        .await;
    assert_eq!(
        (rules.status, &rules.body["message"]),
        (StatusCode::UNAUTHORIZED, &json!(NO_ACCOUNT))
    );
    let rules = server
        .send(Sent::post(REVOKE, None, &json!({ "id": "1" })))
        .await;
    assert_eq!(
        rules.status,
        StatusCode::UNAUTHORIZED,
        "the rules of the body wait for the session"
    );
    let ada = server.known(person(1)).await;
    let id = server.revoke(&server.signed_in(&ada), &json!("1")).await;
    let refusal = (id.status, &id.body["message"]);
    assert_eq!(
        refusal,
        (
            StatusCode::BAD_REQUEST,
            &json!("Supply an integration key identifier.")
        )
    );
}

#[tokio::test]
async fn while_sign_in_is_off_accounts_do_not_exist() {
    let closed = server().await;
    closed.identity.set_offer(SignInOffer::default());
    let nowhere = server_at(None).await;
    for server in [&closed, &nowhere] {
        let ada = server.known(person(1)).await;
        let owner = server.signed_in(&ada);
        let sent = [
            Sent::get(LIST, Some(owner.as_str())),
            Sent::post(CREATE, Some(owner.as_str()), &json!({}))
                .sent_from(Some("https://other.example.com")),
            Sent::post(REVOKE, None, &json!({ "tenant": "operator" })),
        ];
        for one in sent {
            let refused = server.send(one).await;
            let refusal = (refused.status, &refused.body["message"]);
            assert_eq!(
                refusal,
                (
                    StatusCode::NOT_FOUND,
                    &json!("Account sign-in is unavailable.")
                )
            );
        }
    }
}

#[tokio::test]
async fn an_owner_lets_a_key_approve_and_takes_it_back() {
    let server = server().await;
    let ada = server.known(person(1)).await;
    let owner = server.signed_in(&ada);
    let input = json!({ "name": "Works", "scope": "research" });
    let made = server.create(&owner, &input).await;
    let record = &made.body["record"];
    assert!(record.get("mayApprove").is_none(), "{record}");
    let set = async |body: Value| server.send(Sent::post(APPROVAL, Some(&owner), &body)).await;

    let given = set(json!({ "id": record["id"], "mayApprove": true })).await;
    let mut expected = record.clone();
    expected["mayApprove"] = json!(true);
    assert_eq!((given.status, &given.body), (StatusCode::OK, &expected));
    assert_eq!(given.cache.as_deref(), Some("no-store"));
    assert_eq!(server.list(&owner).await.body, json!([expected]));
    let taken_back = set(json!({ "id": record["id"], "mayApprove": false })).await;
    assert_eq!(
        (taken_back.status, &taken_back.body),
        (StatusCode::OK, record)
    );

    let silent = set(json!({ "id": record["id"] })).await;
    let refusal = (silent.status, &silent.body["message"]);
    let sentence = json!("Say whether this key may approve: true or false.");
    assert_eq!(refusal, (StatusCode::BAD_REQUEST, &sentence));
    let nobody = set(json!({ "id": "7", "mayApprove": true })).await;
    assert_eq!(
        nobody.body["message"],
        "Supply an integration key identifier."
    );
    server.later(20);
    let old_session = set(json!({ "id": record["id"], "mayApprove": true })).await;
    assert_eq!(
        old_session.status,
        StatusCode::FORBIDDEN,
        "{}",
        old_session.body
    );
}
