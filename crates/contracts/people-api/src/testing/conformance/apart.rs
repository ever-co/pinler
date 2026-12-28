// SPDX-License-Identifier: Apache-2.0
//! What a project knows stays its own: neither another project of the workspace nor another workspace reads or changes it,
//! also when they know the ids.

use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract::Call;
use ever_pinler_core::name::ModuleId;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::problem::Problem;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{TEST_NOW, call_in};

use super::super::with_address;
use super::companies::wanted;
use super::knowing::{SAID, SCORE, owner, said, score};
use super::known_by::by_address;
use super::{Bench, Desk, INES, TOM, ada, login, named, page, without_id};
use crate::{
    AllowsMail, AskContacts, AskKnownBy, ChangeTags, Company, Contact, ContactId, EraseContact,
    Erased, FindContact, KnownBy, ListAcross, LookFor, MayErase, MergeContacts, NewFact,
    OneContact, OutreachProof, Profile, PutCompanyFacts, PutFacts, ReadCompanies, ReadContacts,
    ReadFacts, SeesAll, TagsChanged, UpdateContact, WhoIs, Whom, company_not_found,
    person_not_found, source_forbids,
};

const BIRCH: &str = "birch.example.com";
/// Somebody the project of boats never heard of.
const STRANGER: &str = "sam@example.com";

/// What the project of boats knows.
#[derive(Debug, PartialEq)]
struct Known {
    ines: Contact,
    tom: Contact,
    /// Why a letter to Ines is allowed.
    proof: Result<OutreachProof, Problem>,
    facts: Vec<NewFact>,
    company: Company,
    of_company: Vec<NewFact>,
}

/// Somebody who asks about it from another place.
struct Place<'a, B> {
    desk: &'a Desk<'a, B>,
    workspace: &'a Workspace,
    call: Call,
    project: ProjectId,
}

impl<B: Bench> Desk<'_, B> {
    async fn everything(&self, known: &Known) -> Known {
        let [ines, tom] = [&known.ines, &known.tom].map(|one| one.id);
        let mut read = self.read(self.boats, &[ines, tom]).await;
        let (tom, ines) = (read.pop(), read.pop());
        let company = self.companies(&[known.company.id]).await.remove(0);
        Known {
            proof: self.proof(known.ines.id).await,
            facts: self.known_of(ines.as_ref().expect("Ines").id).await,
            ines: ines.expect("Ines"),
            tom: tom.expect("Tom"),
            company: company.company,
            of_company: company.facts.into_iter().map(|one| one.fact).collect(),
        }
    }

    fn place<'a>(&'a self, workspace: &'a Workspace, project: ProjectId) -> Place<'a, B> {
        Place {
            desk: self,
            workspace,
            call: call_in(workspace),
            project,
        }
    }
}

