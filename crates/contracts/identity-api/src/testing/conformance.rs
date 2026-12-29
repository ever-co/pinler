// SPDX-License-Identifier: Apache-2.0
//! What every implementation of this contract holds to. The module and the fake run the same suite:
//!
//! ```ignore
//! #[tokio::test]
//! async fn visitors_get_their_places() {
//!     conformance::visitors(&ModuleBench::new().await).await;
//! }
//! ```
//!
//! Each function wants a bench of its own, where nobody is known yet.

use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call, Nothing};
use ever_pinler_core::id::PersonId;
use ever_pinler_core::principal::{Workspace, WorkspaceKind};
use ever_pinler_core::problem::Problem;
use ever_pinler_test_utils::{
    CountedIds, TEST_NOW, Transactions, call_in, join_all, two_workspaces,
};
use time::{Duration, OffsetDateTime};
use url::Url;

use super::{person, person_bound_to, visitor};
use crate::{
    Accounts, BrowserCookies, DemoOffer, DemoRoleOffer, EndedKeySession, MAX_IDS, People,
    PersonCard, PersonKind, RunPlace, SECURE_PREFIX, SESSION_COOKIE, SessionDigest, Sessions,
    SignIn, SignInMethods, SignInOffer, Visitors, no_verified_account, sign_in_is_off,
};

/// What a suite needs of the thing it tests: its services, and a way to fill it.
#[async_trait]
pub trait Bench: Transactions {
    /// The service under test.
    fn sessions(&self) -> Arc<dyn Sessions>;

    /// The service under test.
    fn people(&self) -> Arc<dyn People>;

    /// The service under test.
    fn visitors(&self) -> Arc<dyn Visitors>;

    /// The service under test, in an installation whose operator set it up for this offer. The roles of its demo are its
    /// own.
    fn sign_in(&self, offer: &SignInOffer) -> Arc<dyn SignIn>;

    /// The service under test, in an installation whose operator opened these ways in.
    fn accounts(&self, offer: &SignInOffer, app: &Url) -> Arc<dyn Accounts>;

    /// Stores a person with exactly this card, and the workspace that belongs to them where it is not there yet. A
    /// visitor has started nothing.
    async fn add_person(&self, person: &PersonCard);

    /// Signs a person in that is already stored.
    async fn add_session(
        &self,
        digest: SessionDigest,
        person: PersonId,
        started_at: OffsetDateTime,
        ends_at: OffsetDateTime,
    );

    /// Signs a person in that is already stored, with a browser whose session cookie then carries `value`.
    async fn add_browser_session(
        &self,
        value: &str,
        person: PersonId,
        started_at: OffsetDateTime,
        ends_at: OffsetDateTime,
    );

    /// Signs out the browser whose session cookie carries `value`.
    async fn sign_out_browser(&self, value: &str);
}

/// A call that is not for one workspace: who signs in is not known before the answer.
fn call() -> Call {
    let [acme, _] = two_workspaces();
    Call {
        workspace: None,
        ..call_in(&acme)
    }
}

/// A session is found by its digest, with the person as they are now.
pub async fn sessions(bench: &impl Bench) {
    let sessions = bench.sessions();
    let (ada, guest) = (person(1), visitor(1));
    bench.add_person(&ada).await;
    bench.add_person(&guest).await;
    let (start, end) = (TEST_NOW - Duration::HOUR, TEST_NOW + Duration::DAY);
    let digest = |first: u8| SessionDigest([first; 32]);
    bench.add_session(digest(1), ada.id, start, end).await;
    bench.add_session(digest(2), guest.id, TEST_NOW, end).await;
    bench.add_session(digest(3), ada.id, start, TEST_NOW).await;
    let before = TEST_NOW - Duration::SECOND;
    bench.add_session(digest(5), ada.id, start, before).await;

    let find = async |one| sessions.find(&call(), one).await.expect("an answer");
    let found = find(digest(1)).await.expect("the session of a person");
    assert_eq!(found.person, ada);
    assert_eq!((found.started_at, found.ends_at), (start, end));
    assert!(found.is_open(TEST_NOW));
    let found = find(digest(2)).await.expect("the session of a visitor");
    assert_eq!(found.person, guest, "a visitor has a workspace and an end");

    let is_open = async |one| {
        let session = find(one).await;
        session.is_some_and(|session| session.is_open(TEST_NOW))
    };
    assert!(is_open(digest(3)).await, "a session holds at its end");
    assert!(!is_open(digest(5)).await, "and not a moment later");
    assert_eq!(find(digest(4)).await, None, "nobody has this digest");
}

