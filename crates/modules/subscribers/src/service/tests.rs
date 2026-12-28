// SPDX-License-Identifier: Apache-2.0
//! The services on a database, held to the suites of their contracts, and what a suite cannot see: somebody under two
//! ids, what is told to the others, and what stays when a neighbour is away.

use std::sync::{Arc, Mutex, PoisonError};

use ever_pinler_core::actor::Actor;
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_core::id::{ContactId, IdGenerator as _, SystemIds, WorkspaceId};
use ever_pinler_core::language::Language;
use ever_pinler_core::name::ModuleId;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_db::testing::{NamedWorkspaces, ROLES, Role, TestDatabase};
use ever_pinler_db::{Db, TenantTxn};
use ever_pinler_delivery_api::{
    AddEntry, AddedEntry, Addressee, AskBlocks, AskBlocksHere, AskClients, Block, BlockReason,
    Clients, DeliverySuppression, ImportEntries, ImportedEntries, Level, LiftEntry, LiftedEntry,
    SignedUpAgain, Standing,
};
use ever_pinler_mail_api::Address;
use ever_pinler_module_api::Module as _;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_people_api::testing::{FakePeople, with_address};
use ever_pinler_people_api::{
    Contact, Contacts, Facts, FactsOfOne, MergeContacts, ReadContacts, ReadFacts,
};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_subscribers_api::testing::conformance::{self, Bench};
use ever_pinler_subscribers_api::testing::signup_conformance::{self, SignupBench};
use ever_pinler_subscribers_api::{
    Agreed, AudienceId, ConsentTextId, Membership, MembershipState, SignupEvidence,
    SubscriberAudiences, SubscriberConsent, SubscriberSignup, Visit,
};
use ever_pinler_test_utils::{TEST_NOW, Transactions, call_in, two_workspaces};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::{IntoActiveModel as _, QueryOrder as _};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::tables::kinds::{ConsentKind, Method, OptIn, StoredState};
use crate::tables::tests::{a_member, a_text, a_yes, an_audience};
use crate::tables::{audience, consent_detail, consent_event, membership};
use crate::{SubscribersModule, facts, members};

mod joined;
mod left;
mod two_ids;

/// The list "do not write", as short as a test needs it.
#[derive(Debug, Default)]
pub(crate) struct Blocked(Mutex<Vec<(ContactId, BlockReason)>>);

impl Blocked {
    pub(crate) fn add(&self, contact: ContactId, reason: BlockReason) {
        let mut list = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        list.push((contact, reason));
    }

    pub(crate) fn clear(&self) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }

    fn standing(&self, who: Addressee) -> Standing {
        let list = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let theirs = list
            .iter()
            .filter(|(contact, _)| matches!(&who, Addressee::Contact(id) if id == contact));
        let blocks = theirs.map(|(_, reason)| Block::plain(Level::Project, *reason));
        let blocks = blocks.collect();
        Standing::of(who, blocks)
    }
}

fn not_asked<T>() -> Answer<T> {
    Err(CallError::permanent("not_asked", "no test needs it"))
}

#[async_trait]
impl DeliverySuppression for Blocked {
    async fn ask(&self, _: &Call, _: AskBlocks) -> Answer<Vec<Standing>> {
        not_asked()
    }

    async fn ask_here(
        &self,
        _: &Call,
        _: &dyn Transaction,
        asked: AskBlocksHere,
    ) -> Answer<Standing> {
        Ok(self.standing(asked.who))
    }

    async fn add(
        &self,
        _: &Call,
        _: &dyn Transaction,
        _: AddEntry,
    ) -> Answer<Result<AddedEntry, Problem>> {
        not_asked()
    }

    async fn import(
        &self,
        _: &Call,
        _: &dyn Transaction,
        _: ImportEntries,
    ) -> Answer<Result<ImportedEntries, Problem>> {
        not_asked()
    }

    async fn lift(
        &self,
        _: &Call,
        _: &dyn Transaction,
        _: LiftEntry,
    ) -> Answer<Result<Option<LiftedEntry>, Problem>> {
        not_asked()
    }

    async fn signed_up_again(
        &self,
        _: &Call,
        _: &dyn Transaction,
        _: SignedUpAgain,
    ) -> Answer<Result<Vec<LiftedEntry>, Problem>> {
        not_asked()
    }

