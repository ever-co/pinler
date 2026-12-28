// SPDX-License-Identifier: Apache-2.0
//! What the parts know about somebody, who is known anywhere, and what an erase leaves.

use std::slice::from_ref;

use ever_pinler_core::actor::Actor;
use ever_pinler_core::name::{DeclName, ModuleId};
use ever_pinler_core::principal::{Caller, Principal, Workspace};
use ever_pinler_core::problem::Problem;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{CountedIds, TEST_NOW};
use time::Duration;

use super::super::{typed, with_address};
use super::{Bench, Desk, INES, TOM, named, page, signed_up};
use crate::{
    AllowsMail, ContactId, EraseContact, Erased, FACTS_OF_ONE, Fact, FactId, FactValue, FactsOfOne,
    FieldKind, InText, KnownIn, ListAcross, MAX_FACTS, MAX_STILL_NAMED, MayErase, NOT_ABOUT,
    NewFact, PersonAcross, PersonField, PutFacts, ReadFacts, SeesAll, address_erased,
    address_not_kept, person_not_found, too_many_facts,
};

pub(super) const SCORE: DeclName = DeclName::from_static("scoring.score");
pub(super) const SAID: DeclName = DeclName::from_static("scoring.said");

/// The only one of [`fields`] that is about nothing.
pub(super) const CITY: DeclName = DeclName::from_static("scoring.city");

/// The three fields this suite writes. A bench has them declared by the module `scoring`.
#[must_use]
pub fn fields() -> Vec<PersonField> {
    let field = |name: DeclName, kind: FieldKind| PersonField {
        label: name.as_str().replace("scoring.", ""),
        has_about: name != CITY,
        name,
        phrase: None,
        kind,
        in_text: InText::Never,
    };
    vec![
        field(SCORE, FieldKind::Score),
        field(SAID, FieldKind::Text),
        field(CITY, FieldKind::Text),
    ]
}

/// A score, seen this many hours ago.
pub(super) fn score(value: i64, hours_ago: i64) -> NewFact {
    NewFact {
        name: SCORE,
        value: FactValue::Number(value),
        about: None,
        source: typed(),
        observed_at: TEST_NOW - Duration::hours(hours_ago),
        ends_at: None,
    }
}

pub(super) fn said(text: &str) -> NewFact {
    NewFact {
        name: SAID,
        value: FactValue::Text(text.to_owned()),
        ..score(0, 1)
    }
}

/// About the first, second, … product of a project.
pub(super) fn about(product: usize, fact: NewFact) -> NewFact {
    let product = u64::try_from(product).expect("a small number");
    NewFact {
        about: Some(CountedIds::nth(product)),
        ..fact
    }
}

pub(super) fn owner(workspace: &Workspace) -> Principal {
    Principal {
        workspace: workspace.clone(),
        caller: Caller::LocalOwner,
    }
}

