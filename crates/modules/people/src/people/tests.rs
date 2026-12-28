// SPDX-License-Identifier: Apache-2.0
//! The service on a database, held to the suite of its contract, and what the suite cannot see: people who arrive at the
//! same moment, the limits of a project, what the events say, and an erase that meets somebody who is being added.

use std::sync::Arc;
use std::time::Duration as Wait;

use ever_pinler_core::actor::Actor;
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_core::id::{IdGenerator as _, SystemIds, WorkspaceId};
use ever_pinler_core::name::ModuleId;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_db::testing::{ROLES, Role, TestDatabase};
use ever_pinler_db::{Db, OwnerDb, TenantTxn};
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_module_api::{Module, ServiceRegistrar};
use ever_pinler_people_api::testing::conformance::{self, Bench};
use ever_pinler_people_api::testing::{typed, with_address};
use ever_pinler_people_api::{
    AllowsMail, AskContacts, Basis, ChangeTags, Companies, Contact, Contacts, ContactsAcross,
    EraseContact, Erased, FactId, Facts, FindContact, FindOrCreate, FoundPerson, ListAcross,
    LookFor, MAX_CUSTOM, MAX_PEOPLE, MAX_TAGS, MergeContacts, PersonAcross, PersonField, Profile,
    ReadContacts, Source, SourceKind, TagsChanged, UpdateContact, address_erased, too_many_fields,
};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_test_utils::{TEST_NOW, Transactions, call_in, two_workspaces};
use time::Duration;
use tokio::time::timeout;

use super::*;
use crate::known::tests::hosted;
use crate::{PeopleModule, leave};

mod apart;
mod beside;
mod career;
mod companies;
mod company_changes;
mod duplicates;
mod erased;
mod facts;
mod known_by;
mod left;
mod merged;

struct ModuleBench {
    database: TestDatabase,
    host: TestHost,
    db: Db,
}

impl ModuleBench {
    async fn new(role: Role) -> Self {
        let (database, host) = hosted(role).await;
        let host = host.beside(Scoring);
        Self {
            db: host.context(&PeopleModule).db().clone(),
            database,
            host,
        }
    }

    /// What only the owner of the database may, such as to move a workspace.
    async fn owner(&self) -> OwnerDb {
        self.database.owner().await
    }

    /// Asks for somebody in a transaction of their own.
    async fn person(&self, wanted: FindOrCreate) -> Result<FoundPerson, Problem> {
        let [acme, _] = two_workspaces();
        let txn = self.begin(acme.id).await;
        let people = self.people();
        let found = people.find_or_create(&call_in(&acme), &txn, wanted).await;
        self.keep(txn).await;
        found.expect("an answer")
    }

    async fn tag(&self, change: ChangeTags) -> Result<TagsChanged, Problem> {
        let [acme, _] = two_workspaces();
        let txn = self.begin(acme.id).await;
        let changed = self.people().tag(&call_in(&acme), &txn, change).await;
        self.keep(txn).await;
        changed.expect("an answer")
    }

    async fn known(&self, project: ProjectId, address: &str) -> Option<Contact> {
        let [acme, _] = two_workspaces();
        let whom = LookFor::Address(address.into());
        let wanted = FindContact { project, whom };
        let found = self.people().find(&call_in(&acme), wanted).await;
        found.expect("an answer")
    }

    /// The types of the events so far, without the module in front.
    fn events(&self) -> Vec<String> {
        let events = self.host.events().into_iter();
        let names = events.map(|event| event.event_type.as_str().replace("people.", ""));
        names.collect()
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
    fn people(&self) -> Arc<dyn Contacts> {
        self.host.service::<dyn Contacts>(&PeopleModule)
    }

    fn facts(&self) -> Arc<dyn Facts> {
        self.host.service::<dyn Facts>(&PeopleModule)
    }

    fn across(&self) -> Arc<dyn ContactsAcross> {
        Arc::new(NotBuilt)
    }

    fn companies(&self) -> Arc<dyn Companies> {
        self.host.service::<dyn Companies>(&PeopleModule)
    }

    async fn add_project(&self, _: &Workspace) -> ProjectId {
        ProjectId(SystemIds.next())
    }
}

/// The module whose fields the suite writes.
struct Scoring;

impl Module for Scoring {
    fn id(&self) -> ModuleId {
        ModuleId::from_static("scoring")
    }