    async fn clients(&self, _: &Call, _: &dyn Transaction, _: AskClients) -> Answer<Clients> {
        not_asked()
    }
}

/// The module on a database, beside people in memory.
pub(crate) struct ModuleBench {
    _database: TestDatabase,
    /// Fails the test when a statement of the module names no workspace.
    _watched: Option<NamedWorkspaces>,
    pub(crate) host: TestHost,
    db: Db,
    pub(crate) people: FakePeople,
    pub(crate) list: Arc<Blocked>,
}

impl ModuleBench {
    pub(crate) async fn new(role: Role) -> Self {
        let database = TestDatabase::migrated(SubscribersModule.migrations()).await;
        let db = database.app_as(role).await;
        Self::over(database, db, None)
    }

    /// The same, held to naming the workspace in every statement.
    pub(crate) async fn watched() -> Self {
        let database = TestDatabase::migrated(SubscribersModule.migrations()).await;
        let (db, watched) = database.app_naming_workspaces().await;
        Self::over(database, db, Some(watched))
    }

    fn over(database: TestDatabase, db: Db, watched: Option<NamedWorkspaces>) -> Self {
        let people = FakePeople::default();
        people.declare(facts::declared());
        let list = Arc::new(Blocked::default());
        let host = TestHost::new(db.clone())
            .offer::<dyn Contacts>(Arc::new(people.clone()))
            .offer::<dyn Facts>(Arc::new(people.clone()))
            .offer::<dyn DeliverySuppression>(list.clone());
        Self {
            _database: database,
            _watched: watched,
            host,
            db,
            people,
            list,
        }
    }

    pub(crate) async fn txn(&self, workspace: &Workspace) -> TenantTxn {
        let scope = TenantScope::for_workspace(workspace.id);
        self.db.tenant_txn(&scope).await.expect("a transaction")
    }

    /// The person with this address, made when the project does not know them.
    pub(crate) async fn somebody(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        address: &str,
    ) -> Contact {
        let txn = self.txn(workspace).await;
        let wanted = with_address(project, address);
        let call = call_in(workspace);
        let found = self.people.find_or_create(&call, &txn, wanted).await;
        let found = found.expect("an answer").expect("a person");
        txn.commit().await.expect("kept");
        found.contact
    }

    /// The row of an audience, changed as a test needs it.
    pub(crate) async fn change(
        &self,
        workspace: &Workspace,
        audience: AudienceId,
        change: impl FnOnce(&mut audience::ActiveModel),
    ) {
        let txn = self.txn(workspace).await;
        let row = audience_row(&txn, audience).await;
        let mut row = row.into_active_model();
        change(&mut row);
        row.update(txn.conn()).await.expect("changed");
        txn.commit().await.expect("kept");
    }

    /// The memberships of an audience in the order they were made.
    pub(crate) async fn members(
        &self,
        workspace: &Workspace,
        audience: AudienceId,
    ) -> Vec<membership::Model> {
        let txn = self.txn(workspace).await;
        let rows = membership::Entity::find()
            .filter(membership::Column::WorkspaceId.eq(workspace.id.uuid()))
            .filter(membership::Column::AudienceId.eq(audience.uuid()))
            .order_by_asc(membership::Column::Id)
            .all(txn.conn())
            .await;
        rows.expect("the members")
    }

    /// The record of an audience in its order, each row with its details.
    pub(crate) async fn record(
        &self,
        workspace: &Workspace,
        audience: AudienceId,
    ) -> Vec<(consent_event::Model, Option<consent_detail::Model>)> {
        let txn = self.txn(workspace).await;
        let rows = consent_event::Entity::find()
            .filter(consent_event::Column::WorkspaceId.eq(workspace.id.uuid()))
            .filter(consent_event::Column::AudienceId.eq(audience.uuid()))
            .order_by_asc(consent_event::Column::Id)
            .all(txn.conn())
            .await;
        let mut record = Vec::new();
        for row in rows.expect("the record") {
            let details = consent_detail::Entity::find()
                .filter(consent_detail::Column::WorkspaceId.eq(workspace.id.uuid()))
                .filter(consent_detail::Column::EventId.eq(row.id))
                .one(txn.conn())
                .await;
            record.push((row, details.expect("the details")));
        }
        record
    }

