// SPDX-License-Identifier: Apache-2.0
//! A workspace opened in a browser with a key: whoever signs out ends it for every copy of the cookie, and while nobody
//! can say whether it ended, the cookie opens nothing.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use axum::http::Request;
use axum::http::request::Parts;
use ever_pinler_auth::native::{
    KeyBook, Keys, LinkBook, NativeParts, NativeSignIn, SessionCheck, WorkspaceChoice,
};
use ever_pinler_auth::settings::{AuthSettings, Installation, WebSessionKey};
use ever_pinler_auth::{CredentialProvider as _, KeySessionSeal};
use ever_pinler_core::access::CredentialNeed;
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_core::id::{KeyId, PersonId, WorkspaceId};
use ever_pinler_core::name::WorkspaceName;
use ever_pinler_core::principal::{Caller, Principal, Workspace, WorkspaceKind};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::secret::Secret;
use ever_pinler_http::{AppAddress, FromBrowser};
use ever_pinler_identity_api::testing::{FakeIdentity, person};
use ever_pinler_identity_api::{EndedKeySession, People, Session, SessionDigest, Sessions};
use ever_pinler_test_utils::{CountedIds, TEST_NOW, test_clock};
use ever_pinler_workspaces_api::testing::FakeWorkspaces;
use ever_pinler_workspaces_api::{IntegrationKey, KeyDigest, KeyScope};
use sha2::{Digest as _, Sha256};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

const OPERATOR_KEY: &str = "acme-operator-key-made-up-for-tests-000";
const PAGE: &str = "https://pinler.example.test";

/// The module that remembers ended key sessions, and whether it answers.
struct Store {
    identity: FakeIdentity,
    is_closed: AtomicBool,
}

impl Store {
    fn answering(&self) -> Answer<()> {
        if self.is_closed.load(Ordering::SeqCst) {
            let why = "the store of the test does not answer";
            return Err(CallError::retry("unavailable", why));
        }
        Ok(())
    }
}

#[async_trait]
impl Sessions for Store {
    async fn find(&self, call: &Call, digest: SessionDigest) -> Answer<Option<Session>> {
        self.answering()?;
        Sessions::find(&self.identity, call, digest).await
    }

    async fn end_key_session(&self, call: &Call, ended: EndedKeySession) -> Answer<Nothing> {
        self.answering()?;
        self.identity.end_key_session(call, ended).await
    }

    async fn key_session_has_ended(&self, call: &Call, digest: SessionDigest) -> Answer<bool> {
        self.answering()?;
        self.identity.key_session_has_ended(call, digest).await
    }
}

struct World {
    store: Arc<Store>,
    keys: FakeWorkspaces,
    seal: Arc<KeySessionSeal>,
    provider: NativeSignIn,
}