    fn manifest(&self) -> Manifest {
        let summary = "How well somebody fits.";
        Manifest::module(self.id(), "Scoring", summary, Version::new(0, 1, 0))
            .declares::<PersonField>()
    }

    fn services(&self, registrar: &mut ServiceRegistrar) {
        for field in conformance::fields() {
            registrar.says(field);
        }
    }
}

/// The services this module does not have yet. Of the one for owners it can erase what its own tables hold.
struct NotBuilt;

fn not_built<T>() -> Answer<T> {
    Err(CallError::permanent("not_built", "no such service yet"))
}

#[async_trait]
impl ContactsAcross for NotBuilt {
    async fn list(&self, _: &Call, _: ListAcross) -> Answer<Vec<PersonAcross>> {
        not_built()
    }

    async fn erase(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        wanted: EraseContact,
    ) -> Answer<Result<Erased, Problem>> {
        let txn = TenantTxn::of_caller(transaction).expect("a transaction of a workspace");
        let workspace = call.scope()?.workspace();
        let erased = leave::erase(txn, workspace, wanted.contact, wanted.project).await;
        Ok(Ok(erased.expect("an erase")))
    }
}

macro_rules! suite {
    ($($name:ident => $part:ident;)+) => {
        $(#[tokio::test]
        async fn $name() {
            for role in ROLES {
                conformance::$part(&ModuleBench::new(role).await).await;
            }
        })+
    };
}

suite! {
    one_address_is_one_person => finding;
    a_new_detail_fills_an_empty_place => filling;
    what_is_undone_did_not_happen => undoing;
    what_is_not_kept_is_refused => refusing;
    a_change_leaves_the_id_as_it_is => changing;
    tags_are_given_and_taken => tagging;
    two_become_one => merging;
    a_send_learns_what_it_needs => sending;
    every_name_leads_to_everybody_it_is_of => knowing_every_name;
    each_question_has_its_answer => answering_in_order;
    a_transaction_knows_whom_it_made => knowing_whom_it_just_made;
    a_letter_needs_a_place_that_allows_it => proving;
    a_newer_fact_stands => noting;
    what_no_part_declares_is_refused => refusing_facts;
    two_who_become_one_keep_their_facts => keeping_facts;
    one_site_is_one_company => finding_companies;
    a_company_has_facts_of_its_own => knowing_companies;
    a_company_keeps_so_many_facts => keeping_company_facts;
}

fn a_project() -> ProjectId {
    ProjectId(SystemIds.next())
}

fn a_page(at_hour: i64) -> Source {
    Source {
        kind: SourceKind::Page,
        place: "https://example.com/team".to_owned(),
        host: Some("example.com".to_owned()),
        at: TEST_NOW + Duration::hours(at_hour),
        basis: Basis::BusinessContact,
        allows_mail: AllowsMail::Yes,
    }
}

#[tokio::test]
async fn twenty_at_once_with_one_address_are_one_person() {
    let bench = Arc::new(ModuleBench::new(Role::Runtime).await);
    let boats = a_project();
    let calls = (0..20).map(|_| {
        let bench = Arc::clone(&bench);
        tokio::spawn(async move { bench.person(with_address(boats, "ada@example.com")).await })
    });
    let mut found = Vec::new();
    for call in calls.collect::<Vec<_>>() {
        found.push(call.await.expect("it ended").expect("a person"));
    }
    let new_here = found.iter().filter(|one| one.new_here).count();
    assert_eq!(new_here, 1);
    assert!(found.iter().all(|one| one.contact == found[0].contact));
    assert_eq!(bench.events(), ["contact.created.v1"]);
}

#[tokio::test]
async fn two_projects_add_somebody_at_once_and_neither_waits_for_the_other() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let [acme, _] = two_workspaces();
    let call = call_in(&acme);
    let (boats, tools) = (a_project(), a_project());
    // The workspace has its key and an id for her, and nobody of the two projects knows her yet.
    let elsewhere = bench.person(with_address(a_project(), "ada@example.com"));
    let elsewhere = elsewhere.await.expect("a person");

