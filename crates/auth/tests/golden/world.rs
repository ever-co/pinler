// SPDX-License-Identifier: Apache-2.0
//! The servers of the golden file with the same people, members and keys, built from the fakes of the modules that own
//! them.

use std::collections::HashMap;
use std::sync::Arc;

use ever_pinler_auth::derive::DerivedKeys;
use ever_pinler_auth::native::{
    KeyBook, Keys, LinkBook, NativeParts, NativeSignIn, SessionCheck, WorkspaceChoice,
};
use ever_pinler_auth::settings::{AuthSettings, DemoSettings, Installation, WebSessionKey};
use ever_pinler_auth::{AllowanceOf, Grants, Guard, GuardParts, KeySessionSeal, Permits};
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_core::id::{KeyId, PersonId, WorkspaceId};
use ever_pinler_core::name::ScopeName;
use ever_pinler_core::principal::{Principal, Role, Workspace, WorkspaceKind};
use ever_pinler_core::secret::Secret;
use ever_pinler_http::{AllOn, OtherOrigins, RateLimits};
use ever_pinler_identity_api::testing::{FakeIdentity, person, person_bound_to, visitor};
use ever_pinler_identity_api::{
    EndedKeySession, People, PersonCard, PersonKind, Session, SessionDigest, Sessions,
    WorkspaceOwner,
};
use ever_pinler_test_utils::{CountedIds, TEST_NOW, test_clock};
use ever_pinler_workspaces_api::testing::FakeWorkspaces;
use ever_pinler_workspaces_api::{IntegrationKey, IntegrationKeys, KeyDigest, KeyScope};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use time::Duration;
use uuid::Uuid;

pub const SERVERS: [&str; 6] = [
    "accounts",
    "bound",
    "overlap",
    "demo",
    "keys-only",
    "failing-store",
];

const AUTH_SECRET: &str = "made-up-sign-in-secret-of-the-golden-files";
const DEMO_SECRET: &str = "made-up-demo-secret-of-the-golden-files-0";
/// Where every request of the file came from, as the old server wrote it down for the free tools.
const NETWORK: &str = "network:EsoXtJryKJQ28wPgFmAwoh";

/// The people of the file, in the order that gives each an id of their own.
const PEOPLE: [&str; 11] = [
    "owner",
    "editor",
    "viewer",
    "co-owner",
    "outsider",
    "bound",
    "unverified",
    "signed-out",
    "ended",
    "visitor",
    "visitor-ended",
];

/// The keys of the file: the name, the owner and the scope.
const KEYS: [(&str, &str, KeyScope); 6] = [
    ("read", "owner", KeyScope::Read),
    ("research", "owner", KeyScope::Research),
    ("revoked", "owner", KeyScope::Read),
    ("expired", "owner", KeyScope::Research),
    ("of-unverified", "unverified", KeyScope::Read),
    ("of-bound", "bound", KeyScope::Read),
];

/// Who joined which workspace beside their own: the one of `owner`, or one the server made at start.
const JOINS: [(&str, &str, Role); 4] = [
    ("editor", "<owner>", Role::Editor),
    ("viewer", "<owner>", Role::Viewer),
    ("co-owner", "<owner>", Role::Owner),
    ("editor", "acme", Role::Viewer),
];

/// A store that does not answer, in place of the one of the modules.
struct Closed;

impl Closed {
    fn failure<T>() -> Answer<T> {
        Err(CallError::retry("unavailable", "the database is closed"))
    }
}

#[async_trait]
impl Sessions for Closed {
    async fn find(&self, _: &Call, _: SessionDigest) -> Answer<Option<Session>> {
        Self::failure()
    }

    async fn end_key_session(&self, _: &Call, _: EndedKeySession) -> Answer<Nothing> {
        Self::failure()
    }

    async fn key_session_has_ended(&self, _: &Call, _: SessionDigest) -> Answer<bool> {
        Self::failure()
    }
}

#[async_trait]
impl People for Closed {
    async fn find(&self, _: &Call, _: Vec<PersonId>) -> Answer<Vec<PersonCard>> {
        Self::failure()
    }

    async fn owners_of(&self, _: &Call, _: Vec<WorkspaceId>) -> Answer<Vec<WorkspaceOwner>> {
        Self::failure()
    }
}

#[async_trait]
impl IntegrationKeys for Closed {
    async fn find(&self, _: &Call, _: KeyDigest) -> Answer<Option<IntegrationKey>> {
        Self::failure()
    }

    async fn approves_for(&self, _: &Call, _: KeyId) -> Answer<Option<PersonId>> {
        Self::failure()
    }
}

