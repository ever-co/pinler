// SPDX-License-Identifier: Apache-2.0
//! What every implementation of this contract holds to. The module and the fake run the same suite:
//!
//! ```ignore
//! #[tokio::test]
//! async fn one_address_is_one_person() {
//!     conformance::finding(&ModuleBench::new().await).await;
//! }
//! ```
//!
//! Each function wants a bench of its own, without any person, on which `scoring` declared the [`fields`] of this suite.

mod apart;
mod companies;
mod knowing;
mod known_by;

use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract::Call;
use ever_pinler_core::name::ModuleId;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::problem::Problem;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{TEST_NOW, Transactions, call_in, two_workspaces};
use time::Duration;

pub use apart::keeping_apart;
pub use companies::{finding_companies, keeping_company_facts, knowing_companies};
pub use knowing::{
    erasing, erasing_every_id, fields, keeping_facts, listing, noting, refusing_facts,
};
pub use known_by::{answering_in_order, knowing_every_name, knowing_whom_it_just_made};

use super::{typed, with_address};
use crate::address_rules::hosts;
use crate::{
    AllowsMail, AskContacts, Basis, ChangeTags, Companies, Contact, ContactId, Contacts,
    ContactsAcross, Elsewhere, Facts, FillRule, FindContact, FindOrCreate, FoundPerson, LookFor,
    MAX_CUSTOM, MAX_IDS, MAX_TAGS, MergeContacts, OneContact, OutreachProof, Profile, ReadContacts,
    Source, SourceKind, ToSend, UpdateContact, Whom, address_erased, address_not_kept, no_source,
    person_not_found, same_person, source_forbids, too_many_fields, too_many_tags,
};

const INES: &str = "ines.marti@example.com";
const TOM: &str = "tom.berg@example.com";

/// What a suite needs of the thing it tests: its service, and what stands around it.
#[async_trait]
pub trait Bench: Transactions {
    /// The service under test.
    fn people(&self) -> Arc<dyn Contacts>;

    /// What the parts know, of the same people.
    fn facts(&self) -> Arc<dyn Facts>;

    /// The same people for the owners.
    fn across(&self) -> Arc<dyn ContactsAcross>;

    /// The companies of the same projects.
    fn companies(&self) -> Arc<dyn Companies>;

    /// Makes a project in this workspace, and the workspace when it is not there.
    async fn add_project(&self, workspace: &Workspace) -> ProjectId;
}

/// Two projects of Acme and one of Birch, with what the steps below need.
struct Desk<'a, B> {
    bench: &'a B,
    people: Arc<dyn Contacts>,
    facts: Arc<dyn Facts>,
    across: Arc<dyn ContactsAcross>,
    companies: Arc<dyn Companies>,
    acme: Workspace,
    birch: Workspace,
    boats: ProjectId,
    tools: ProjectId,
    /// A project of the other workspace.
    theirs: ProjectId,
    call: Call,
}

impl<'a, B: Bench> Desk<'a, B> {
    async fn new(bench: &'a B) -> Self {
        let [acme, birch] = two_workspaces();
        Self {
            bench,
            people: bench.people(),
            facts: bench.facts(),
            across: bench.across(),
            companies: bench.companies(),
            boats: bench.add_project(&acme).await,
            tools: bench.add_project(&acme).await,
            theirs: bench.add_project(&birch).await,
            call: call_in(&acme),
            acme,
            birch,
        }
    }

    async fn asked_for(&self, wanted: FindOrCreate) -> Result<FoundPerson, Problem> {
        let transaction = self.bench.begin(self.acme.id).await;
        let people = &self.people;
        let found = people
            .find_or_create(&self.call, &transaction, wanted)
            .await;
        self.bench.keep(transaction).await;
        found.expect("an answer")
    }

    async fn person(&self, wanted: FindOrCreate) -> Contact {
        self.asked_for(wanted).await.expect("a person").contact
    }

    async fn find(&self, project: ProjectId, whom: LookFor) -> Option<Contact> {
        let wanted = FindContact { project, whom };
        let found = self.people.find(&self.call, wanted).await;
        found.expect("an answer")
    }

    async fn by_address(&self, project: ProjectId, address: &str) -> Option<Contact> {
        self.find(project, LookFor::Address(address.into())).await
    }

