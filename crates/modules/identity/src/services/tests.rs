// SPDX-License-Identifier: Apache-2.0

use std::collections::HashMap;

use ever_pinler_auth::derive::DerivedKeys;
use ever_pinler_core::env::{DeclaredEnv, Env};
use ever_pinler_core::id::{IdGenerator as _, SystemIds};
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::secret::Secret;
use ever_pinler_db::testing::{ROLES, Role, TestDatabase};
use ever_pinler_db::{Db, workspaces};
use ever_pinler_identity_api::testing::conformance::{self, Bench};
use ever_pinler_identity_api::testing::{person, person_bound_to, visitor};
use ever_pinler_identity_api::{PersonKind, SignInMethods};
use ever_pinler_module_api::Module as _;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_test_utils::{TEST_NOW, Transactions, call_in, two_workspaces};
use sea_orm::ActiveValue::Set;
use sea_orm::IntoActiveModel;
use time::{Duration, OffsetDateTime};
use url::Url;

use super::*;
use crate::IdentityModule;
use crate::settings::variables;
use crate::tables::person::{self as people_table, Kind};
use crate::tables::session;

const SECRET: &str = "made-up-sign-in-secret-of-the-tests-00";
const APP: &str = "https://app.example.com";

struct ModuleBench {
    _database: TestDatabase,
    db: Db,
    host: TestHost,
}

impl ModuleBench {
    /// The operator bound the two people the suite binds.
    async fn new(role: Role) -> Self {
        let database = TestDatabase::migrated(IdentityModule.migrations()).await;
        let db = database.app_as(role).await;
        let [acme, _] = two_workspaces();
        let bound = [3, 4].map(|count| person_bound_to(count, &acme).id);
        let set = with_bindings(&bound.map(|person| (person, acme.name.as_str())));
        Self {
            _database: database,
            host: TestHost::new(db.clone()).env(set),
            db,
        }
    }

    fn in_installation(&self, offer: &SignInOffer, app: &Url) -> TestHost {
        let set = declared(&settings_for(offer));
        TestHost::new(self.db.clone())
            .env(set)
            .public_url(app.clone())
    }

    async fn insert<M>(&self, row: M)
    where
        M: ActiveModelTrait + ActiveModelBehavior + Send,
        <M::Entity as EntityTrait>::Model: IntoActiveModel<M>,
    {
        let txn = self.db.plain_txn().await.expect("a transaction");
        row.insert(txn.conn()).await.expect("a row");
        txn.commit().await.expect("what was done is kept");
    }

    async fn add_workspace(&self, workspace: &Workspace) {
        let txn = self.db.plain_txn().await.expect("a transaction");
        let added = workspaces::add(&txn, workspace, TEST_NOW).await;
        added.expect("an answer");
        txn.commit().await.expect("what was done is kept");
    }
}

fn declared(pairs: &[(&str, String)]) -> DeclaredEnv {
    let pairs = pairs.iter().cloned();
    let values: HashMap<String, String> = pairs
        .map(|(name, value)| (name.to_owned(), value))
        .collect();
    Env::from_source(values)
        .declared(&variables())
        .expect("declared variables")
}

/// What an operator sets for these ways in.
fn settings_for(offer: &SignInOffer) -> Vec<(&'static str, String)> {
    let made_up = |name: &'static str| (name, "made-up-value".to_owned());
    let methods = &offer.methods;
    let mut set = vec![("PINLER_AUTH_SECRET", SECRET.to_owned())];
    if methods.ever_id {
        set.push(("PINLER_EVER_ID_ISSUER", "https://id.example.com".to_owned()));
        set.push(made_up("PINLER_EVER_ID_CLIENT_ID"));
        set.push(made_up("PINLER_EVER_ID_CLIENT_SECRET"));
    }
    if methods.email_password || methods.magic_link {
        set.push(("PINLER_AUTH_SMTP_URL", "smtp://mail.example.com".to_owned()));
        set.push(("PINLER_AUTH_EMAIL_FROM", "pinler@example.com".to_owned()));
        let is_on = |on: bool| on.to_string();
        set.push(("PINLER_AUTH_EMAIL_PASSWORD", is_on(methods.email_password)));
        set.push(("PINLER_AUTH_MAGIC_LINK", is_on(methods.magic_link)));
    }
    let social = [
        (
            "google",
            "PINLER_AUTH_GOOGLE_CLIENT_ID",
            "PINLER_AUTH_GOOGLE_CLIENT_SECRET",
        ),
        (
            "github",
            "PINLER_AUTH_GITHUB_CLIENT_ID",
            "PINLER_AUTH_GITHUB_CLIENT_SECRET",
        ),
    ];
    for (provider, id, secret) in social {
        if methods.social.iter().any(|one| one == provider) {
            set.extend([made_up(id), made_up(secret)]);
        }
    }
    let Some(demo) = &offer.demo else {
        return set;
    };
    let secret = "made-up-demo-secret-of-the-golden-files-0";
    set.extend([
        ("PINLER_DEMO", "true".to_owned()),
        ("PINLER_DEMO_SECRET", secret.to_owned()),
        ("PINLER_DEMO_RESET_HOURS", demo.reset_hours.to_string()),
        ("PINLER_DEMO_SIGN_UP_URL", demo.sign_up_url.clone()),
    ]);
    set
}