fn world() -> World {
    let store = Arc::new(Store {
        identity: FakeIdentity::new(),
        is_closed: AtomicBool::new(false),
    });
    let people: Arc<dyn People> = Arc::new(store.identity.clone());
    let keys = FakeWorkspaces::new(Arc::clone(&people));
    let source: HashMap<String, String> = HashMap::from([(
        "PINLER_API_KEYS".to_owned(),
        format!(r#"{{"acme":"{OPERATOR_KEY}"}}"#),
    )]);
    let settings = AuthSettings::read(&source, Installation::Hosted).expect("it starts");
    let acme = Workspace {
        id: WorkspaceId(Uuid::from_u128(1)),
        name: WorkspaceName::from_static("acme"),
        kind: WorkspaceKind::Operator,
    };
    let book = KeyBook::of(&settings, &[acme]).expect("every workspace was made");
    let seal = Arc::new(KeySessionSeal::new(&WebSessionKey::Random).expect("a seal"));
    let provider = NativeSignIn::new(NativeParts {
        keys: Keys::new(book, Arc::new(keys.clone()), people),
        sessions: SessionCheck::new(&settings, store.clone()),
        workspaces: WorkspaceChoice::new(Arc::new(keys.clone())),
        links: LinkBook::default(),
        seal: seal.clone(),
        clock: Arc::new(test_clock()),
        ids: Arc::new(CountedIds::default()),
    });
    World {
        store,
        keys,
        seal,
        provider,
    }
}

impl World {
    /// The cookie of a browser in which somebody pasted this key.
    fn pasted(&self, key: &str) -> String {
        let sealed = self.seal.seal(&Secret::new(key), TEST_NOW);
        format!("pinler_session={}", sealed.expect("a key session"))
    }

    /// Who a page that sends these cookies works for.
    async fn opens(&self, cookies: &str) -> Result<Option<Principal>, Problem> {
        let need = CredentialNeed::Required;
        self.provider.resolve(&from_a_page(cookies), &need).await
    }

    async fn lets_in(&self, cookies: &str) -> bool {
        self.opens(cookies).await.expect("an answer").is_some()
    }

    async fn signs_out(&self, cookies: &str) -> Result<(), Problem> {
        self.provider.end_key_session(&from_a_page(cookies)).await
    }

    /// A key a person made for a program, by its value.
    fn add_key(&self, value: &str, revoked_at: Option<OffsetDateTime>) {
        let ada = person(1);
        let key = IntegrationKey {
            id: KeyId(Uuid::from_u128(9)),
            person: ada.id,
            workspace: ada.own_workspace.id,
            scope: KeyScope::Research,
            ends_at: TEST_NOW + Duration::DAY,
            revoked_at,
            may_approve: None::<PersonId>,
        };
        self.store.identity.add_person(ada);
        self.keys
            .add_key(KeyDigest(Sha256::digest(value).into()), key);
    }
}

fn from_a_page(cookies: &str) -> Parts {
    let request = Request::get("/v1/projects")
        .header("cookie", cookies)
        .header("origin", PAGE);
    let (mut parts, ()) = request.body(()).expect("a request").into_parts();
    let address = AppAddress(Some(PAGE.parse().expect("an address")));
    FromBrowser::mark(&mut parts, &address);
    parts
}

#[tokio::test]
async fn a_kept_copy_of_the_cookie_opens_nothing_after_the_sign_out() {
    let world = world();
    let [here, elsewhere] = [(); 2].map(|()| world.pasted(OPERATOR_KEY));
    let copy = here.clone();
    for cookies in [&here, &copy, &elsewhere] {
        let found = world.opens(cookies).await.expect("an answer");
        let found = found.expect("the key opens its workspace");
        assert_eq!(found.caller, Caller::OperatorKey);
    }
    for _ in 0..2 {
        world.signs_out(&here).await.expect("signed out");
        assert!(!world.lets_in(&here).await);
        assert!(!world.lets_in(&copy).await);
    }
    assert!(
        world.lets_in(&elsewhere).await,
        "another browser with the same key stays"
    );
}

/// The browser may hold the session of an account beside it, which wins wherever a cookie is read.
#[tokio::test]
async fn a_key_session_beside_the_one_of_an_account_ends_too() {
    let world = world();
    let pasted = world.pasted(OPERATOR_KEY);
    let both = format!("pinler-id.session_token=a-session; {pasted}");
    world.signs_out(&both).await.expect("signed out");
    assert!(!world.lets_in(&pasted).await);
}

#[tokio::test]
async fn while_nobody_knows_whether_it_ended_the_cookie_opens_nothing() {
    let world = world();
    let pasted = world.pasted(OPERATOR_KEY);
    world.store.is_closed.store(true, Ordering::SeqCst);
    let refused = world.opens(&pasted).await.expect_err("nobody is let in");
    let told = (refused.status, refused.code.as_ref());
    assert_eq!(told, (503, "sign_in_unavailable"));
    let kept = world.signs_out(&pasted).await.expect_err("it did not end");
    assert_eq!(
        (kept.status, kept.code.as_ref()),
        (503, "sign_in_unavailable")
    );

    world.store.is_closed.store(false, Ordering::SeqCst);
    assert!(world.lets_in(&pasted).await);
}

#[tokio::test]
async fn a_browser_without_a_key_session_has_nothing_to_end() {
    let world = world();
    world.store.is_closed.store(true, Ordering::SeqCst);
    for cookies in ["pinler_session=made-up", "pinler-id.session_token=a", "a=b"] {
        let ended = world.signs_out(cookies).await;
        assert_eq!(ended, Ok(()), "{cookies}");
    }
}

#[tokio::test]
async fn a_revoked_key_ends_every_browser_it_was_pasted_in() {
    let world = world();
    let value = format!("pnl_{}", "k".repeat(43));
    world.add_key(&value, None);
    let browsers = [(); 2].map(|()| world.pasted(&value));
    for cookies in &browsers {
        assert!(world.lets_in(cookies).await);
    }
    world.add_key(&value, Some(TEST_NOW));
    for cookies in &browsers {
        let refused = world.opens(cookies).await.expect_err("the key is gone");
        assert_eq!(refused.status, 401);
    }
}