impl<B: Bench> Desk<'_, B> {
    /// What the module `scoring` wants to write about somebody in the project of boats.
    fn facts_of(&self, contact: ContactId, facts: &[NewFact]) -> PutFacts {
        PutFacts {
            project: self.boats,
            contact,
            facts: facts.to_vec(),
            actor: Actor::Module(ModuleId::from_static("scoring")),
        }
    }

    async fn try_put(&self, contact: ContactId, facts: &[NewFact]) -> Result<Vec<FactId>, Problem> {
        self.write(self.facts_of(contact, facts)).await
    }

    async fn write(&self, put: PutFacts) -> Result<Vec<FactId>, Problem> {
        let transaction = self.bench.begin(self.acme.id).await;
        let written = self.facts.put(&self.call, &transaction, put).await;
        self.bench.keep(transaction).await;
        written.expect("an answer")
    }

    pub(super) async fn put(&self, contact: ContactId, facts: &[NewFact]) -> Vec<FactId> {
        self.try_put(contact, facts).await.expect("facts")
    }

    /// Whom the project of boats knows, each with what is known.
    async fn known(&self, contacts: &[ContactId]) -> Vec<(ContactId, Vec<Fact>)> {
        self.known_in(self.boats, contacts).await
    }

    async fn known_in(
        &self,
        project: ProjectId,
        contacts: &[ContactId],
    ) -> Vec<(ContactId, Vec<Fact>)> {
        let wanted = ReadFacts {
            project,
            contacts: contacts.to_vec(),
            names: vec![SCORE, SAID],
        };
        let read = self.facts.read(&self.call, wanted).await;
        let read = read.expect("an answer").into_iter();
        read.map(|one| (one.asked, one.facts)).collect()
    }

    /// What is known about one person, in the order of the names.
    pub(super) async fn known_of(&self, contact: ContactId) -> Vec<NewFact> {
        self.known_there(self.boats, contact).await
    }

    async fn known_there(&self, project: ProjectId, contact: ContactId) -> Vec<NewFact> {
        let mut known = self.known_in(project, &[contact]).await;
        let facts = known.pop().map_or_default(|(_, facts)| facts);
        let mut facts: Vec<NewFact> = facts.into_iter().map(|one| one.fact).collect();
        facts.sort_by_key(|one| (one.name.to_string(), one.about));
        facts
    }

    async fn page(&self, search: &str, after: Option<ContactId>, limit: u32) -> Vec<PersonAcross> {
        let wanted = ListAcross {
            by: SeesAll::of(&owner(&self.acme)).expect("an owner"),
            search: search.to_owned(),
            after,
            limit,
        };
        let page = self.across.list(&self.call, wanted).await;
        let mut page = page.expect("an answer");
        for one in &mut page {
            one.known_in.sort_by_key(|known| known.project);
        }
        page
    }

    fn erase_of(&self, contact: ContactId, project: Option<ProjectId>) -> EraseContact {
        EraseContact {
            contact,
            project,
            by: MayErase::of(&owner(&self.acme)).expect("an owner"),
            asked_by: "Tom, by mail".to_owned(),
            asked_at: TEST_NOW,
        }
    }

    pub(super) async fn erase(&self, contact: ContactId, project: Option<ProjectId>) -> Erased {
        let transaction = self.bench.begin(self.acme.id).await;
        let wanted = self.erase_of(contact, project);
        let erased = self.across.erase(&self.call, &transaction, wanted).await;
        self.bench.keep(transaction).await;
        let erased = erased.expect("an answer").expect("an erase");
        let named = erased.still_named.len().max(erased.gone.len());
        let (noted, told) = (erased.notes.first.len(), erased.told.first.len());
        let longest = named.max(noted).max(told);
        let longest = longest.max(erased.still_introduced.len());
        assert!(longest <= MAX_STILL_NAMED, "too many to read");
        for (number, shown) in [(erased.notes.number, noted), (erased.told.number, told)] {
            let number = usize::try_from(number).unwrap_or(usize::MAX);
            assert!(number >= shown, "all of them are counted");
        }
        erased
    }
}