/// One server of the file.
pub struct World {
    name: &'static str,
    identity: FakeIdentity,
    settings: AuthSettings,
    /// Those the server made sure of when it started.
    workspaces: Vec<Workspace>,
    members: FakeWorkspaces,
    /// The modules that open links.
    links: LinkBook,
}

impl World {
    pub fn of(name: &'static str) -> Self {
        let settings = settings_of(name);
        let workspaces = made_at_start(&settings);
        let identity = FakeIdentity::new();
        let people: Arc<dyn People> = Arc::new(identity.clone());
        let members = FakeWorkspaces::new(people);
        let world = Self {
            name,
            identity,
            settings,
            workspaces,
            members,
            links: LinkBook::default(),
        };
        world.fill();
        world
    }

    /// With modules that open links.
    pub fn with_links(self, links: LinkBook) -> Self {
        Self { links, ..self }
    }

    /// A workspace the server made at start.
    pub fn workspace(&self, name: &str) -> Workspace {
        self.named(name)
            .cloned()
            .expect("a workspace of the settings")
    }

    fn fill(&self) {
        for name in PEOPLE {
            self.identity.add_person(self.card(name));
            self.sign_in(name);
        }
        for (name, joined, role) in JOINS {
            if let Some(workspace) = self.joined(joined) {
                self.join(name, &workspace, role);
            }
        }
        for (count, (name, owner, scope)) in (1_u128..).zip(KEYS) {
            let digest = KeyDigest(Sha256::digest(key_value(name)).into());
            self.members
                .add_key(digest, key(count, name, number_of(owner), scope));
        }
    }

    fn joined(&self, name: &str) -> Option<Workspace> {
        match name {
            "<owner>" => Some(self.card("owner").own_workspace),
            _ => self.named(name).cloned(),
        }
    }

    /// The names of the workspaces somebody of the file may work in: their own and those they joined.
    pub fn works_in(&self, name: &str) -> Vec<String> {
        let joined = JOINS.into_iter().filter(|(one, _, _)| *one == name);
        let joined = joined.filter_map(|(_, workspace, _)| self.joined(workspace));
        let mut names: Vec<String> = joined.map(|one| one.name.as_str().to_owned()).collect();
        names.push(self.card(name).own_workspace.name.as_str().to_owned());
        names
    }

    /// Every workspace this server knows: those it made at start and the own one of everybody.
    pub fn workspace_names(&self) -> Vec<String> {
        let made = self
            .workspaces
            .iter()
            .map(|one| one.name.as_str().to_owned());
        let own = PEOPLE
            .into_iter()
            .map(|name| self.card(name).own_workspace.name.as_str().to_owned());
        let mut names: Vec<String> = made.chain(own).collect();
        names.sort();
        names.dedup();
        names
    }

    /// Every credential of this server as a request sends it, with the person it belongs to.
    pub fn credentials(&self) -> Vec<(String, Option<&'static str>)> {
        let people = PEOPLE.map(|name| {
            (
                self.filled(&format!("PinlerSession <session:{name}>")),
                Some(name),
            )
        });
        let keys = KEYS.map(|(name, _, _)| (self.filled(&format!("Bearer <key:{name}>")), None));
        let operators = operator_keys_of(self.name).into_values();
        let operators = operators.map(|key| (format!("Bearer {key}"), None));
        people.into_iter().chain(keys).chain(operators).collect()
    }

    fn named(&self, name: &str) -> Option<&Workspace> {
        self.workspaces.iter().find(|one| one.name.as_str() == name)
    }

    fn join(&self, name: &str, workspace: &Workspace, role: Role) {
        let person = self.card(name).id;
        self.members.add_member(person, workspace, role, TEST_NOW);
    }

    fn sign_in(&self, name: &str) {
        let Some(secret) = self.settings.secret.as_ref() else {
            return;
        };
        if name == "signed-out" {
            return;
        }
        let keys = DerivedKeys::new(secret).expect("keys");
        let digest = keys.session_digest(&session_value(name));
        let ended = name.ends_with("ended");
        let life = if ended {
            -Duration::SECOND
        } else {
            Duration::HOUR
        };
        self.identity.add_session(
            digest.expect("a digest"),
            self.card(name).id,
            TEST_NOW - Duration::DAY,
            TEST_NOW + life,
        );
    }

    /// Somebody of the file, as this server knows them.
    fn card(&self, name: &str) -> PersonCard {
        let count = number_of(name);
        if name.starts_with("visitor") {
            return visitor(count);
        }
        let is_bound = name == "bound" && self.name == "bound";
        if let Some(globex) = self.named("globex").filter(|_| is_bound) {
            return person_bound_to(count, globex);
        }
        let mut card = person(count);
        if name == "unverified" {
            card.kind = PersonKind::Account {
                email_proven: false,
            };
        }
        card
    }