    let first = bench.begin(acme.id).await;
    let people = bench.people();
    let wanted = with_address(boats, "ada@example.com");
    let here = people.find_or_create(&call, &first, wanted).await;
    let here = here.expect("an answer").expect("a person");
    let there = bench.person(with_address(tools, "ada@example.com"));
    let there = timeout(Wait::from_secs(20), there).await;
    let there = there.expect("it does not wait").expect("a person");
    bench.keep(first).await;
    assert!(here.new_here && there.new_here);
    assert_eq!(here.contact.id, elsewhere.contact.id);
    assert_eq!(there.contact.id, elsewhere.contact.id);
}

/// The order matters: what is written first is what the other one waits for.
#[tokio::test]
async fn somebody_who_is_being_added_does_not_outlive_their_erase() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let [acme, _] = two_workspaces();
    let call = call_in(&acme);
    let (boats, tools) = (a_project(), a_project());
    let known = bench.person(with_address(boats, "ada@example.com")).await;
    let id = known.expect("a person").contact.id;

    let adding = bench.begin(acme.id).await;
    let people = bench.people();
    let wanted = with_address(tools, "ada@example.com");
    let added = people.find_or_create(&call, &adding, wanted).await;
    added.expect("an answer").expect("a person");
    let erasing = bench.begin(acme.id).await;
    {
        let erased = leave::erase(&erasing, acme.id, id, None);
        tokio::pin!(erased);
        let too_early = timeout(Wait::from_millis(300), &mut erased).await;
        too_early.expect_err("it waits for whoever adds her");
        bench.keep(adding).await;
        erased.await.expect("an erase");
    }

    // Whoever adds her now waits for the erase and finds her gone.
    let late = bench.begin(acme.id).await;
    let wanted = with_address(tools, "ada@example.com");
    let refused = {
        let late_answer = people.find_or_create(&call, &late, wanted);
        tokio::pin!(late_answer);
        let too_early = timeout(Wait::from_millis(300), &mut late_answer).await;
        too_early.expect_err("it waits for the erase");
        bench.keep(erasing).await;
        late_answer.await
    };
    let was_refused = matches!(&refused, Err(_) | Ok(Err(_)));
    assert!(was_refused, "{refused:?}");
    bench.undo(late).await;

    for project in [boats, tools] {
        assert_eq!(bench.known(project, "ada@example.com").await, None);
    }
    let again = bench.person(with_address(tools, "ada@example.com")).await;
    assert_eq!(again, Err(address_erased()));
    let txn = bench.begin(acme.id).await;
    let sources = source::Entity::find().all(txn.conn()).await;
    assert!(sources.expect("an answer").is_empty(), "nothing is left");
    let left = person::Entity::find().all(txn.conn()).await;
    assert!(left.expect("an answer").is_empty(), "nobody is left");
}

#[tokio::test]
async fn an_erased_login_does_not_come_back() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let [acme, _] = two_workspaces();
    let mut wanted = with_address(a_project(), "");
    wanted.whom = ever_pinler_people_api::Whom::Elsewhere(ever_pinler_people_api::Elsewhere {
        host: "code.example.com".to_owned(),
        login: "ada".to_owned(),
        link: "https://code.example.com/ada".to_owned(),
    });
    let id = bench
        .person(wanted.clone())
        .await
        .expect("a person")
        .contact
        .id;
    let txn = bench.begin(acme.id).await;
    let erased = leave::erase(&txn, acme.id, id, None).await;
    erased.expect("an erase");
    bench.keep(txn).await;
    assert_eq!(bench.person(wanted).await, Err(address_erased()));
}

/// What a project removed and nobody erased is there again, as it was.
#[tokio::test]
async fn somebody_who_was_removed_comes_back_when_they_are_added() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let [acme, _] = two_workspaces();
    let boats = a_project();
    let mut wanted = with_address(boats, "ada@example.com");
    wanted.profile.first_name = Some("Ada".to_owned());
    bench.person(wanted).await.expect("a person");
    let txn = bench.begin(acme.id).await;
    let removed = person::Entity::update_many()
        .col_expr(person::Column::RemovedAt, Expr::value(TEST_NOW))
        .exec(txn.conn());
    removed.await.expect("removed");
    bench.keep(txn).await;
    assert_eq!(bench.known(boats, "ada@example.com").await, None);
    let back = bench.person(with_address(boats, "ada@example.com")).await;
    let back = back.expect("a person").contact;
    assert_eq!(back.profile.first_name.as_deref(), Some("Ada"));
    assert_eq!(bench.known(boats, "ada@example.com").await, Some(back));
}