    async fn read(&self, project: ProjectId, contacts: &[ContactId]) -> Vec<Contact> {
        let wanted = ReadContacts {
            project,
            contacts: contacts.to_vec(),
        };
        let found = self.people.read(&self.call, wanted).await;
        let found = found.expect("an answer").into_iter();
        found.map(|one| one.contact).collect()
    }

    /// Gives somebody another address in a project, as whoever knows it from a call.
    async fn give(&self, project: ProjectId, contact: ContactId, address: &str) -> Contact {
        let given = UpdateContact {
            project,
            address: Some(address.into()),
            source: Some(typed()),
            ..self.change_of(contact)
        };
        self.update(given).await.expect("a new address")
    }

    async fn update(&self, update: UpdateContact) -> Result<Contact, Problem> {
        let transaction = self.bench.begin(self.acme.id).await;
        let updated = self.people.update(&self.call, &transaction, update).await;
        self.bench.keep(transaction).await;
        updated.expect("an answer")
    }

    async fn tag(&self, change: ChangeTags) -> Result<u32, Problem> {
        let transaction = self.bench.begin(self.acme.id).await;
        let changed = self.people.tag(&self.call, &transaction, change).await;
        self.bench.keep(transaction).await;
        changed.expect("an answer").map(|one| one.changed)
    }

    async fn merge(&self, stays: ContactId, goes: ContactId) -> Result<Contact, Problem> {
        let transaction = self.bench.begin(self.acme.id).await;
        let merge = MergeContacts {
            project: self.boats,
            stays,
            goes,
            actor: Actor::LocalOwner,
        };
        let merged = self.people.merge(&self.call, &transaction, merge).await;
        self.bench.keep(transaction).await;
        merged.expect("an answer")
    }

    async fn to_send(&self, contacts: &[ContactId]) -> Vec<ToSend> {
        let wanted = AskContacts {
            project: self.boats,
            contacts: contacts.to_vec(),
        };
        let found = self.people.to_send(&self.call, wanted).await;
        found.expect("an answer")
    }

    async fn proof(&self, contact: ContactId) -> Result<OutreachProof, Problem> {
        let wanted = OneContact {
            project: self.boats,
            contact,
        };
        let proof = self.people.outreach_proof(&self.call, wanted).await;
        proof.expect("an answer")
    }

    fn tags(&self, contacts: &[ContactId], add: &[&str], take_off: &[&str]) -> ChangeTags {
        let texts = |tags: &[&str]| tags.iter().map(|tag| (*tag).to_owned()).collect();
        ChangeTags {
            project: self.boats,
            contacts: contacts.to_vec(),
            add: texts(add),
            take_off: texts(take_off),
            actor: Actor::LocalOwner,
        }
    }

    fn change_of(&self, contact: ContactId) -> UpdateContact {
        UpdateContact {
            project: self.boats,
            contact,
            changes: Profile::default(),
            address: None,
            source: None,
            actor: Actor::LocalOwner,
        }
    }
}

fn named(first_name: &str) -> Profile {
    Profile {
        first_name: Some(first_name.to_owned()),
        ..Profile::default()
    }
}

/// A page somebody read, whose rules say this about mail.
fn page(host: &str, allows_mail: AllowsMail) -> Source {
    Source {
        kind: SourceKind::Page,
        place: format!("https://{host}/contact"),
        host: Some(host.to_owned()),
        basis: Basis::BusinessContact,
        allows_mail,
        ..typed()
    }
}

fn signed_up() -> Source {
    Source {
        kind: SourceKind::SignedUp,
        place: "https://acme.example.com/news".to_owned(),
        basis: Basis::Consent,
        ..typed()
    }
}

fn ada() -> Elsewhere {
    Elsewhere {
        host: "github.com".to_owned(),
        login: "ada-test".to_owned(),
        link: "https://github.com/ada-test".to_owned(),
    }
}

fn login(host: &str, login: &str) -> LookFor {
    LookFor::Login {
        host: host.to_owned(),
        login: login.to_owned(),
    }
}

/// Everything about a person but their id, as two projects compare it.
fn without_id(mut contact: Contact) -> Contact {
    contact.id = ContactId(uuid::Uuid::nil());
    contact.known_since = TEST_NOW;
    contact.changed_at = TEST_NOW;
    contact
}