/// A newer fact replaces the older one about the same thing, and never the other way round. All are written, or none.
pub async fn noting(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let ines = desk.person(with_address(desk.boats, INES)).await.id;
    let first = desk.put(ines, &[score(40, 5), said("Hiring")]).await;
    let again = desk.put(ines, &[score(40, 5), said("Hiring")]).await;
    assert_eq!(first, again, "the same call once more");
    let newer = desk.put(ines, &[score(70, 2)]).await;
    let late = desk.put(ines, &[score(10, 3)]).await;
    assert_eq!(late, newer, "what stands there is newer");
    desk.put(ines, &[about(1, score(90, 9))]).await;
    let expected = [said("Hiring"), score(70, 2), about(1, score(90, 9))];
    assert_eq!(desk.known_of(ines).await, expected);

    let mut ended = said("On holiday");
    ended.observed_at = TEST_NOW;
    ended.ends_at = Some(TEST_NOW - Duration::MINUTE);
    desk.put(ines, &[ended]).await;
    assert_eq!(desk.known_of(ines).await, expected[1..], "one ended");

    let too_high = score(101, 0);
    let refused = desk.try_put(ines, &[about(2, score(5, 0)), too_high]).await;
    let refused = refused.expect_err("no such score");
    assert_eq!(refused.errors[0].path, "facts.1.value");
    let mut unknown = score(5, 0);
    unknown.name = DeclName::from_static("scoring.unknown");
    let refused = desk.try_put(ines, &[about(2, score(5, 0)), unknown]).await;
    assert_eq!(
        refused.expect_err("no such fact").errors[0].path,
        "facts.1.name"
    );
    assert_eq!(desk.known_of(ines).await, expected[1..], "none was written");

    let nobody = ContactId(uuid::Uuid::nil());
    let refused = desk.try_put(nobody, &[score(1, 0)]).await;
    assert_eq!(refused, Err(person_not_found()));
    let tom = desk.person(with_address(desk.boats, TOM)).await.id;
    let known = desk.known(&[tom, nobody, ines]).await;
    let asked: Vec<ContactId> = known.iter().map(|one| one.0).collect();
    assert_eq!(asked, [tom, ines], "in their order, and nobody else");
    assert_eq!(known[0].1, [], "nothing is known about Tom");

    let there = desk.person(with_address(desk.tools, INES)).await;
    assert_eq!(there.id, ines, "one person of the workspace");
    let in_tools = desk.known_in(desk.tools, &[ines]).await;
    assert_eq!(in_tools, [(ines, Vec::new())], "nothing was seen there");
    let of_tools = PutFacts {
        project: desk.tools,
        ..desk.facts_of(ines, &[score(5, 0)])
    };
    desk.write(of_tools).await.expect("a fact");
    assert_eq!(desk.known_there(desk.tools, ines).await, [score(5, 0)]);
    assert_eq!(desk.known_of(ines).await, expected[1..], "each its own");
}

/// A module writes what it declared and nothing else, and an address of a host of source code is kept in no fact.
pub async fn refusing_facts(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let ines = desk.person(with_address(desk.boats, INES)).await.id;
    let read_there = NewFact {
        source: page("github.com", AllowsMail::Unknown),
        ..said("Write to ines@boats.example.com")
    };
    let refused = desk.try_put(ines, &[score(1, 0), read_there]).await;
    assert_eq!(refused, Err(address_not_kept()));
    let of_another = PutFacts {
        actor: Actor::Module(ModuleId::from_static("signals")),
        ..desk.facts_of(ines, &[score(1, 0)])
    };
    let refused = desk.write(of_another).await.expect_err("not its field");
    let wrong = &refused.errors[0];
    let told = (&*wrong.path, &*wrong.message);
    assert_eq!(told, ("facts.0.name", "is not a fact any part declares"));
    let city = NewFact {
        name: CITY,
        ..said("Kiel")
    };
    let for_a_product = about(1, city.clone());
    let refused = desk.try_put(ines, &[city, for_a_product]).await;
    let refused = refused.expect_err("one city");
    let wrong = &refused.errors[0];
    assert_eq!(
        (&*wrong.path, &*wrong.message),
        ("facts.1.about", NOT_ABOUT)
    );
    let wanted = ReadFacts {
        project: desk.boats,
        contacts: vec![ines],
        names: vec![SCORE, SAID, CITY],
    };
    let read = desk.facts.read(&desk.call, wanted).await;
    let nothing = FactsOfOne {
        asked: ines,
        facts: Vec::new(),
    };
    assert_eq!(read, Ok(vec![nothing]), "none of them was written");
}