fn with_bindings(bindings: &[(PersonId, &str)]) -> DeclaredEnv {
    let members = bindings
        .iter()
        .map(|(person, name)| format!(r#""{person}":"{name}""#));
    let members: Vec<String> = members.collect();
    let mut set = settings_for(&SignInOffer::default());
    let bindings = format!("{{{}}}", members.join(","));
    set.push(("PINLER_AUTH_WORKSPACE_BINDINGS", bindings));
    declared(&set)
}

fn bytes_of(id: Uuid) -> Vec<u8> {
    id.as_bytes().repeat(2)
}

fn row_of(card: &PersonCard, personal: Option<WorkspaceId>) -> people_table::ActiveModel {
    let kind = match card.kind {
        PersonKind::Account { .. } => Kind::Account,
        PersonKind::Visitor { .. } => Kind::Visitor,
    };
    people_table::ActiveModel {
        id: Set(card.id.uuid()),
        kind: Set(kind),
        name: Set(card.name.clone()),
        email: Set(card.email.clone()),
        email_proven: Set(card.is_proven()),
        picture: Set(None),
        personal_workspace_id: Set(personal.map(WorkspaceId::uuid)),
        created_at: Set(TEST_NOW),
        updated_at: Set(TEST_NOW),
    }
}

#[async_trait]
impl Transactions for ModuleBench {
    type Transaction = TenantTxn;

    async fn begin(&self, workspace: WorkspaceId) -> TenantTxn {
        self.db.begin(workspace).await
    }

    async fn keep(&self, transaction: TenantTxn) {
        self.db.keep(transaction).await;
    }

    async fn undo(&self, transaction: TenantTxn) {
        self.db.undo(transaction).await;
    }
}

#[async_trait]
impl Bench for ModuleBench {
    fn sessions(&self) -> Arc<dyn Sessions> {
        self.host.service(&IdentityModule)
    }

    fn people(&self) -> Arc<dyn People> {
        self.host.service(&IdentityModule)
    }

    fn visitors(&self) -> Arc<dyn Visitors> {
        self.host.service(&IdentityModule)
    }

    fn sign_in(&self, offer: &SignInOffer) -> Arc<dyn SignIn> {
        let app = APP.parse().expect("an address");
        self.in_installation(offer, &app).service(&IdentityModule)
    }

    fn accounts(&self, offer: &SignInOffer, app: &Url) -> Arc<dyn Accounts> {
        self.in_installation(offer, app).service(&IdentityModule)
    }

    async fn add_person(&self, person: &PersonCard) {
        let own = &person.own_workspace;
        self.add_workspace(own).await;
        let is_personal = own.name.as_str().starts_with("user:");
        let txn = self.db.plain_txn().await.expect("a transaction");
        let row = row_of(person, is_personal.then_some(own.id));
        // The suite may add a person twice.
        people_table::Entity::insert(row)
            .on_conflict_do_nothing()
            .exec_without_returning(txn.conn())
            .await
            .expect("a person");
        txn.commit().await.expect("what was done is kept");
        if let PersonKind::Visitor { ends_at } = person.kind {
            self.insert(visitor_start::ActiveModel {
                id: Set(SystemIds.next()),
                person_id: Set(person.id.uuid()),
                visitor_workspace_id: Set(own.id.uuid()),
                network_key: Set(bytes_of(person.id.uuid())),
                challenge: Set(person.id.uuid().as_bytes().to_vec()),
                projects_taken: Set(0),
                runs_taken: Set(0),
                created_at: Set(TEST_NOW),
                ends_at: Set(ends_at),
            })
            .await;
        }
    }

    async fn add_session(
        &self,
        digest: SessionDigest,
        person: PersonId,
        started_at: OffsetDateTime,
        ends_at: OffsetDateTime,
    ) {
        self.insert(session::ActiveModel {
            id: Set(SystemIds.next()),
            person_id: Set(person.uuid()),
            token_digest: Set(digest.0.to_vec()),
            remembered: Set(true),
            network_address: Set(None),
            browser: Set(None),
            created_at: Set(started_at),
            ends_at: Set(ends_at),
        })
        .await;
    }

    async fn add_browser_session(
        &self,
        value: &str,
        person: PersonId,
        started_at: OffsetDateTime,
        ends_at: OffsetDateTime,
    ) {
        let digest = digest_of(value);
        self.add_session(digest, person, started_at, ends_at).await;
    }

    async fn sign_out_browser(&self, value: &str) {
        let txn = self.db.plain_txn().await.expect("a transaction");
        let digest = digest_of(value).0.to_vec();
        session::Entity::delete_many()
            .filter(session::Column::TokenDigest.eq(digest))
            .exec(txn.conn())
            .await
            .expect("the session goes");
        txn.commit().await.expect("what was done is kept");
    }
}

fn digest_of(value: &str) -> SessionDigest {
    let keys = DerivedKeys::new(&Secret::new(SECRET)).expect("keys");
    keys.session_digest(value).expect("a digest")
}

#[tokio::test]
async fn a_session_is_found_with_its_person() {
    for role in ROLES {
        conformance::sessions(&ModuleBench::new(role).await).await;
    }
}

#[tokio::test]
async fn whoever_signs_out_of_a_key_session_ends_it() {
    for role in ROLES {
        conformance::key_sessions(&ModuleBench::new(role).await).await;
    }
}

#[tokio::test]
async fn people_are_found_by_id_and_by_workspace() {
    for role in ROLES {
        conformance::people(&ModuleBench::new(role).await).await;
    }
}

#[tokio::test]
async fn a_visitor_gets_so_many_places() {
    for role in ROLES {
        conformance::visitors(&ModuleBench::new(role).await).await;
    }
}

#[tokio::test]
async fn the_offer_is_what_the_operator_set() {
    conformance::sign_in(&ModuleBench::new(Role::Runtime).await).await;
}

#[tokio::test]
async fn a_browser_is_signed_in_to_a_proven_account() {
    for role in ROLES {
        conformance::accounts(&ModuleBench::new(role).await).await;
    }
}

#[tokio::test]
async fn a_bound_person_owns_the_workspace_of_the_operator_alone() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let [acme, _] = two_workspaces();
    let before = person(3);
    bench.add_person(&before).await;

    let call = call_in(&acme);
    let people = bench.people();
    let found = People::find(people.as_ref(), &call, vec![before.id]).await;
    let found = found.expect("an answer");
    assert_eq!(found, [person_bound_to(3, &acme)]);
    let asked = vec![before.own_workspace.id, acme.id];
    let owners = people.owners_of(&call, asked).await.expect("an answer");
    let owners: Vec<_> = owners.iter().map(|one| one.workspace).collect();
    assert_eq!(owners, [acme.id], "the personal one waits without an owner");
}

#[tokio::test]
async fn nobody_is_known_without_a_workspace_of_their_own() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let [acme, _] = two_workspaces();
    let (ada, guest) = (person(1), visitor(1));
    bench.insert(row_of(&ada, None)).await;
    bench.add_workspace(&guest.own_workspace).await;
    let personal = Some(guest.own_workspace.id);
    bench.insert(row_of(&guest, personal)).await;
    let digest = SessionDigest([1; 32]);
    bench
        .add_session(digest, ada.id, TEST_NOW, TEST_NOW + Duration::DAY)
        .await;

    let call = call_in(&acme);
    let found = People::find(bench.people().as_ref(), &call, vec![ada.id, guest.id]).await;
    let nobody = "one has no workspace, the start of the other is gone";
    assert_eq!(found.expect("an answer"), [], "{nobody}");
    let session = Sessions::find(bench.sessions().as_ref(), &call, digest).await;
    assert_eq!(session.expect("an answer"), None);
}

#[tokio::test]
async fn a_place_is_taken_in_the_transaction_of_its_own_workspace() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let [acme, _] = two_workspaces();
    let guest = visitor(1);
    bench.add_person(&guest).await;
    let other = bench.begin(acme.id).await;
    let call = call_in(&guest.own_workspace);
    let taken = bench
        .visitors()
        .take_project(&call, &other, Nothing {})
        .await;
    assert_eq!(taken.expect_err("refused").code, "other_workspace");
}

#[tokio::test]
async fn settings_nobody_can_read_open_no_way_in() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let [acme, _] = two_workspaces();
    let methods = SignInMethods {
        ever_id: true,
        ..SignInMethods::default()
    };
    let offer = SignInOffer {
        methods,
        demo: None,
    };
    let mut set = settings_for(&offer);
    set.retain(|(name, _)| *name != "PINLER_AUTH_SECRET");
    let host = TestHost::new(bench.db.clone()).env(declared(&set));
    let sign_in: Arc<dyn SignIn> = host.service(&IdentityModule);
    let answer = sign_in.offer(&call_in(&acme), Nothing {}).await;
    assert_eq!(answer.expect("an answer"), SignInOffer::default());
}