    /// What `people` was told about somebody.
    pub(crate) async fn facts(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        contact: ContactId,
    ) -> Vec<FactsOfOne> {
        let names = facts::declared().map(|field| field.name);
        let asked = ReadFacts {
            project,
            contacts: vec![contact],
            names: names.to_vec(),
        };
        let facts: Arc<dyn Facts> = Arc::new(self.people.clone());
        let read = facts.read(&call_in(workspace), asked).await;
        read.expect("the facts")
    }

    /// The events so far: the type without the module, and what they say.
    pub(crate) fn told(&self) -> Vec<(String, Value)> {
        let events = self.host.events().into_iter();
        let told = events.map(|event| {
            let name = event.event_type.as_str().replace("subscribers.", "");
            (name, event.data)
        });
        told.collect()
    }

    pub(crate) fn events(&self) -> Vec<String> {
        self.told().into_iter().map(|(name, _)| name).collect()
    }
}

async fn audience_row(txn: &TenantTxn, audience: AudienceId) -> audience::Model {
    let found = audience::Entity::find()
        .filter(audience::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(audience::Column::Id.eq(audience.uuid()))
        .one(txn.conn())
        .await;
    found.expect("an answer").expect("the audience")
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
    fn consent(&self) -> Arc<dyn SubscriberConsent> {
        self.host
            .service::<dyn SubscriberConsent>(&SubscribersModule)
    }

    fn audiences(&self) -> Arc<dyn SubscriberAudiences> {
        self.host
            .service::<dyn SubscriberAudiences>(&SubscribersModule)
    }

    async fn add_project(&self, _: &Workspace) -> ProjectId {
        ProjectId(SystemIds.next())
    }

    async fn add_audience(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        name: &str,
    ) -> AudienceId {
        let txn = self.txn(workspace).await;
        let row = audience::ActiveModel {
            project_id: Set(project.uuid()),
            name: Set(name.to_owned()),
            ..an_audience(&txn, &name.to_lowercase().replace(' ', "-"))
        };
        let row = row.insert(txn.conn()).await.expect("an audience");
        txn.commit().await.expect("kept");
        AudienceId(row.id)
    }

    async fn close(&self, workspace: &Workspace, audience: AudienceId) {
        let close = |row: &mut audience::ActiveModel| row.closed_at = Set(Some(TEST_NOW));
        self.change(workspace, audience, close).await;
    }

    async fn put(
        &self,
        workspace: &Workspace,
        audience: AudienceId,
        person: u64,
        state: MembershipState,
        language: Option<Language>,
    ) -> Membership {
        let txn = self.txn(workspace).await;
        let audience = audience_row(&txn, audience).await;
        let project = ProjectId(audience.project_id);
        let address = format!("person-{person}@acme.example");
        let contact = self.somebody(workspace, project, &address).await;
        let state = StoredState::from(state);
        let known = membership::Entity::find()
            .filter(membership::Column::WorkspaceId.eq(workspace.id.uuid()))
            .filter(membership::Column::AudienceId.eq(audience.id))
            .filter(membership::Column::ContactId.eq(contact.id.uuid()))
            .one(txn.conn())
            .await
            .expect("an answer");
        let stands = membership::ActiveModel {
            project_id: Set(project.uuid()),
            state: Set(state),
            state_before: Set(None),
            language: Set(language.map(|tag| tag.as_str().to_owned())),
            first_subscribed_at: Set(Some(TEST_NOW)),
            unsubscribed_at: Set(Some(TEST_NOW)),
            ..a_member(&txn, audience.id, contact.id.uuid())
        };
        let row = match known {
            Some(known) => {
                let row = membership::ActiveModel {
                    id: Set(known.id),
                    ..stands
                };
                row.update(txn.conn()).await
            }
            None => stands.insert(txn.conn()).await,
        };
        txn.commit().await.expect("kept");
        members::told(&row.expect("a member"), contact.id)
    }
}

#[async_trait]
impl SignupBench for ModuleBench {
    fn signup(&self) -> Arc<dyn SubscriberSignup> {
        self.host
            .service::<dyn SubscriberSignup>(&SubscribersModule)
    }

    async fn add_project(&self, workspace: &Workspace) -> ProjectId {
        Bench::add_project(self, workspace).await
    }

    async fn add_audience(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        name: &str,
    ) -> AudienceId {
        Bench::add_audience(self, workspace, project, name).await
    }

    async fn close(&self, workspace: &Workspace, audience: AudienceId) {
        Bench::close(self, workspace, audience).await;
    }

    async fn approve_text(
        &self,
        workspace: &Workspace,
        audience: AudienceId,
        language: Language,
        text: &str,
    ) -> ConsentTextId {
        let txn = self.txn(workspace).await;
        let known = crate::tables::consent_text::Entity::find()
            .filter(crate::tables::consent_text::Column::WorkspaceId.eq(workspace.id.uuid()))
            .count(txn.conn())
            .await
            .expect("a number");
        let number = i32::try_from(known).expect("few texts") + 1;
        let row = crate::tables::consent_text::ActiveModel {
            language: Set(language.as_str().to_owned()),
            text: Set(text.to_owned()),
            ..a_text(&txn, audience.uuid(), number)
        };
        let row = row.insert(txn.conn()).await.expect("a text");
        let yes = a_yes(&txn, row.id).insert(txn.conn()).await;
        yes.expect("a yes");
        txn.commit().await.expect("kept");
        ConsentTextId(row.id)
    }

    async fn never_write(&self, workspace: &Workspace, address: &Address) {
        let txn = self.txn(workspace).await;
        let audiences = audience::Entity::find()
            .filter(audience::Column::WorkspaceId.eq(workspace.id.uuid()))
            .all(txn.conn())
            .await
            .expect("the audiences");
        for audience in audiences {
            let project = ProjectId(audience.project_id);
            let contact = self.somebody(workspace, project, address.as_str()).await;
            self.list.add(contact.id, BlockReason::UnsubscribeAll);
        }
    }

    async fn taken(
        &self,
        workspace: &Workspace,
        audience: AudienceId,
    ) -> Vec<(Address, SignupEvidence)> {
        let mut taken = Vec::new();
        for (event, details) in self.record(workspace, audience).await {
            let details = details.expect("what is known of the visit");
            let asked = ReadContacts {
                project: ProjectId(event.project_id),
                contacts: vec![ContactId(details.contact_id)],
            };
            let read = Contacts::read(&self.people, &call_in(workspace), asked).await;
            let person = read.expect("an answer").remove(0).contact;
            let address = person.address.expect("an address");
            taken.push((address, evidence_of(event, details)));
        }
        taken
    }
}

/// The evidence as it was handed over, put together from the two rows.
fn evidence_of(event: consent_event::Model, details: consent_detail::Model) -> SignupEvidence {
    let id = event.record_id.expect("a record");
    let kind = event.record_kind.expect("its kind");
    let record = ever_pinler_core::record::RecordRef::read(&format!("{kind}:{id}"));
    let text = event.text_id.map(ConsentTextId);
    let agreed = match event.method {
        Some(Method::Tick) => Agreed::Tick {
            text: text.expect("a tick stands beside a text"),
            set_at_start: event.set_at_start.expect("how it came"),
        },
        _ => Agreed::Button { text },
    };
    let page = details.page_host.zip(details.page_path);
    let version = event.record_version.expect("its version");
    SignupEvidence {
        record: record.expect("a record"),
        version: u32::try_from(version).expect("a version"),
        agreed,
        country: details.country,
        visit: Visit {
            ip: details.ip.map(|ip| ip.parse().expect("an ip")),
            user_agent: details.user_agent,
            page: page.map(|(host, path)| format!("https://{host}{path}")),
        },
        marks: serde_json::from_value(details.marks).expect("marks"),
        came_from: details.came_from,
    }
}

macro_rules! suite {
    ($($name:ident => $suite:ident::$part:ident;)+) => {
        $(#[tokio::test]
        async fn $name() {
            for role in ROLES {
                $suite::$part(&ModuleBench::new(role).await).await;
            }
            $suite::$part(&ModuleBench::watched().await).await;
        })+
    };
}

suite! {
    only_somebody_who_agreed_gets_mail => conformance::proving;
    a_proof_ends_when_they_leave => conformance::holding;
    whoever_leaves_stays_out => conformance::leaving;
    an_audience_comes_page_by_page => conformance::listing;
    another_workspace_learns_nothing => conformance::keeping_apart;
    a_form_shows_the_newest_texts => signup_conformance::reading_texts;
    a_sign_up_is_taken_once => signup_conformance::joining;
    whoever_hands_it_over_learns_nothing => signup_conformance::telling_nothing;
    a_refusal_is_about_the_audience => signup_conformance::refusing;
    another_workspace_lets_nobody_in => signup_conformance::keeping_apart;
}