/// A person keeps so many facts, those of a merge too, and both ids answer with them.
pub async fn keeping_facts(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let ines = desk.person(with_address(desk.boats, INES)).await.id;
    let tom = desk.person(with_address(desk.boats, TOM)).await.id;
    desk.put(ines, &[score(40, 5), about(1, score(41, 1))])
        .await;
    desk.put(tom, &[score(70, 2), about(1, score(71, 4)), said("Hello")])
        .await;
    desk.merge(ines, tom).await.expect("one person");
    let expected = [said("Hello"), score(70, 2), about(1, score(41, 1))];
    for id in [ines, tom] {
        assert_eq!(desk.known_of(id).await, expected, "of each the newer");
    }
    let known = FACTS_OF_ONE - expected.len();
    let more: Vec<NewFact> = (2..known + 2)
        .map(|product| about(product, score(1, 1)))
        .collect();
    for some in more.chunks(MAX_FACTS) {
        desk.put(tom, some).await;
    }
    let one_more = about(known + 2, score(1, 1));
    let refused = desk.try_put(ines, &[one_more]).await;
    assert_eq!(refused, Err(too_many_facts()));
    desk.put(ines, &[score(80, 0)]).await;
    assert_eq!(desk.known_of(ines).await.len(), FACTS_OF_ONE);

    // Somebody new with facts of their own: together they have more than one person may.
    let sam = desk.person(with_address(desk.boats, "sam@example.com"));
    let sam = sam.await.id;
    let further = FACTS_OF_ONE + 1;
    desk.put(
        sam,
        &[
            about(further + 1, score(2, 1)),
            about(further + 2, score(3, 1)),
        ],
    )
    .await;
    desk.merge(ines, sam).await.expect("one person");
    assert_eq!(desk.known_of(ines).await.len(), FACTS_OF_ONE + 2);
    let late = [about(further + 1, score(9, 0))];
    desk.put(ines, &late).await;
    let known = desk.known_of(ines).await;
    assert!(known.contains(&late[0]), "a newer one still replaces");
    assert_eq!(known.len(), FACTS_OF_ONE + 2);
    let refused = desk.try_put(ines, &[about(further + 3, score(1, 1))]).await;
    assert_eq!(refused, Err(too_many_facts()), "and no other one comes");
}

/// An owner sees everybody once, with the projects that know them, page by page.
pub async fn listing(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let mut wanted = with_address(desk.boats, INES);
    wanted.profile = named("Ines");
    let ines = desk.person(wanted).await;
    let there = desk.person(with_address(desk.tools, INES)).await;
    let tom = desk.person(with_address(desk.tools, TOM)).await;
    let known = |project: ProjectId, name: Option<&str>| KnownIn {
        project,
        name: name.map(str::to_owned),
        address: ines.address.clone(),
    };
    let mut known_in = vec![known(desk.boats, Some("Ines")), known(desk.tools, None)];
    known_in.sort_by_key(|known| known.project);
    let line = PersonAcross {
        contact: ines.id,
        known_in,
    };
    assert_eq!(there.id, ines.id);
    for search in [INES, " Ines.MARTI@Example.COM "] {
        assert_eq!(desk.page(search, None, 100).await, from_ref(&line));
    }
    assert_eq!(desk.page("nobody@example.com", None, 100).await, []);

    let mut ids = [ines.id, tom.id];
    ids.sort_unstable();
    let first = desk.page("", None, 1).await;
    let second = desk.page("", Some(ids[0]), 1).await;
    let read: Vec<ContactId> = first.iter().chain(&second).map(|one| one.contact).collect();
    assert_eq!(read, ids, "one on each page, by their id");
    assert!(first.contains(&line) || second.contains(&line));
    assert_eq!(desk.page("", Some(ids[1]), 1).await, []);

    desk.give(desk.tools, tom.id, "info@m\u{fc}nchen.example")
        .await;
    for search in [
        TOM,
        "INFO@M\u{dc}NCHEN.example",
        "info@xn--mnchen-3ya.example",
    ] {
        let found = desk.page(search, None, 100).await;
        let found: Vec<ContactId> = found.iter().map(|one| one.contact).collect();
        assert_eq!(
            found,
            [tom.id],
            "{search}: an address of today or from before"
        );
    }
    for limit in [0, 101] {
        let wanted = ListAcross {
            by: SeesAll::of(&owner(&desk.acme)).expect("an owner"),
            search: String::new(),
            after: None,
            limit,
        };
        let page = desk.across.list(&desk.call, wanted).await;
        assert_eq!(page.expect_err("no such page").code, "wrong_limit");
    }
}