    pub fn guard(&self) -> Guard {
        Guard::new(GuardParts {
            provider: Arc::new(self.provider()),
            grants: grants(),
            switches: Arc::new(AllOn),
            limits: RateLimits::new(HashMap::new(), Arc::new(test_clock())),
            origins: OtherOrigins::new(Vec::new()),
            demo: self.is_demo(),
            body_bytes: 1024,
        })
    }

    /// What the guard of this server asks before every request.
    pub fn permits(&self) -> Permits {
        Permits::new(grants(), self.is_demo())
    }

    fn is_demo(&self) -> bool {
        self.settings.demo.is_some()
    }

    pub fn provider(&self) -> NativeSignIn {
        let book = KeyBook::of(&self.settings, &self.workspaces).expect("every workspace was made");
        let members = Arc::new(self.members.clone());
        let identity = || Arc::new(self.identity.clone());
        let (keys, sessions) = if self.name == "failing-store" {
            let keys = Keys::new(book, Arc::new(Closed), Arc::new(Closed));
            (keys, SessionCheck::new(&self.settings, Arc::new(Closed)))
        } else {
            let keys = Keys::new(book, members.clone(), identity());
            (keys, SessionCheck::new(&self.settings, identity()))
        };
        let seal = KeySessionSeal::new(&WebSessionKey::Random).expect("a seal");
        NativeSignIn::new(NativeParts {
            keys,
            sessions,
            workspaces: WorkspaceChoice::new(members),
            links: self.links.clone(),
            seal: Arc::new(seal),
            clock: Arc::new(test_clock()),
            ids: Arc::new(CountedIds::default()),
        })
    }

    /// A header of the file with the values of this server in place of their names.
    pub fn filled(&self, text: &str) -> String {
        let Some((before, rest)) = text.split_once('<') else {
            return text.to_owned();
        };
        let (named, after) = rest.split_once('>').expect("a whole name");
        format!("{before}{}{}", self.value(named), self.filled(after))
    }

    fn value(&self, named: &str) -> String {
        let (kind, name) = named.split_once(':').expect("a kind and a name");
        let session = session_value(name);
        match kind {
            "operator-key" => operator_key(name),
            "key" => key_value(name),
            "person" => self.card(name).id.to_string(),
            "session" => session,
            "session-without-signature" => session[..36].to_owned(),
            "session-altered" => format!("{}x", &session[..session.len() - 1]),
            "demo-key" => demo_key(name),
            "demo-key-without-its-first-character" => demo_key(name)[1..].to_owned(),
            other => {
                assert!(other.is_empty(), "{other} is nothing this test knows");
                String::new()
            }
        }
    }

    /// What the guard left on a request, as the old one wrote it.
    pub fn put(&self, principal: Option<&Principal>, route: &str) -> Value {
        let mut put = json!({});
        if let Some(principal) = principal {
            put["tenant"] = json!(self.called(principal.workspace.name.as_str()));
            if let Some(scopes) = principal.scopes() {
                let scopes: Vec<&str> = scopes.iter().map(ScopeName::as_str).collect();
                put["integrationScope"] = json!(scopes.join(","));
            }
            if let Some(person) = principal.person() {
                let name = self.who(|card| card.id == person.id);
                let name = name.expect("somebody of the file");
                let own = self.card(name).own_workspace;
                assert_eq!(own.id, person.own_workspace);
                put["person"] = json!({
                    "userId": format!("<person:{name}>"),
                    "ownTenant": self.called(own.name.as_str()),
                    "role": person.role,
                });
                put["visitor"] = json!(principal.visitor_ends_at().is_some());
            }
        }
        if route.contains("free") {
            put["publicCaller"] = json!(self.counted(principal));
        }
        put
    }

    fn who(&self, is_it: impl Fn(&PersonCard) -> bool) -> Option<&'static str> {
        PEOPLE.into_iter().find(|name| is_it(&self.card(name)))
    }

    fn counted(&self, principal: Option<&Principal>) -> String {
        match AllowanceOf::caller(principal) {
            AllowanceOf::Network => NETWORK.to_owned(),
            AllowanceOf::Workspace(id) => {
                let person = self.who(|card| card.own_workspace.id == id);
                let named = self.workspaces.iter().find(|one| one.id == id);
                let named = named.map(|one| one.name.as_str());
                format!("<counted:{}>", person.or(named).expect("a workspace"))
            }
        }
    }

    /// The name of a workspace with the person in it by name.
    fn called(&self, workspace: &str) -> String {
        let Some(id) = workspace.strip_prefix("user:") else {
            return workspace.to_owned();
        };
        let person = self.who(|card| card.id.to_string() == id);
        format!("user:<person:{}>", person.expect("somebody of the file"))
    }
}