/// One address is one person, and so is one login. Nothing in an answer says that another project knew them.
pub async fn finding(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let mut wanted = with_address(desk.boats, INES);
    wanted.profile = named("Ines");
    let first = desk.asked_for(wanted.clone()).await.expect("a person");
    assert!(first.new_here, "nobody knew them here");
    let id = first.contact.id;
    assert_eq!(id.0.get_version_num(), 4, "an id holds no time");
    wanted.whom = Whom::Address(format!(" {} ", INES.to_uppercase()).as_str().into());
    let again = desk.asked_for(wanted).await.expect("a person");
    assert_eq!(again.contact, first.contact, "the same address");
    assert!(!again.new_here, "they are known now");

    let elsewhere = desk.asked_for(with_address(desk.tools, INES)).await;
    let elsewhere = elsewhere.expect("a person");
    assert!(elsewhere.new_here, "this project did not know them");
    assert_eq!(elsewhere.contact.id, id, "one person of the workspace");
    let stranger = desk.asked_for(with_address(desk.tools, TOM)).await;
    let stranger = stranger.expect("a person");
    let mut like_ines = without_id(stranger.contact);
    like_ines.address.clone_from(&elsewhere.contact.address);
    assert_eq!(without_id(elsewhere.contact), like_ines, "told nothing");
    assert_eq!(stranger.new_here, elsewhere.new_here);

    let mut by_login = with_address(desk.boats, INES);
    by_login.whom = Whom::Elsewhere(ada());
    by_login.source = page("github.com", AllowsMail::No);
    let there = desk.person(by_login.clone()).await;
    assert_eq!((&there.address, &there.elsewhere), (&None, &vec![ada()]));
    assert_ne!(there.id, id);
    by_login.whom = Whom::Elsewhere(Elsewhere {
        login: "Ada-Test".to_owned(),
        ..ada()
    });
    assert_eq!(desk.person(by_login).await.id, there.id, "the same login");
    let found = desk.find(desk.boats, login("GitHub.com", "ADA-test")).await;
    assert_eq!(found.map(|one| one.id), Some(there.id));
    assert_eq!(
        desk.find(desk.tools, login("github.com", "ada-test")).await,
        None
    );
    assert_eq!(desk.by_address(desk.boats, "no address").await, None);
}

/// A new detail fills an empty place, and takes a filled one only when it is told to. Every source is kept.
pub async fn filling(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let mut wanted = with_address(desk.boats, INES);
    wanted.profile = named("Ines");
    desk.person(wanted.clone()).await;
    wanted.profile = Profile {
        last_name: Some("Marti".to_owned()),
        custom: [("plan".to_owned(), "small".to_owned())].into(),
        ..named("Agnes")
    };
    wanted.source = signed_up();
    let filled = desk.person(wanted.clone()).await;
    assert_eq!(filled.profile.name().as_deref(), Some("Ines Marti"));
    assert_eq!(filled.sources.len(), 2, "both sources");
    assert!(filled.sources.iter().all(|one| one.brought_address));
    wanted.fill = FillRule::Overwrite;
    wanted.profile = Profile {
        last_name: Some(" ".to_owned()),
        custom: [("plan".to_owned(), "large".to_owned())].into(),
        ..named("Agnes")
    };
    let written = desk.person(wanted.clone()).await;
    assert_eq!(written.profile.name().as_deref(), Some("Agnes Marti"));
    assert_eq!(written.profile.custom["plan"], "large");
    assert_eq!(written.sources.len(), 2, "the same source once");

    let fields = (1..=MAX_CUSTOM).map(|one| (format!("field_{one}"), "x".to_owned()));
    wanted.whom = Whom::Address(TOM.into());
    wanted.profile.custom = fields.collect();
    let refused = desk.asked_for(wanted.clone()).await;
    assert_eq!(refused, Err(too_many_fields()), "with the field of Ines");
    assert_eq!(desk.by_address(desk.boats, TOM).await, None);
    wanted.profile.custom.pop_last();
    desk.person(wanted).await;
}