/// Whoever is erased is gone with everything about them, in one project or in all of them.
pub async fn erasing(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let ines = desk.person(with_address(desk.boats, INES)).await.id;
    let tom = desk.person(with_address(desk.boats, TOM)).await.id;
    let there = desk.person(with_address(desk.tools, TOM)).await;
    desk.put(tom, &[score(70, 2)]).await;
    let of_tools = PutFacts {
        project: desk.tools,
        ..desk.facts_of(tom, &[score(5, 0)])
    };
    desk.write(of_tools).await.expect("a fact");

    let transaction = bench.begin(desk.acme.id).await;
    let wanted = desk.erase_of(tom, None);
    let erased = desk.across.erase(&desk.call, &transaction, wanted).await;
    erased.expect("an answer").expect("an erase");
    bench.undo(transaction).await;
    assert_eq!(desk.known_of(tom).await, [score(70, 2)], "it was undone");
    let transaction = bench.begin(desk.acme.id).await;
    let nameless = EraseContact {
        asked_by: String::new(),
        ..desk.erase_of(tom, None)
    };
    let refused = desk.across.erase(&desk.call, &transaction, nameless).await;
    let refused = refused.expect("an answer").expect_err("who asked?");
    assert_eq!(refused.errors[0].message, "must say who asked for it");
    bench.keep(transaction).await;

    let erased = desk.erase(tom, Some(desk.boats)).await;
    assert!(erased.was_there, "he was erased");
    assert_eq!(desk.by_address(desk.boats, TOM).await, None);
    let again = desk.erase(tom, Some(desk.boats)).await;
    let unknown = desk.erase(ContactId(uuid::Uuid::nil()), Some(desk.boats));
    let nobody = Erased::default();
    assert_eq!([again, unknown.await], [nobody.clone(), nobody]);
    let still_there = desk.by_address(desk.tools, TOM).await;
    assert_eq!(still_there.as_ref(), Some(&there), "only here");
    let of_tools = desk.known_there(desk.tools, tom).await;
    assert_eq!(of_tools, [score(5, 0)], "with what is known there");
    let back = desk.person(with_address(desk.boats, TOM)).await;
    assert!(back.is(tom), "the same person of the workspace");
    assert_eq!(desk.known_of(back.id).await, [], "who starts anew");
    desk.put(tom, &[score(70, 2)]).await;

    desk.merge(ines, tom).await.expect("one person");
    let erased = desk.erase(ines, None).await;
    assert!(erased.was_there, "both ids of one person");
    let again = desk.erase(ines, None).await;
    assert_eq!(again, Erased::default(), "nobody is there any more");
    for address in [INES, TOM] {
        assert_eq!(desk.by_address(desk.boats, address).await, None);
        let known = desk.asked_for(with_address(desk.boats, address)).await;
        assert_eq!(known, Err(address_erased()), "{address}");
    }
    assert_eq!(desk.by_address(desk.tools, TOM).await, None, "both ids");
    assert_eq!(desk.known(&[ines, tom]).await, []);
    assert_eq!(desk.page("", None, 100).await, []);
    let mut by_themselves = with_address(desk.boats, TOM);
    by_themselves.source = signed_up();
    let back = desk.person(by_themselves).await;
    assert_ne!(back.id, tom, "somebody new");
}

/// Each project gave her a new address, so no project knows all of her ids. An erase everywhere goes from each id to the
/// next one.
pub async fn erasing_every_id(bench: &impl Bench) {
    const HERS: [&str; 3] = [
        "ines@one.example.com",
        "ines@two.example.com",
        "ines@three.example.com",
    ];
    let desk = Desk::new(bench).await;
    let first = desk.person(with_address(desk.boats, HERS[0])).await;
    let moved = desk.give(desk.boats, first.id, HERS[1]).await;
    let there = desk.person(with_address(desk.tools, HERS[1])).await;
    assert!(moved.is(there.id) && there.id != first.id, "her second id");
    let moved = desk.give(desk.tools, there.id, HERS[2]).await;
    assert_eq!(moved.also.len(), 1, "and her third one");
    let of_tools = PutFacts {
        project: desk.tools,
        ..desk.facts_of(there.id, &[score(5, 0)])
    };
    desk.write(of_tools).await.expect("a fact");

    desk.erase(first.id, None).await;
    assert_eq!(desk.page("", None, 100).await, [], "in no project");
    assert_eq!(desk.known_in(desk.tools, &[there.id]).await, []);
    for address in HERS {
        for project in [desk.boats, desk.tools] {
            assert_eq!(desk.by_address(project, address).await, None);
            let back = desk.asked_for(with_address(project, address)).await;
            assert_eq!(back, Err(address_erased()), "{address}");
        }
    }
}