/// A key session that somebody signed out of is known as ended, and no other one is.
pub async fn key_sessions(bench: &impl Bench) {
    let sessions = bench.sessions();
    let digest = |first: u8| SessionDigest([first; 32]);
    let has_ended = async |one| {
        let answer = sessions.key_session_has_ended(&call(), one).await;
        answer.expect("an answer")
    };
    assert!(!has_ended(digest(1)).await, "nobody signed out of it");
    let ended = EndedKeySession {
        digest: digest(1),
        ends_at: TEST_NOW + Duration::hours(8),
    };
    for _ in 0..2 {
        let answer = sessions.end_key_session(&call(), ended.clone()).await;
        answer.expect("ending it twice changes nothing");
        assert!(has_ended(digest(1)).await);
    }
    assert!(!has_ended(digest(2)).await, "another browser stays");
}

/// People are found by their ids and by the workspaces that belong to them.
pub async fn people(bench: &impl Bench) {
    let people = bench.people();
    let [acme, birch] = two_workspaces();
    let (ada, guest) = (person(1), visitor(1));
    let unproven = PersonCard {
        kind: PersonKind::Account {
            email_proven: false,
        },
        ..person(2)
    };
    let bound = [person_bound_to(3, &acme), person_bound_to(4, &acme)];
    for one in [&guest, &bound[1], &ada, &unproven, &bound[0]] {
        bench.add_person(one).await;
    }

    let find = async |ids| people.find(&call(), ids).await.expect("an answer");
    let nobody = PersonId(CountedIds::nth(7));
    let asked = vec![guest.id, nobody, unproven.id, guest.id, ada.id];
    let found = find(asked).await;
    assert_eq!(found, [guest.clone(), unproven.clone(), ada.clone()]);
    let proven: Vec<bool> = found.iter().map(PersonCard::is_proven).collect();
    assert_eq!(proven, [false, false, true]);
    assert_eq!(found[0].email, None, "a visitor has no address");
    assert_eq!(find(Vec::new()).await, []);

    let owners = async |ids| people.owners_of(&call(), ids).await.expect("an answer");
    let personal = ada.own_workspace.id;
    let found = owners(vec![personal, birch.id, acme.id, personal]).await;
    let found: Vec<_> = found.into_iter().map(|o| (o.workspace, o.person)).collect();
    let [first, second] = bound;
    let expected = [(personal, ada), (acme.id, first), (acme.id, second)];
    assert_eq!(found, expected, "nobody owns the other workspace");

    let full = find(vec![nobody; MAX_IDS]).await;
    assert_eq!(full, []);
    let too_many = people.find(&call(), vec![nobody; MAX_IDS + 1]).await;
    assert_eq!(too_many.expect_err("refused").code, "too_many");
    let too_many = vec![acme.id; MAX_IDS + 1];
    let too_many = people.owners_of(&call(), too_many).await;
    assert_eq!(too_many.expect_err("refused").code, "too_many");
}

/// What a visitor may start is counted together with what is stored, and nobody else is counted.
pub async fn visitors(bench: &impl Bench) {
    let (first, second) = (visitor(1), visitor(2));
    bench.add_person(&first).await;
    bench.add_person(&second).await;
    a_visitor_has_three_projects(bench, &first.own_workspace).await;
    a_visitor_has_ten_runs(bench, &first.own_workspace).await;
    together_visitors_get_no_more(bench, &second.own_workspace).await;

    let stranger = visitor(3).own_workspace;
    let refused = project(bench, &stranger, End::Keep).await;
    refused.expect_err("an unknown visitor has no place");

    let [acme, _] = two_workspaces();
    let others = [
        WorkspaceKind::Operator,
        WorkspaceKind::Personal,
        WorkspaceKind::Team,
        WorkspaceKind::Demo,
    ];
    for kind in others {
        let workspace = Workspace {
            kind,
            ..acme.clone()
        };
        for _ in 0..11 {
            let place = project(bench, &workspace, End::Keep).await;
            place.expect("only visitors are limited");
            let place = run(bench, &workspace, 500, End::Keep).await;
            place.expect("only visitors are limited");
        }
    }

    let transaction = bench.begin(acme.id).await;
    let nowhere = bench.visitors();
    let nowhere = nowhere
        .take_project(&call(), &transaction, Nothing {})
        .await;
    assert_eq!(nowhere.expect_err("whose place?").code, "no_workspace");
}