#[tokio::test]
async fn of_too_many_places_the_oldest_without_an_address_goes_first() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let [acme, _] = two_workspaces();
    let boats = a_project();
    let mut wanted = with_address(boats, "ada@example.com");
    wanted.source = a_page(0);
    let id = bench
        .person(wanted.clone())
        .await
        .expect("a person")
        .contact
        .id;
    let mut noted = UpdateContact {
        project: boats,
        contact: id,
        changes: Profile::default(),
        address: None,
        source: None,
        actor: Actor::LocalOwner,
    };
    let (people, call) = (bench.people(), call_in(&acme));
    for hour in 1..=2 {
        noted.source = Some(a_page(hour));
        let txn = bench.begin(acme.id).await;
        let updated = people.update(&call, &txn, noted.clone());
        updated.await.expect("an answer").expect("a person");
        bench.keep(txn).await;
    }
    for hour in 3..=51 {
        wanted.source = a_page(hour);
        bench.person(wanted.clone()).await.expect("a person");
    }
    let ada = bench.known(boats, "ada@example.com").await.expect("Ada");
    let hours = ada
        .sources
        .iter()
        .map(|one| (one.source.at - TEST_NOW).whole_hours());
    let expected: Vec<i64> = std::iter::once(0).chain(3..=51).collect();
    assert_eq!(hours.collect::<Vec<i64>>(), expected);
}

#[tokio::test]
async fn two_at_once_do_not_give_a_project_too_many_fields() {
    let bench = Arc::new(ModuleBench::new(Role::Runtime).await);
    let boats = a_project();
    let asks = ["ada@example.com", "tom@example.com"].map(|address| {
        let mut wanted = with_address(boats, address);
        let names = (0..MAX_CUSTOM * 3 / 5).map(|one| format!("{}_{one}", &address[..3]));
        wanted.profile.custom = names.map(|name| (name, "x".to_owned())).collect();
        let bench = Arc::clone(&bench);
        tokio::spawn(async move {
            let [acme, _] = two_workspaces();
            let txn = bench.begin(acme.id).await;
            let people = bench.people();
            let found = people.find_or_create(&call_in(&acme), &txn, wanted).await;
            match &found {
                Ok(Ok(_)) => bench.keep(txn).await,
                _ => bench.undo(txn).await,
            }
            found
        })
    });
    let mut added = 0;
    for ask in asks {
        match ask.await.expect("it ended") {
            Ok(Ok(_)) => added += 1,
            Ok(Err(refused)) => assert_eq!(refused, too_many_fields()),
            Err(overtaken) => assert_eq!(overtaken.code, "database"),
        }
    }
    assert_eq!(added, 1);
}

fn tags(project: ProjectId, contacts: &[ContactId], add: &[String]) -> ChangeTags {
    ChangeTags {
        project,
        contacts: contacts.to_vec(),
        add: add.to_vec(),
        take_off: Vec::new(),
        actor: Actor::LocalOwner,
    }
}

#[tokio::test]
async fn a_project_has_at_most_so_many_tags() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let boats = a_project();
    let mut last = None;
    for person in 0..tags::MOST_IN_PROJECT / MAX_TAGS {
        let address = format!("person-{person}@example.com");
        let found = bench.person(with_address(boats, &address)).await;
        let id = found.expect("a person").contact.id;
        let own: Vec<String> = (0..MAX_TAGS).map(|tag| format!("{person}-{tag}")).collect();
        let changed = bench.tag(tags(boats, &[id], &own)).await;
        assert_eq!(changed, Ok(TagsChanged { changed: 1 }));
        last = Some(id);
    }
    let found = bench.person(with_address(boats, "new@example.com")).await;
    let new = found.expect("a person").contact.id;
    let refused = bench
        .tag(tags(boats, &[new], &["one more".to_owned()]))
        .await;
    let refused = refused.expect_err("no place");
    let sentence = "would give the project more than 500 tags";
    assert_eq!(refused.errors[0].message, sentence);
    let known = bench.tag(tags(boats, &[new], &["0-0".to_owned()])).await;
    assert_eq!(known, Ok(TagsChanged { changed: 1 }), "one that is there");
    let full = bench
        .tag(tags(boats, last.as_slice(), &["0-0".to_owned()]))
        .await;
    assert!(full.is_err(), "somebody with so many gets no more");
}