/// What the scopes of keys mean, as the module of keys declares them.
fn grants() -> Grants {
    Grants::new(KeyScope::declared(), Vec::new())
}

fn number_of(name: &str) -> u32 {
    let place = PEOPLE.iter().position(|one| *one == name);
    u32::try_from(place.expect("somebody of the file")).expect("a small number")
}

/// A key of the file, made while its owner had their personal workspace.
fn key(count: u128, name: &str, owner: u32, scope: KeyScope) -> IntegrationKey {
    let made_by = person(owner);
    let is_over = name == "expired";
    let life = if is_over {
        -Duration::SECOND
    } else {
        Duration::DAY
    };
    let revoked_at = TEST_NOW - Duration::HOUR;
    IntegrationKey {
        id: KeyId(Uuid::from_u128(count)),
        person: made_by.id,
        workspace: made_by.own_workspace.id,
        scope,
        ends_at: TEST_NOW + life,
        revoked_at: (name == "revoked").then_some(revoked_at),
        may_approve: None,
    }
}

/// The operator keys of the file; two have the shortest and the longest form there is.
fn operator_key(name: &str) -> String {
    let length = match name {
        "shortest" => 32,
        "longest" => 512,
        _ => 43,
    };
    let key = format!("{name}-operator-key-made-up-{}", "0".repeat(512));
    key[..length].to_owned()
}

fn key_value(name: &str) -> String {
    let body = format!("{name}{}", "k".repeat(43));
    format!("pnl_{}", &body[..43])
}

fn session_value(name: &str) -> String {
    format!("{name:_<20}-made-up-session-value-of-the-tests")
}

fn demo_key(role: &str) -> String {
    let demo = DemoSettings {
        secret: Secret::new(DEMO_SECRET),
        reset_hours: 24,
        sign_up_url: "https://app.example.com/account/sign-in?mode=signup".to_owned(),
    };
    let mut keys = demo.role_keys();
    let key = keys.find(|(one, _)| one.id == role);
    key.expect("a role of the demo").1.reveal().to_owned()
}

fn operator_keys_of(server: &str) -> HashMap<String, String> {
    let names: &[&str] = match server {
        "demo" | "keys-only" | "overlap" => &["acme"],
        _ => &["acme", "globex", "shortest", "longest"],
    };
    let keys = names
        .iter()
        .map(|name| ((*name).to_owned(), operator_key(name)));
    let mut keys: HashMap<String, String> = keys.collect();
    if server == "overlap" {
        keys.insert("shared".to_owned(), key_value("read"));
        keys.insert("gone".to_owned(), key_value("revoked"));
        keys.insert("shaped".to_owned(), format!("pnl_{}", "Q".repeat(43)));
    }
    keys
}

fn settings_of(server: &str) -> AuthSettings {
    let mut source = HashMap::new();
    let mut set = |name: &str, value: String| drop(source.insert(name.to_owned(), value));
    set(
        "PINLER_API_KEYS",
        json!(operator_keys_of(server)).to_string(),
    );
    if server != "keys-only" {
        set("PINLER_AUTH_URL", "http://localhost:14421".to_owned());
        set("PINLER_AUTH_SECRET", AUTH_SECRET.to_owned());
        set("PINLER_AUTH_SMTP_URL", "smtp://localhost:1025".to_owned());
        let sender = "Pinler <local@example.test>".to_owned();
        set("PINLER_AUTH_EMAIL_FROM", sender);
    }
    if server == "bound" {
        let bound = person(number_of("bound")).id.to_string();
        let bindings = json!({ bound: "globex" }).to_string();
        set("PINLER_AUTH_WORKSPACE_BINDINGS", bindings);
    }
    if server == "demo" {
        set("PINLER_DEMO", "true".to_owned());
        set("PINLER_DEMO_SECRET", DEMO_SECRET.to_owned());
    }
    AuthSettings::read(&source, Installation::Development).expect("it starts")
}

/// The workspaces the settings name, each with an id.
fn made_at_start(settings: &AuthSettings) -> Vec<Workspace> {
    let named = (0xA0_u128..).zip(settings.named_workspaces());
    let made = named.map(|(id, one)| Workspace {
        id: WorkspaceId(Uuid::from_u128(id)),
        name: one.name,
        kind: one.kind,
    });
    let made: Vec<Workspace> = made.collect();
    let is_personal = |one: &Workspace| one.kind == WorkspaceKind::Personal;
    assert!(!made.iter().any(is_personal));
    made
}
