// SPDX-License-Identifier: Apache-2.0
//! What a project knows stays its own, for another project of the workspace and for another workspace. The suite of the
//! contract asks the same of facts and companies too, and runs once they are here.

use ever_pinler_people_api::{
    AskKnownBy, KnownBy, OneContact, OutreachProof, WhoIs, person_not_found, source_forbids,
};

use super::*;

const INES: &str = "ines@example.com";
const TOM: &str = "tom@example.com";

/// Somebody who asks from another place than the project that knows them.
struct Place<'a> {
    bench: &'a ModuleBench,
    workspace: Workspace,
    project: ProjectId,
}

impl Place<'_> {
    fn call(&self) -> Call {
        call_in(&self.workspace)
    }

    async fn find(&self, address: &str) -> Option<Contact> {
        let wanted = FindContact {
            project: self.project,
            whom: LookFor::Address(address.into()),
        };
        let found = self.bench.people().find(&self.call(), wanted).await;
        found.expect("an answer")
    }

    async fn proof(&self, contact: ContactId) -> Result<OutreachProof, Problem> {
        let one = OneContact {
            project: self.project,
            contact,
        };
        let proof = self.bench.people().outreach_proof(&self.call(), one).await;
        proof.expect("an answer")
    }

    /// Every question is answered as if there were nobody.
    async fn finds_nobody(&self, known: &[Contact; 2]) {
        assert_eq!(self.find(INES).await, None);
        let contacts: Vec<ContactId> = known.iter().map(|one| one.id).collect();
        let read = ReadContacts {
            project: self.project,
            contacts: contacts.clone(),
        };
        let (people, call) = (self.bench.people(), self.call());
        assert_eq!(people.read(&call, read).await, Ok(Vec::new()));
        let asked = AskContacts {
            project: self.project,
            contacts,
        };
        assert_eq!(people.to_send(&call, asked).await, Ok(Vec::new()));
        self.knows_no_name_of(&known[0]).await;
        let proof = self.proof(known[0].id).await;
        assert_eq!(proof, Err(person_not_found()));
    }

    /// Neither an id nor an address leads to anybody.
    async fn knows_no_name_of(&self, known: &Contact) {
        let address = known.address.clone().expect("an address");
        let who = vec![WhoIs::Contact(known.id), WhoIs::Address(address)];
        let nobody: Vec<KnownBy> = who.iter().map(KnownBy::nobody).collect();
        let asked = AskKnownBy {
            project: self.project,
            who,
        };
        let (people, call) = (self.bench.people(), self.call());
        let found = people.known_by(&call, asked.clone()).await;
        assert_eq!(found, Ok(nobody.clone()));
        let txn = self.bench.begin(self.workspace.id).await;
        let found = people.known_by_here(&call, &txn, asked).await;
        assert_eq!(found, Ok(nobody));
        self.bench.undo(txn).await;
    }

    /// Every change is refused, or changes nobody.
    async fn changes_nobody(&self, known: &[Contact; 2]) {
        let [ines, tom] = [known[0].id, known[1].id];
        let (people, call) = (self.bench.people(), self.call());
        let txn = self.bench.begin(self.workspace.id).await;
        let update = UpdateContact {
            project: self.project,
            contact: ines,
            changes: Profile {
                first_name: Some("Agnes".to_owned()),
                ..Profile::default()
            },
            address: None,
            source: None,
            actor: Actor::LocalOwner,
        };
        let updated = people.update(&call, &txn, update).await;
        assert_eq!(updated, Ok(Err(person_not_found())));
        let press = tags(self.project, &[ines, tom], &["Press".to_owned()]);
        let tagged = people.tag(&call, &txn, press).await;
        assert_eq!(tagged, Ok(Ok(TagsChanged { changed: 0 })));
        let merge = MergeContacts {
            project: self.project,
            stays: ines,
            goes: tom,
            actor: Actor::LocalOwner,
        };
        let merged = people.merge(&call, &txn, merge).await;
        assert_eq!(merged, Ok(Err(person_not_found())));
        self.bench.keep(txn).await;
    }

    /// Adds somebody who was read on a page that forbids mail.
    async fn meets(&self, address: &str) -> Contact {
        let mut wanted = with_address(self.project, address);
        wanted.source = Source {
            allows_mail: AllowsMail::No,
            ..a_page(0)
        };
        let txn = self.bench.begin(self.workspace.id).await;
        let people = self.bench.people();
        let made = people.find_or_create(&self.call(), &txn, wanted).await;
        self.bench.keep(txn).await;
        let made = made.expect("an answer").expect("a person");
        assert!(made.new_here, "nobody knew them here");
        made.contact
    }
}