/// Two ids of one person count once, and as many people as a call may name are read and tagged in one go.
#[tokio::test]
async fn five_hundred_people_are_answered_at_once() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let [acme, _] = two_workspaces();
    let boats = a_project();
    let txn = bench.begin(acme.id).await;
    let people = bench.people();
    let mut ids = Vec::new();
    for person in 0..MAX_PEOPLE {
        let wanted = with_address(boats, &format!("person-{person}@example.com"));
        let found = people.find_or_create(&call_in(&acme), &txn, wanted).await;
        ids.push(found.expect("an answer").expect("a person").contact.id);
    }
    bench.keep(txn).await;
    let changed = bench.tag(tags(boats, &ids, &["News".to_owned()])).await;
    assert_eq!(changed, Ok(TagsChanged { changed: 500 }));
    let wanted = AskContacts {
        project: boats,
        contacts: ids.clone(),
    };
    let found = people.to_send(&call_in(&acme), wanted).await;
    let asked = found.expect("an answer").into_iter().map(|one| one.asked);
    assert_eq!(
        asked.collect::<Vec<_>>(),
        ids,
        "in the order of the question"
    );
}

#[tokio::test]
async fn the_events_say_who_changed_and_nothing_about_them() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let [acme, _] = two_workspaces();
    let call = call_in(&acme);
    let boats = a_project();
    let ada = bench.person(with_address(boats, "ada@example.com")).await;
    let ada = ada.expect("a person").contact.id;
    let mut wanted = with_address(boats, "ada@example.com");
    bench.person(wanted.clone()).await.expect("nothing new");
    wanted.profile.first_name = Some("Ada".to_owned());
    wanted.profile.phone = Some("+49 30 5550100".to_owned());
    bench.person(wanted).await.expect("a person");
    bench
        .tag(tags(boats, &[ada], &["Press".to_owned()]))
        .await
        .expect("a tag");
    let tom = bench.person(with_address(boats, "tom@example.com")).await;
    let tom = tom.expect("a person").contact.id;
    let txn = bench.begin(acme.id).await;
    let merge = MergeContacts {
        project: boats,
        stays: tom,
        goes: ada,
        actor: Actor::LocalOwner,
    };
    let merged = bench.people().merge(&call, &txn, merge).await;
    merged.expect("an answer").expect("one person");
    bench.keep(txn).await;

    let expected = [
        "contact.created.v1",
        "contact.updated.v1",
        "contact.updated.v1",
        "tag.added.v1",
        "contact.created.v1",
        "contact.merged.v1",
    ];
    assert_eq!(bench.events(), expected);
    let events = bench.host.events();
    assert_eq!(
        events[1].data["parts"],
        serde_json::json!(["name", "phone"])
    );
    assert_eq!(events[2].data["parts"], serde_json::json!(["tags"]));
    let text = serde_json::to_string(&events).expect("JSON");
    for word in ["example.com", "Ada", "5550100", "Press"] {
        assert!(!text.contains(word), "{word} in {text}");
    }
}

/// A crowd of ids is a mistake of the caller. A crowd of one person under two ids is not.
#[tokio::test]
async fn one_person_under_two_ids_is_tagged_once() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let [acme, _] = two_workspaces();
    let boats = a_project();
    let ada = bench.person(with_address(boats, "ada@example.com")).await;
    let ada = ada.expect("a person").contact.id;
    let txn = bench.begin(acme.id).await;
    let moved = UpdateContact {
        project: boats,
        contact: ada,
        changes: Profile::default(),
        address: Some("ada@boats.example.com".into()),
        source: Some(typed()),
        actor: Actor::LocalOwner,
    };
    let moved = bench.people().update(&call_in(&acme), &txn, moved).await;
    let also = moved.expect("an answer").expect("a person").also[0];
    bench.keep(txn).await;
    let changed = bench
        .tag(tags(boats, &[also, ada], &["News".to_owned()]))
        .await;
    assert_eq!(changed, Ok(TagsChanged { changed: 1 }));
    let wanted = ReadContacts {
        project: boats,
        contacts: vec![also, ada],
    };
    let read = bench.people().read(&call_in(&acme), wanted).await;
    let read = read.expect("an answer");
    assert_eq!(read[0].contact, read[1].contact);
    assert_eq!(read[0].contact.tags, ["News"]);
}