async fn a_visitor_has_three_projects(bench: &impl Bench, workspace: &Workspace) {
    project(bench, workspace, End::Keep).await.expect("one");
    for _ in 0..4 {
        let place = project(bench, workspace, End::Undo).await;
        place.expect("what was not stored costs nothing");
    }
    project(bench, workspace, End::Keep).await.expect("two");
    project(bench, workspace, End::Keep).await.expect("three");
    let refused = project(bench, workspace, End::Keep).await;
    let refused = refused.expect_err("the fourth");
    assert_account_required(&refused, "Sign up to create more than 3 projects.");
}

async fn a_visitor_has_ten_runs(bench: &impl Bench, workspace: &Workspace) {
    let refused = run(bench, workspace, 11, End::Keep).await;
    let refused = refused.expect_err("eleven pages");
    assert_account_required(&refused, "Sign up to audit more than 10 pages.");
    for count in 0..10 {
        let place = run(bench, workspace, count + 1, End::Keep).await;
        place.expect("a refused audit took no place");
    }
    let refused = run(bench, workspace, 0, End::Keep).await;
    let refused = refused.expect_err("the eleventh");
    let sentence = "Sign up to start more than 10 research runs.";
    assert_account_required(&refused, sentence);
    let refused = run(bench, workspace, 11, End::Keep).await;
    let refused = refused.expect_err("the pages are looked at first");
    assert_account_required(&refused, "Sign up to audit more than 10 pages.");
}

async fn together_visitors_get_no_more(bench: &impl Bench, workspace: &Workspace) {
    let asked = (0..6).map(|_| project(bench, workspace, End::Keep));
    let places = join_all(asked).await;
    let taken = places.iter().filter(|place| place.is_ok()).count();
    assert_eq!(taken, 3, "asking at the same moment does not help");
}

/// What the caller does after it has asked for a place.
#[derive(Clone, Copy)]
enum End {
    Keep,
    Undo,
}

async fn project(bench: &impl Bench, workspace: &Workspace, end: End) -> Result<Nothing, Problem> {
    let visitors = bench.visitors();
    let transaction = bench.begin(workspace.id).await;
    let call = call_in(workspace);
    let place = visitors.take_project(&call, &transaction, Nothing {}).await;
    settle(bench, transaction, end, place).await
}

async fn run(
    bench: &impl Bench,
    workspace: &Workspace,
    audit_pages: u32,
    end: End,
) -> Result<Nothing, Problem> {
    let visitors = bench.visitors();
    let transaction = bench.begin(workspace.id).await;
    let asked = RunPlace { audit_pages };
    let call = call_in(workspace);
    let place = visitors.take_run(&call, &transaction, asked).await;
    settle(bench, transaction, end, place).await
}

async fn settle<B: Bench>(
    bench: &B,
    transaction: B::Transaction,
    end: End,
    place: Answer<Result<Nothing, Problem>>,
) -> Result<Nothing, Problem> {
    match end {
        End::Keep => bench.keep(transaction).await,
        End::Undo => bench.undo(transaction).await,
    }
    place.expect("an answer")
}

fn assert_account_required(refused: &Problem, sentence: &str) {
    assert_eq!(
        (refused.status, refused.code.as_ref()),
        (403, "ACCOUNT_REQUIRED")
    );
    assert_eq!(refused.message, sentence);
}

/// The ways into the installation are those the operator switched on. Which roles a demo has is not for the operator to
/// say, so any will do.
pub async fn sign_in(bench: &impl Bench) {
    let closed = SignInOffer::default();
    let role = DemoRoleOffer {
        id: "founder".to_owned(),
        label: "Founder".to_owned(),
        description: "One site".to_owned(),
    };
    let open = SignInOffer {
        methods: SignInMethods {
            ever_id: true,
            email_password: true,
            magic_link: true,
            social: vec!["google".to_owned(), "github".to_owned()],
        },
        demo: Some(DemoOffer {
            reset_hours: 24,
            roles: vec![role],
            sign_up_url: "https://app.example.com/account/sign-in?mode=signup".to_owned(),
        }),
    };
    for offer in [closed, open] {
        let answer = bench.sign_in(&offer).offer(&call(), Nothing {}).await;
        let answer = answer.expect("an answer");
        assert_eq!(answer.methods, offer.methods);
        let terms = |demo: &DemoOffer| (demo.reset_hours, demo.sign_up_url.clone());
        assert_eq!(
            answer.demo.as_ref().map(terms),
            offer.demo.as_ref().map(terms)
        );
        let roles: Vec<_> = answer
            .demo
            .into_iter()
            .flat_map(|demo| demo.roles)
            .collect();
        assert_eq!(roles.is_empty(), offer.demo.is_none());
        let is_drawn = |role: &DemoRoleOffer| {
            [&role.id, &role.label, &role.description].map(|text| !text.is_empty()) == [true; 3]
        };
        assert!(roles.iter().all(is_drawn), "{roles:?}");
    }
}