impl<B: Bench> Place<'_, B> {
    /// Every question is answered as if there were nobody.
    async fn finds_nothing(&self, known: &Known) {
        let (call, project) = (&self.call, self.project);
        let people = &self.desk.people;
        let by_login = login("github.com", "ada-test");
        for whom in [LookFor::Address(INES.into()), by_login] {
            let found = people.find(call, FindContact { project, whom }).await;
            assert_eq!(found, Ok(None));
        }
        let contacts = vec![known.ines.id, known.tom.id];
        let wanted = ReadContacts {
            project,
            contacts: contacts.clone(),
        };
        assert_eq!(people.read(call, wanted).await, Ok(Vec::new()));
        let wanted = AskContacts {
            project,
            contacts: contacts.clone(),
        };
        assert_eq!(people.to_send(call, wanted).await, Ok(Vec::new()));
        self.knows_no_name_of(known).await;
        let contact = known.ines.id;
        let proof = OneContact { project, contact };
        let proof = people.outreach_proof(call, proof).await;
        assert_eq!(proof, Ok(Err(person_not_found())));
        let wanted = ReadFacts {
            project,
            contacts,
            names: vec![SCORE, SAID],
        };
        let facts = self.desk.facts.read(call, wanted).await;
        assert_eq!(facts, Ok(Vec::new()));
        let wanted = ReadCompanies {
            project,
            companies: vec![known.company.id],
            facts: vec![SCORE],
        };
        let companies = self.desk.companies.read(call, wanted).await;
        assert_eq!(companies, Ok(Vec::new()));
    }

    /// Neither an id nor an address leads to anybody.
    async fn knows_no_name_of(&self, known: &Known) {
        let who = vec![WhoIs::Contact(known.ines.id), by_address(INES)];
        let nobody: Vec<KnownBy> = who.iter().map(KnownBy::nobody).collect();
        let asked = AskKnownBy {
            project: self.project,
            who,
        };
        let people = &self.desk.people;
        let found = people.known_by(&self.call, asked.clone()).await;
        assert_eq!(found, Ok(nobody.clone()));
        let transaction = self.desk.bench.begin(self.workspace.id).await;
        let found = people.known_by_here(&self.call, &transaction, asked).await;
        assert_eq!(found, Ok(nobody));
        self.desk.bench.undo(transaction).await;
    }

    /// Every change is refused, or changes nobody.
    async fn changes_nothing(&self, known: &Known) {
        let (call, project) = (&self.call, self.project);
        let people = &self.desk.people;
        let [ines, tom] = [&known.ines, &known.tom].map(|one| one.id);
        let transaction = self.desk.bench.begin(self.workspace.id).await;
        let update = UpdateContact {
            project,
            changes: named("Agnes"),
            ..self.desk.change_of(ines)
        };
        let updated = people.update(call, &transaction, update).await;
        assert_eq!(updated, Ok(Err(person_not_found())));
        let change = ChangeTags {
            project,
            ..self.desk.tags(&[ines, tom], &["Press"], &["News"])
        };
        let tagged = people.tag(call, &transaction, change).await;
        assert_eq!(tagged, Ok(Ok(TagsChanged { changed: 0 })));
        let merge = MergeContacts {
            project,
            stays: ines,
            goes: tom,
            actor: Actor::LocalOwner,
        };
        let merged = people.merge(call, &transaction, merge).await;
        assert_eq!(merged, Ok(Err(person_not_found())));
        let scoring = Actor::Module(ModuleId::from_static("scoring"));
        let put = PutFacts {
            project,
            contact: ines,
            facts: vec![score(1, 0)],
            actor: scoring.clone(),
        };
        let written = self.desk.facts.put(call, &transaction, put).await;
        assert_eq!(written, Ok(Err(person_not_found())));
        let put = PutCompanyFacts {
            project,
            company: known.company.id,
            facts: vec![score(1, 0)],
            actor: scoring,
        };
        let written = self.desk.companies.put(call, &transaction, put).await;
        assert_eq!(written, Ok(Err(company_not_found())));
        self.desk.bench.keep(transaction).await;
    }

    /// Whoever erases from here erases nobody of the project of boats. `None` means everywhere in their workspace.
    async fn erases_nothing(&self, known: &Known, project: Option<ProjectId>) {
        let transaction = self.desk.bench.begin(self.workspace.id).await;
        let wanted = EraseContact {
            contact: known.ines.id,
            project,
            by: MayErase::of(&owner(self.workspace)).expect("an owner"),
            asked_by: "Ines, by mail".to_owned(),
            asked_at: TEST_NOW,
        };
        let across = &self.desk.across;
        let erased = across.erase(&self.call, &transaction, wanted).await;
        let nobody = Ok(Ok(Erased::default()));
        assert_eq!(erased, nobody, "it does not say who is there");
        self.desk.bench.keep(transaction).await;
    }

    /// Somebody new here, read on a page that forbids mail.
    async fn meets(&self, address: &str) -> Contact {
        let mut wanted = with_address(self.project, address);
        wanted.source = page("forum.example.com", AllowsMail::No);
        let transaction = self.desk.bench.begin(self.workspace.id).await;
        let people = &self.desk.people;
        let made = people.find_or_create(&self.call, &transaction, wanted);
        let made = made.await;
        self.desk.bench.keep(transaction).await;
        let made = made.expect("an answer").expect("a person");
        assert!(made.new_here, "nobody knew them here");
        made.contact
    }

    /// The same person is new here, like somebody nobody knows: with no name, no tag, no field and no source of the project
    /// of boats, so nothing speaks for a letter. A tag they get here is a tag here. Answers with both.
    async fn starts_anew(&self) -> [Contact; 2] {
        let ines = self.meets(INES).await;
        let stranger = self.meets(STRANGER).await;
        let mut like_ines = without_id(stranger.clone());
        like_ines.address.clone_from(&ines.address);
        assert_eq!(without_id(ines.clone()), like_ines, "told nothing");
        let (call, project, contact) = (&self.call, self.project, ines.id);
        let people = &self.desk.people;
        let proof = OneContact { project, contact };
        let proof = people.outreach_proof(call, proof).await;
        assert_eq!(proof, Ok(Err(source_forbids())), "a source of another");
        let change = ChangeTags {
            project,
            ..self.desk.tags(&[contact], &["Press"], &["News"])
        };
        let transaction = self.desk.bench.begin(self.workspace.id).await;
        let tagged = people.tag(call, &transaction, change).await;
        self.desk.bench.keep(transaction).await;
        assert_eq!(tagged, Ok(Ok(TagsChanged { changed: 1 })));
        let wanted = ReadContacts {
            project,
            contacts: vec![contact],
        };
        let read = people.read(call, wanted).await.expect("an answer");
        assert_eq!(read[0].contact.tags, ["Press"]);
        [ines, stranger]
    }

    /// The same company is new here too, without its name.
    async fn starts_a_company_anew(&self, known: &Known) {
        let transaction = self.desk.bench.begin(self.workspace.id).await;
        let company = wanted(self.project, Some(BIRCH), None);
        let companies = &self.desk.companies;
        let company = companies
            .find_or_create(&self.call, &transaction, company)
            .await;
        self.desk.bench.keep(transaction).await;
        let company = company.expect("an answer").expect("a company");
        assert!(company.new_here && company.company.name.is_none());
        let id = company.company.id;
        assert_ne!(id, known.company.id);
        let wanted = ReadCompanies {
            project: self.project,
            companies: vec![id],
            facts: vec![SCORE],
        };
        let read = companies.read(&self.call, wanted).await;
        assert_eq!(read.expect("an answer").len(), 1, "it is kept here");
    }
}