/// What happens in a transaction that is undone did not happen.
pub async fn undoing(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let transaction = bench.begin(desk.acme.id).await;
    let wanted = with_address(desk.boats, INES);
    let people = &desk.people;
    let made = people
        .find_or_create(&desk.call, &transaction, wanted)
        .await;
    made.expect("an answer").expect("a person");
    bench.undo(transaction).await;
    assert_eq!(desk.by_address(desk.boats, INES).await, None);
}

/// An address of a host of source code is not kept, and an erased one only comes back by a sign-up.
pub async fn refusing(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let mut wanted = with_address(desk.boats, "ines");
    let refused = desk
        .asked_for(wanted.clone())
        .await
        .expect_err("no address");
    assert_eq!(refused.message, "Check the details of this person.");
    assert_eq!(refused.errors[0].message, "must be an e-mail address");
    for host in hosts() {
        wanted.whom = Whom::Address(INES.into());
        wanted.source = page(&host.host, AllowsMail::Yes);
        let refused = desk.asked_for(wanted.clone()).await;
        assert_eq!(refused, Err(address_not_kept()), "read at {}", host.host);
        for domain in &host.gives {
            wanted.whom = Whom::Address(format!("ines@{domain}").as_str().into());
            wanted.source = signed_up();
            let refused = desk.asked_for(wanted.clone()).await;
            assert_eq!(refused, Err(address_not_kept()), "given by {domain}");
        }
    }
    wanted.whom = Whom::Elsewhere(ada());
    wanted.source = page("github.com", AllowsMail::No);
    wanted.profile.note = Some(format!("write to {INES}"));
    let refused = desk.asked_for(wanted.clone()).await;
    assert_eq!(refused, Err(address_not_kept()), "in a note");
    wanted.profile = Profile::default();
    let ada = desk.person(wanted.clone()).await;
    let mut by_mail = desk.change_of(ada.id);
    by_mail.address = Some(INES.into());
    by_mail.source = Some(page("github.com", AllowsMail::Yes));
    assert_eq!(desk.update(by_mail).await, Err(address_not_kept()));

    let tom = desk.person(with_address(desk.boats, TOM)).await;
    desk.person(with_address(desk.tools, TOM)).await;
    desk.erase(tom.id, None).await;
    assert_eq!(desk.by_address(desk.boats, TOM).await, None);
    assert_eq!(desk.by_address(desk.tools, TOM).await, None);
    let mut back = with_address(desk.boats, TOM);
    let mut by_mail = desk.change_of(ada.id);
    by_mail.address = Some(TOM.into());
    by_mail.source = Some(typed());
    assert_eq!(desk.update(by_mail).await, Err(address_erased()));
    assert_eq!(desk.asked_for(back.clone()).await, Err(address_erased()));
    back.source = signed_up();
    let back = desk.asked_for(back).await.expect("they signed up");
    assert!(
        back.new_here && back.contact.id != tom.id,
        "they start anew"
    );
    desk.person(with_address(desk.boats, TOM)).await;
}

/// An update changes what it names and nothing else. A new address leaves the id as it is.
pub async fn changing(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let mut wanted = with_address(desk.boats, INES);
    wanted.profile = Profile {
        last_name: Some("Marti".to_owned()),
        ..named("Ines")
    };
    let ines = desk.person(wanted.clone()).await;
    wanted.project = desk.tools;
    let elsewhere = desk.person(wanted).await;
    let mut update = desk.change_of(ines.id);
    update.changes.last_name = Some(String::new());
    let updated = desk.update(update).await.expect("a person");
    assert_eq!(updated.profile, named("Ines"), "only the last name went");
    assert_eq!(desk.read(desk.tools, &[ines.id]).await, [elsewhere]);

    let tom = desk.person(with_address(desk.boats, TOM)).await;
    let mut taken = desk.change_of(tom.id);
    taken.address = Some(INES.into());
    taken.source = Some(typed());
    let refused = desk.update(taken).await.expect_err("Ines has it");
    let sentence = "Ines has this address here. Merge the two instead.";
    assert_eq!(
        (&*refused.code, &*refused.message),
        ("address_taken", sentence)
    );
    assert_eq!(refused.more["contact"], ines.id.to_string());

    let mut moved = desk.change_of(ines.id);
    moved.address = Some("ines@boats.example.com".into());
    moved.source = Some(signed_up());
    let moved = desk.update(moved).await.expect("a new address");
    assert_eq!(moved.id, ines.id, "the id stays");
    assert_eq!(moved.also.len(), 1, "the id behind the new address");
    let told: Vec<bool> = moved
        .sources
        .iter()
        .map(|one| one.brought_address)
        .collect();
    assert_eq!(told, [false, true], "only the new source speaks for it");
    for address in [INES, "ines@boats.example.com"] {
        let found = desk.by_address(desk.boats, address).await;
        assert_eq!(found.map(|one| one.id), Some(ines.id), "{address}");
    }
    let there = desk.by_address(desk.tools, "ines@boats.example.com").await;
    assert_eq!(there, None, "another project hears nothing of it");
    let unknown = desk
        .asked_for(with_address(desk.tools, "ines@boats.example.com"))
        .await;
    assert!(unknown.expect("a person").new_here, "nor when it asks");

    let mut foreign = desk.change_of(ines.id);
    foreign.project = desk.bench.add_project(&desk.acme).await;
    assert_eq!(desk.update(foreign).await, Err(person_not_found()));
    let mut alone = desk.change_of(ines.id);
    alone.actor = Actor::Module(ModuleId::from_static("scoring"));
    let transaction = bench.begin(desk.acme.id).await;
    let answer = desk.people.update(&desk.call, &transaction, alone).await;
    assert!(answer.is_err(), "nobody changes a person on their own");
    bench.undo(transaction).await;
}