/// A browser is signed in to an account when its session cookie leads to a person with a proven address, and only
/// while some way to sign in is open. Over https only the cookie with the `__Secure-` name counts, as in the old product.
pub async fn accounts(bench: &impl Bench) {
    let (ada, guest) = (person(1), visitor(1));
    let unproven = PersonCard {
        kind: PersonKind::Account {
            email_proven: false,
        },
        ..person(2)
    };
    let (start, end) = (TEST_NOW - Duration::HOUR, TEST_NOW + Duration::DAY);
    let value = |who: char| format!("{who}-made-up-value-of-a-session-cookie");
    let people = [(&ada, 'a'), (&guest, 'g'), (&unproven, 'u'), (&ada, 'o')];
    for (one, who) in people {
        bench.add_person(one).await;
        bench
            .add_browser_session(&value(who), one.id, start, end)
            .await;
    }
    bench
        .add_browser_session(&value('e'), ada.id, start, TEST_NOW - Duration::SECOND)
        .await;
    let header = |encrypted: bool, who: char| {
        let name = if encrypted {
            format!("{SECURE_PREFIX}{SESSION_COOKIE}")
        } else {
            SESSION_COOKIE.to_owned()
        };
        BrowserCookies(format!("theme=dark; {name}={}", value(who)))
    };
    let plain = |who| header(false, who);
    let secure = |who| header(true, who);
    let (http, https) = (
        address("http://localhost:4311"),
        address("https://app.example.com"),
    );

    let closed = bench.accounts(&SignInOffer::default(), &https);
    let answer = closed.verified(&call(), secure('a')).await;
    assert_eq!(answer.expect("an answer"), Err(sign_in_is_off()));

    let methods = SignInMethods {
        magic_link: true,
        ..SignInMethods::default()
    };
    let offer = SignInOffer {
        methods,
        demo: None,
    };
    for (app, encrypted) in [(&https, true), (&http, false)] {
        let cookie = |who| header(encrypted, who);
        let accounts = bench.accounts(&offer, app);
        let verified = async |cookies| {
            accounts
                .verified(&call(), cookies)
                .await
                .expect("an answer")
        };
        let session = verified(cookie('a'))
            .await
            .expect("the session of a proven account");
        assert_eq!(
            (session.person, session.started_at, session.ends_at),
            (ada.clone(), start, end),
            "{app}"
        );
        let ended = verified(cookie('e')).await.expect("answered all the same");
        assert!(!ended.is_open(TEST_NOW), "the caller sees that it ended");

        let others = [
            cookie('g'),
            cookie('u'),
            cookie('n'),
            BrowserCookies(format!("pinler-id.state={}", value('a'))),
            BrowserCookies(String::new()),
        ];
        for cookies in others {
            assert_eq!(verified(cookies).await, Err(no_verified_account()), "{app}");
        }
    }

    let accounts = bench.accounts(&offer, &https);
    let plain_over_https = accounts.verified(&call(), plain('a')).await;
    let refusal = Err(no_verified_account());
    assert_eq!(
        plain_over_https.expect("an answer"),
        refusal,
        "a page without encryption could plant it"
    );
    let accounts = bench.accounts(&offer, &http);
    let secure_over_http = accounts.verified(&call(), secure('a')).await;
    assert_eq!(secure_over_http.expect("an answer"), refusal);

    let accounts = bench.accounts(&offer, &https);
    bench.sign_out_browser(&value('o')).await;
    let signed_out = accounts.verified(&call(), secure('o')).await;
    assert_eq!(
        signed_out.expect("an answer"),
        refusal,
        "a browser that signed out"
    );
    let still = accounts.verified(&call(), secure('a')).await;
    assert!(
        still.expect("an answer").is_ok(),
        "the other browser of the same person stays signed in"
    );
}

fn address(text: &str) -> Url {
    text.parse().expect("an address")
}