/// Ines with a name, a tag, an own field and a page that allows mail, and Tom.
async fn known_people(bench: &ModuleBench, boats: ProjectId) -> [Contact; 2] {
    let mut ines = with_address(boats, INES);
    ines.profile = Profile {
        first_name: Some("Ines".to_owned()),
        custom: [("plan".to_owned(), "small".to_owned())].into(),
        ..Profile::default()
    };
    ines.source = a_page(0);
    let ines = bench.person(ines).await.expect("a person").contact;
    let tom = bench.person(with_address(boats, TOM)).await;
    let tom = tom.expect("a person").contact;
    let news = tags(boats, &[ines.id], &["News".to_owned()]);
    let tagged = bench.tag(news).await;
    assert_eq!(tagged, Ok(TagsChanged { changed: 1 }));
    let ines = bench.known(boats, INES).await.expect("Ines");
    assert_eq!((ines.tags.len(), ines.sources.len()), (1, 1));
    [ines, tom]
}

#[tokio::test]
async fn what_a_project_knows_stays_its_own() {
    for role in ROLES {
        let bench = ModuleBench::new(role).await;
        let [acme, birch] = two_workspaces();
        let place = |workspace: &Workspace, project: ProjectId| Place {
            bench: &bench,
            workspace: workspace.clone(),
            project,
        };
        let boats = a_project();
        let known = known_people(&bench, boats).await;
        let home = place(&acme, boats);
        assert!(home.proof(known[0].id).await.is_ok(), "the page allows it");

        let other_project = place(&acme, a_project());
        let other_workspace = place(&birch, a_project());
        let with_our_project = place(&birch, boats);
        for place in [&other_project, &other_workspace, &with_our_project] {
            place.finds_nobody(&known).await;
            place.changes_nobody(&known).await;
        }
        for (place, is_one) in [(&other_project, true), (&other_workspace, false)] {
            let ines = place.meets(INES).await;
            assert_eq!(ines.id == known[0].id, is_one, "one id in a workspace");
            let sam = place.meets("sam@example.com").await;
            let like_ines = Contact {
                id: ines.id,
                address: ines.address.clone(),
                ..sam
            };
            assert_eq!(ines, like_ines, "like somebody nobody knows");
            let proof = place.proof(ines.id).await;
            assert_eq!(proof, Err(source_forbids()), "no word of another one");
        }
        for (address, one) in [INES, TOM].into_iter().zip(known) {
            assert_eq!(home.find(address).await, Some(one), "as before");
        }
    }
}

#[tokio::test]
async fn two_who_are_one_here_stay_two_in_another_project() {
    for role in ROLES {
        let bench = ModuleBench::new(role).await;
        let [acme, _] = two_workspaces();
        let (boats, tools) = (a_project(), a_project());
        let [ines, tom] = known_people(&bench, boats).await;
        let mut there = Vec::new();
        for address in [INES, TOM] {
            let one = bench.person(with_address(tools, address)).await;
            there.push(one.expect("a person").contact);
        }
        let txn = bench.begin(acme.id).await;
        let merge = MergeContacts {
            project: boats,
            stays: ines.id,
            goes: tom.id,
            actor: Actor::LocalOwner,
        };
        let one = bench.people().merge(&call_in(&acme), &txn, merge).await;
        let one = one.expect("an answer").expect("one person");
        bench.keep(txn).await;
        assert_eq!(one.also, [tom.id]);
        assert_eq!(bench.known(boats, TOM).await, Some(one));
        for (address, two) in [INES, TOM].into_iter().zip(&there) {
            let known = bench.known(tools, address).await;
            assert_eq!(known.as_ref(), Some(two), "untouched");
        }

        // Whoever is erased with one id here is gone with both, and only here.
        let txn = bench.begin(acme.id).await;
        let erased = leave::erase(&txn, acme.id, ines.id, Some(boats)).await;
        erased.expect("an erase");
        bench.keep(txn).await;
        for (address, two) in [INES, TOM].into_iter().zip(&there) {
            assert_eq!(bench.known(boats, address).await, None);
            let known = bench.known(tools, address).await;
            assert_eq!(known.as_ref(), Some(two), "untouched");
        }
        let txn = bench.begin(acme.id).await;
        let erased = leave::erase(&txn, acme.id, tom.id, None).await;
        erased.expect("an erase");
        bench.keep(txn).await;
        assert_eq!(bench.known(tools, TOM).await, None);
    }
}