/// Tags are given and taken, once each, and nobody gets more than fit.
pub async fn tagging(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let ines = desk.person(with_address(desk.boats, INES)).await.id;
    let tom = desk.person(with_address(desk.boats, TOM)).await.id;
    let other = with_address(desk.tools, "sam@example.com");
    let sam = desk.person(other).await.id;
    let everybody = [ines, tom, sam];
    let changed = desk
        .tag(desk.tags(&everybody, &["Press", "news"], &[]))
        .await;
    assert_eq!(changed, Ok(2), "one is not in this project");
    let changed = desk.tag(desk.tags(&[ines], &["PRESS"], &["News"])).await;
    assert_eq!(changed, Ok(1));
    let changed = desk.tag(desk.tags(&[ines], &["press"], &["none"])).await;
    assert_eq!(changed, Ok(0), "nothing new");
    let read = desk.read(desk.boats, &everybody).await;
    let tags: Vec<Vec<String>> = read.into_iter().map(|one| one.tags).collect();
    assert_eq!(tags, [vec!["Press"], vec!["news", "Press"]]);

    let many: Vec<String> = (1..MAX_TAGS).map(|one| format!("tag {one}")).collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    assert_eq!(
        desk.tag(desk.tags(&[ines], &many, &[])).await,
        Ok(1),
        "full"
    );
    let refused = desk.tag(desk.tags(&[tom, ines], &["one more"], &[])).await;
    assert_eq!(refused, Err(too_many_tags()));
    let untouched = desk.read(desk.boats, &[tom]).await.remove(0);
    assert_eq!(untouched.tags, ["news", "Press"], "nobody got it");
}

/// Two become one in their project, and both ids answer with the one who stayed.
pub async fn merging(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let mut wanted = with_address(desk.boats, INES);
    wanted.profile = named("Ines");
    let ines = desk.person(wanted).await;
    let mut wanted = with_address(desk.boats, TOM);
    wanted.profile = Profile {
        company: Some("Cedar Tools".to_owned()),
        ..named("Tom")
    };
    wanted.source = signed_up();
    let tom = desk.person(wanted).await;
    desk.person(with_address(desk.tools, TOM)).await;
    for (who, tag) in [(ines.id, "News"), (tom.id, "Press")] {
        desk.tag(desk.tags(&[who], &[tag], &[]))
            .await
            .expect("a tag");
    }
    assert_eq!(desk.merge(ines.id, ines.id).await, Err(same_person()));
    let nobody = ContactId(uuid::Uuid::nil());
    assert_eq!(desk.merge(ines.id, nobody).await, Err(person_not_found()));

    let merged = desk.merge(ines.id, tom.id).await.expect("one person");
    assert_eq!((merged.id, &merged.also), (ines.id, &vec![tom.id]));
    assert_eq!(merged.address, ines.address, "of the one who stays");
    assert_eq!(merged.profile.first_name.as_deref(), Some("Ines"));
    assert_eq!(merged.profile.company.as_deref(), Some("Cedar Tools"));
    assert_eq!(merged.tags, ["News", "Press"]);
    assert_eq!(merged.sources.len(), 2);
    let speaks = merged.sources.iter().find(|one| one.source == signed_up());
    assert!(
        !speaks.expect("the source of Tom").brought_address,
        "it brought another address"
    );
    assert_eq!(merged.known_since, ines.known_since);
    assert_eq!(desk.merge(ines.id, tom.id).await, Err(same_person()));

    let read = ReadContacts {
        project: desk.boats,
        contacts: vec![tom.id],
    };
    let read = desk.people.read(&desk.call, read).await.expect("an answer");
    assert_eq!((read[0].asked, &read[0].contact), (tom.id, &merged));
    assert_eq!(desk.by_address(desk.boats, TOM).await, Some(merged));
    let known = desk.asked_for(with_address(desk.boats, TOM)).await;
    let known = known.expect("a person");
    assert_eq!((known.contact.id, known.new_here), (ines.id, false));
    let there = desk.by_address(desk.tools, TOM).await.expect("Tom");
    assert_eq!(there.id, tom.id, "another project keeps both");
}