/// Another project and another workspace neither find nor change anything of a project, whichever method they ask.
pub async fn keeping_apart(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let mut ines = with_address(desk.boats, INES);
    ines.profile = Profile {
        custom: [("plan".to_owned(), "small".to_owned())].into(),
        ..named("Ines")
    };
    ines.source = page("magazine.example.com", AllowsMail::Yes);
    let ines = desk.person(ines).await;
    let mut by_login = with_address(desk.boats, INES);
    by_login.whom = Whom::Elsewhere(ada());
    desk.person(by_login).await;
    let tom = desk.person(with_address(desk.boats, TOM)).await;
    let tagged = desk.tag(desk.tags(&[ines.id], &["News"], &[])).await;
    assert_eq!(tagged, Ok(1));
    desk.put(ines.id, &[score(70, 2)]).await;
    let company = wanted(desk.boats, Some(BIRCH), Some("Birch Boats"));
    let company = desk.try_company(company).await.expect("a company").company;
    let of_company = desk.put_company(company.id, &[said("Hiring")]).await;
    of_company.expect("a fact");
    let known = Known {
        proof: desk.proof(ines.id).await,
        ines,
        tom,
        facts: Vec::new(),
        company,
        of_company: Vec::new(),
    };
    let known = desk.everything(&known).await;
    assert_eq!((known.facts.len(), known.of_company.len()), (1, 1));
    assert!(known.proof.is_ok(), "the magazine allows mail");

    let other_project = desk.place(&desk.acme, desk.tools);
    let other_workspace = desk.place(&desk.birch, desk.theirs);
    let with_our_project = desk.place(&desk.birch, desk.boats);
    for place in [&other_project, &other_workspace, &with_our_project] {
        place.finds_nothing(&known).await;
        place.changes_nothing(&known).await;
    }
    other_project.erases_nothing(&known, Some(desk.tools)).await;
    for project in [None, Some(desk.boats), Some(desk.theirs)] {
        other_workspace.erases_nothing(&known, project).await;
    }
    assert_eq!(desk.everything(&known).await, known);

    let [here_too, _] = other_project.starts_anew().await;
    assert_eq!(here_too.id, known.ines.id, "one person of the workspace");
    let [of_birch, stranger] = other_workspace.starts_anew().await;
    assert_ne!(of_birch.id, known.ines.id, "a person of their own");
    for place in [&other_project, &other_workspace] {
        place.starts_a_company_anew(&known).await;
    }
    let wanted = ListAcross {
        by: SeesAll::of(&owner(&desk.birch)).expect("an owner"),
        search: String::new(),
        after: None,
        limit: 100,
    };
    let listed = desk.across.list(&other_workspace.call, wanted).await;
    let mut listed = listed.expect("an answer");
    listed.sort_by_key(|one| one.contact);
    let ids: Vec<ContactId> = listed.iter().map(|one| one.contact).collect();
    let mut birch = [of_birch.id, stranger.id];
    birch.sort_unstable();
    assert_eq!(ids, birch, "nobody of Acme");
    for one in &listed {
        let known_in: Vec<ProjectId> = one.known_in.iter().map(|known| known.project).collect();
        assert_eq!(known_in, [desk.theirs]);
    }
    assert_eq!(desk.everything(&known).await, known);
}