/// Before a send a caller learns what it needs and where the address was read.
pub async fn sending(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let mut wanted = with_address(desk.boats, INES);
    wanted.profile = Profile {
        company: Some("Birch Boats".to_owned()),
        locale: Some("es".to_owned()),
        country: Some("ES".to_owned()),
        time_zone: Some("Europe/Madrid".to_owned()),
        ..named("Ines")
    };
    wanted.source = page("magazine.example.com", AllowsMail::Yes);
    let ines = desk.person(wanted.clone()).await;
    let tom = desk.person(with_address(desk.boats, TOM)).await;
    desk.merge(ines.id, tom.id).await.expect("one person");
    let stranger = ContactId(uuid::Uuid::nil());
    let found = desk.to_send(&[tom.id, stranger]).await;
    let expected = ToSend {
        asked: tom.id,
        contact: ines.id,
        also: vec![tom.id],
        address: ines.address,
        name: Some("Ines".to_owned()),
        locale: Some("es".to_owned()),
        country: Some("ES".to_owned()),
        time_zone: Some("Europe/Madrid".to_owned()),
        company: Some("Birch Boats".to_owned()),
        hosts: vec!["magazine.example.com".to_owned()],
        example: false,
    };
    assert_eq!(found, [expected]);
    wanted.source = signed_up();
    desk.person(wanted).await;
    let given = desk.to_send(&[ines.id]).await.remove(0);
    assert_eq!(given.hosts, [] as [String; 0], "they gave it themselves");
    let crowd = ReadContacts {
        project: desk.boats,
        contacts: vec![ines.id; MAX_IDS + 1],
    };
    let refused = desk.people.read(&desk.call, crowd).await;
    assert_eq!(refused.expect_err("too many").code, "too_many");
}

/// A letter needs an address whose place does not forbid it. The proof names the best place.
pub async fn proving(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let mut wanted = with_address(desk.boats, INES);
    wanted.whom = Whom::Elsewhere(ada());
    wanted.source = page("github.com", AllowsMail::Unknown);
    let ada = desk.person(wanted.clone()).await;
    assert_eq!(desk.proof(ada.id).await, Err(no_source()), "no address");
    wanted.whom = Whom::Address(INES.into());
    wanted.source = page("forum.example.com", AllowsMail::No);
    let ines = desk.person(wanted.clone()).await;
    assert_eq!(desk.proof(ines.id).await, Err(source_forbids()));
    let open = page("magazine.example.com", AllowsMail::Yes);
    let newer = Source {
        at: TEST_NOW + Duration::DAY,
        basis: Basis::None,
        ..open.clone()
    };
    for source in [open.clone(), newer] {
        wanted.source = source;
        desk.person(wanted.clone()).await;
    }
    let proof = desk.proof(ines.id).await.expect("a proof");
    assert_eq!((proof.contact(), proof.project()), (ines.id, desk.boats));
    assert_eq!(proof.source(), &open, "the one with a ground");
    let nobody = ContactId(uuid::Uuid::nil());
    assert_eq!(desk.proof(nobody).await, Err(person_not_found()));
}
