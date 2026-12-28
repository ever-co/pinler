// SPDX-License-Identifier: Apache-2.0
//! Two people who are made one, and who are two again: everything about both is there in between, and afterwards every row
//! says what it said before.

use std::collections::BTreeSet;

use ever_pinler_core::clock::Clock as _;
use ever_pinler_module_api::{OnePerson, Personal};
use ever_pinler_people_api::{NewFact, PutFacts};

use super::beside::people;
use super::career::at;
use super::companies::a_fact;
use super::erased::{Written, change, erase_beside};
use super::*;
use crate::people::details;
use crate::people::merge::{Join, Take};
use crate::people::positions::{At, Positions};
use crate::people::relations::Relations;
use crate::same::preview::Choice;
use crate::tables::duplicate::{self, PairState};
use crate::tables::{self, fact, kinds, merge, note, position, relation, tagged};

const ADA: &str = "ada@one.example.com";
const AUGUSTA: &str = "augusta@two.example.com";
const LOVELACE: &str = "lovelace@three.example.com";

fn named(first: &str, phone: Option<&str>, note: &str) -> Profile {
    Profile {
        first_name: Some(first.to_owned()),
        phone: phone.map(str::to_owned),
        note: Some(note.to_owned()),
        ..Profile::default()
    }
}

/// The three of one project of whom two are one, and what is known about them.
struct Three {
    bench: ModuleBench,
    boats: ProjectId,
    ada: ContactId,
    augusta: ContactId,
    /// Was merged into the second one before.
    lovelace: ContactId,
}

impl Three {
    async fn new() -> Self {
        let bench = ModuleBench::new(Role::Runtime).await;
        let boats = a_project();
        let mut ids = Vec::new();
        for (address, profile, tags) in [
            (
                ADA,
                named("Ada", None, "Met in Porto"),
                ["Customer", "Press"],
            ),
            (
                AUGUSTA,
                named("Augusta", Some("555 0100"), "Met in Faro"),
                ["Customer", "Speaker"],
            ),
            (
                LOVELACE,
                named("Augusta", None, "Met in Vigo"),
                ["Beta", "Speaker"],
            ),
        ] {
            let mut person = with_address(boats, address);
            person.profile = profile;
            let id = bench.person(person).await.expect("a person").contact.id;
            bench.host.clock().advance(Duration::HOUR);
            let change = ChangeTags {
                project: boats,
                contacts: vec![id],
                add: tags.map(str::to_owned).into(),
                take_off: Vec::new(),
                actor: Actor::LocalOwner,
            };
            bench.tag(change).await.expect("tags");
            let noted = bench.with(boats, async |people| {
                let text = format!("Asked something from {address}");
                people.add_note(id, &text, Actor::LocalOwner).await
            });
            noted.await.expect("a note");
            bench
                .past(boats, id, &format!("The shop of {address}"), None)
                .await;
            ids.push(id);
        }
        let [ada, augusta, lovelace] = [ids[0], ids[1], ids[2]];
        let three = Self {
            bench,
            boats,
            ada,
            augusta,
            lovelace,
        };
        for (person, name, value) in [
            (ada, "people.country", "PT"),
            (augusta, "people.role", "Buyer"),
            (augusta, "people.country", "ES"),
            (ada, "people.role", "Owner"),
        ] {
            let put = PutFacts {
                project: boats,
                contact: person,
                facts: vec![a_fact(name, value)],
                actor: Actor::LocalOwner,
            };
            three.bench.note_facts(put).await.expect("a fact");
            three.bench.host.clock().advance(Duration::HOUR);
        }
        three.joined(augusta, lovelace, None).await;
        three
    }

    async fn joined(
        &self,
        stays: ContactId,
        goes: ContactId,
        chosen: Option<BTreeSet<Take>>,
    ) -> (Contact, Uuid) {
        let choice = chosen.map(Choice::These);
        let joined = self.bench.with(self.boats, async |people| {
            let by = &Actor::LocalOwner;
            let join = Join {
                stays,
                goes,
                choice: choice.as_ref(),
                by,
            };
            people.join(join).await
        });
        joined.await.expect("one person")
    }

    /// Takes a merge back, and keeps it only when the transaction is.
    async fn undoing(&self, txn: &TenantTxn, merge: Uuid) -> Result<(), Halt> {
        let cx = self.bench.host.context(&PeopleModule);
        let here = people(&cx, txn, self.boats);
        here.undo_merge(merge, &Actor::LocalOwner).await
    }

    async fn undone(&self, merge: Uuid) -> Result<(), String> {
        let txn = self.bench.begin(two_workspaces()[0].id).await;
        match self.undoing(&txn, merge).await {
            Ok(()) => {
                self.bench.keep(txn).await;
                Ok(())
            }
            Err(Halt::Refused(refused)) => {
                self.bench.undo(txn).await;
                Err(refused.message)
            }
            Err(other) => panic!("{other:?}"),
        }
    }

    /// Every row about these people, one line each. When a row was changed the last time is left out.
    async fn rows(&self) -> Vec<String> {
        let txn = self.bench.begin(two_workspaces()[0].id).await;
        let conn = txn.conn();
        let mut rows = Vec::new();
        let people = person::Entity::find().all(conn).await.expect("people");
        rows.extend(people.into_iter().map(|mut row| {
            row.updated_at = TEST_NOW;
            format!("{row:?}")
        }));
        let sources = source::Entity::find().all(conn).await.expect("sources");
        rows.extend(sources.iter().map(|row| format!("{row:?}")));
        let facts = fact::Entity::find().all(conn).await.expect("facts");
        rows.extend(facts.iter().map(|row| format!("{row:?}")));
        let tags = tagged::Entity::find().all(conn).await.expect("tags");
        rows.extend(tags.iter().map(|row| format!("{row:?}")));
        let notes = note::Entity::find().all(conn).await.expect("notes");
        rows.extend(notes.iter().map(|row| format!("{row:?}")));
        let positions = position::Entity::find().all(conn).await.expect("positions");
        rows.extend(positions.iter().map(|row| format!("{row:?}")));
        let relations = relation::Entity::find().all(conn).await.expect("relations");
        rows.extend(relations.iter().map(|row| format!("{row:?}")));
        self.bench.undo(txn).await;
        rows.sort();
        rows
    }

    async fn whole(&self, of: ContactId) -> Whole {
        let read = self
            .bench
            .with(self.boats, async |people| people.one(of).await);
        read.await.expect("a person")
    }
}

fn is_same(before: &[String], after: &[String]) {
    let (one, other) = (BTreeSet::from_iter(before), BTreeSet::from_iter(after));
    let gone: Vec<_> = one.difference(&other).collect();
    let new: Vec<_> = other.difference(&one).collect();
    assert!(
        gone.is_empty() && new.is_empty(),
        "was {gone:#?}\nis {new:#?}"
    );
    assert_eq!(before.len(), after.len());
}

#[tokio::test]
async fn whoever_is_merged_has_everything_of_both_and_29_days_later_they_are_two_again() {
    let three = Three::new().await;
    let before = three.rows().await;
    let chosen = [
        Take::Address,
        Take::Note,
        Take::Field(details::FIRST_NAME),
        Take::Field(details::ROLE),
    ];
    let (one, merge) = three
        .joined(three.ada, three.augusta, Some(BTreeSet::from(chosen)))
        .await;
    assert_eq!(one.id, three.ada);
    assert_eq!(
        BTreeSet::from_iter(one.also),
        [three.augusta, three.lovelace].into()
    );
    let whole = three.whole(three.lovelace).await;
    let row = &whole.person;
    assert_eq!(
        ContactId(row.contact_id),
        three.ada,
        "every id leads to them"
    );
    assert_eq!(row.address.as_deref(), Some(AUGUSTA));
    assert_eq!(row.first_name.as_deref(), Some("Augusta"));
    assert_eq!(
        row.phone.as_deref(),
        Some("555 0100"),
        "only one had a phone"
    );
    assert_eq!(row.note.as_deref(), Some("Met in Faro"));
    let tags = whole.tags.iter().map(|tag| tag.name.as_str());
    assert_eq!(
        BTreeSet::from_iter(tags),
        ["Beta", "Customer", "Press", "Speaker"].into()
    );
    assert_eq!(whole.places().len(), 3);
    let (career, ties) = three.bench.story(three.boats, three.ada).await;
    assert_eq!((career.earlier.len(), ties.looks_after.len()), (3, 3));
    let (notes, facts) = three
        .bench
        .with(three.boats, async |people| {
            let notes = people.notes_of(three.ada, 50, 0).await.expect("notes");
            let facts = people.everything_about(three.ada).await.expect("facts");
            (notes.len(), facts)
        })
        .await;
    assert_eq!(notes, 3);
    let value = |name: &str| {
        let mut fields = facts.fields.iter();
        let (_, fact) = fields
            .find(|(field, _)| field.name.as_str() == name)
            .expect("a field");
        fact.as_ref().and_then(fact::Model::value)
    };
    let text = |value: &str| Some(ever_pinler_people_api::FactValue::Text(value.to_owned()));
    assert_eq!(value("people.role"), text("Buyer"), "somebody chose it");
    assert_eq!(
        value("people.country"),
        text("PT"),
        "nobody chose the other one"
    );

    three.bench.host.clock().advance(Duration::days(29));
    three.undone(merge).await.expect("two people");
    is_same(&before, &three.rows().await);
    // Asked twice, the second time changes nothing.
    three.undone(merge).await.expect("it is done");
    is_same(&before, &three.rows().await);

    let txn = three.bench.begin(two_workspaces()[0].id).await;
    let pairs = duplicate::Entity::find()
        .all(txn.conn())
        .await
        .expect("pairs");
    three.bench.undo(txn).await;
    let states: Vec<PairState> = pairs.iter().map(|pair| pair.state).collect();
    assert_eq!(states, [PairState::Different], "nobody proposes them again");
}

#[tokio::test]
async fn nobody_chose_so_the_newer_fact_stands_and_a_detail_stays_and_it_can_be_undone() {
    let three = Three::new().await;
    let before = three.rows().await;
    let (_, merge) = three.joined(three.ada, three.augusta, None).await;
    let row = three.whole(three.ada).await.person;
    assert_eq!(row.address.as_deref(), Some(ADA));
    assert_eq!(row.first_name.as_deref(), Some("Ada"));
    assert_eq!(row.note.as_deref(), Some("Met in Porto"));
    three.undone(merge).await.expect("two people");
    is_same(&before, &three.rows().await);
}

#[tokio::test]
async fn after_30_days_it_is_too_late() {
    let three = Three::new().await;
    let (_, merge) = three.joined(three.ada, three.augusta, None).await;
    let list = async || {
        let list = three.bench.with(three.boats, async |people| {
            people.list_merges(None, 10, 0).await
        });
        let list = list.await.expect("a list");
        assert_eq!(list.len(), 2);
        let now = three.bench.host.context(&PeopleModule).now();
        (list[0].can_undo_until(now), list[0].row.gave.is_some())
    };
    let until = list().await.0.expect("a day");
    three.bench.host.clock().advance(Duration::days(31));
    let too_late = Err("This was more than 30 days ago.".to_owned());
    assert_eq!(three.undone(merge).await, too_late);
    assert_eq!(list().await, (None, true));
    assert!(until < three.bench.host.context(&PeopleModule).now());
    // The night forgets what they had before. That they were merged stays.
    let cx = three.bench.host.context(&PeopleModule);
    for clock in PeopleModule.tasks() {
        clock.handler.run(&cx).await.expect("a night");
    }
    assert_eq!(list().await, (None, false));
    assert_eq!(three.undone(merge).await, too_late);
}

#[tokio::test]
async fn a_later_merge_is_undone_first() {
    let three = Three::new().await;
    let mia = three.bench.added(three.boats, "mia@example.com").await.id;
    let before = three.rows().await;
    let (_, first) = three.joined(three.ada, three.augusta, None).await;
    three.bench.host.clock().advance(Duration::MINUTE);
    let between = three.rows().await;
    let (_, second) = three.joined(mia, three.ada, None).await;
    let refused = three.undone(first).await;
    let sentence = "They were merged with somebody else since. Undo that merge first.";
    assert_eq!(refused, Err(sentence.to_owned()));
    let now = three.bench.host.clock().now();
    let can_undo = async |merge: Uuid| {
        let listed = three.bench.with(three.boats, async |people| {
            people.list_merges(Some(merge), 10, 0).await
        });
        let listed = listed.await.expect("the merges");
        let [one] = &listed[..] else {
            unreachable!("{listed:?}");
        };
        assert_eq!(one.row.id, merge);
        one.can_undo_until(now).is_some()
    };
    assert_eq!(
        [can_undo(first).await, can_undo(second).await],
        [false, true]
    );
    three.undone(second).await.expect("two people");
    is_same(&between, &three.rows().await);
    assert_eq!(
        [can_undo(first).await, can_undo(second).await],
        [true, false]
    );
    three.undone(first).await.expect("two people");
    is_same(&before, &three.rows().await);
}

#[tokio::test]
async fn what_somebody_changed_since_stays_when_a_merge_is_undone() {
    let three = Three::new().await;
    let (_, merge) = three.joined(three.ada, three.augusta, None).await;
    three.bench.host.clock().advance(Duration::HOUR);
    let changes = Profile {
        first_name: Some("Adele".to_owned()),
        // She has this phone number since the merge. A page that sends all it shows once more says nothing about it.
        phone: Some("555 0100".to_owned()),
        ..Profile::default()
    };
    three.bench.changed(three.boats, three.ada, changes).await;
    // Whoever writes a single fact once more says that it is hers.
    let put = PutFacts {
        project: three.boats,
        contact: three.ada,
        facts: vec![a_fact("people.country", "ES")],
        actor: Actor::LocalOwner,
    };
    three.bench.note_facts(put).await.expect("a fact");
    let zone = Profile {
        time_zone: Some("Europe/Lisbon".to_owned()),
        ..Profile::default()
    };
    three.bench.changed(three.boats, three.augusta, zone).await;
    let written = three.bench.with(three.boats, async |people| {
        people
            .add_note(three.augusta, "Called back", Actor::LocalOwner)
            .await
    });
    written.await.expect("a note");
    let change = ChangeTags {
        project: three.boats,
        contacts: vec![three.augusta],
        add: vec!["VIP".to_owned()],
        take_off: Vec::new(),
        actor: Actor::LocalOwner,
    };
    three.bench.tag(change).await.expect("a tag");
    three
        .bench
        .moved(three.boats, three.ada, "ada@four.example.com")
        .await;
    three.undone(merge).await.expect("two people");
    let ada = three.whole(three.ada).await.person;
    assert_eq!(ada.first_name.as_deref(), Some("Adele"));
    assert_eq!(ada.phone, None);
    assert_eq!(ada.country.as_deref(), Some("ES"));
    assert_eq!(ada.address.as_deref(), Some("ada@four.example.com"));
    // Whoever wrote to either id wrote to the one person they were, and that one is the one who stayed.
    assert_eq!(ada.time_zone.as_deref(), Some("Europe/Lisbon"));
    let has = three.whole(three.ada).await.tags;
    assert!(has.iter().any(|tag| tag.name == "VIP"));
    let notes = three.bench.with(three.boats, async |people| {
        people.notes_of(three.ada, 50, 0).await.expect("notes")
    });
    let notes = notes.await;
    assert!(notes.iter().any(|note| note.text == "Called back"));
    let augusta = three.whole(three.augusta).await.person;
    assert_eq!(augusta.phone.as_deref(), Some("555 0100"));
    assert_eq!(augusta.address.as_deref(), Some(AUGUSTA));
}

/// Whoever waits for an undo finds two people afterwards, and means the one whose id they gave.
#[tokio::test]
async fn whoever_waits_for_an_undo_means_the_one_they_asked_for() {
    let acme = two_workspaces()[0].id;
    for everywhere in [false, true] {
        let three = Three::new().await;
        let (_, merge) = three.joined(three.ada, three.augusta, None).await;
        let undoing = three.bench.begin(acme).await;
        let undone = three.undoing(&undoing, merge).await;
        undone.expect("two people");
        let project = (!everywhere).then_some(three.boats);
        erase_beside(&three.bench, undoing, three.augusta, project).await;
        let ada = three.whole(three.ada).await.person;
        assert_eq!(ada.address.as_deref(), Some(ADA), "she was not asked for");
        assert_eq!(ada.first_name.as_deref(), Some("Ada"));
        for gone in [AUGUSTA, LOVELACE] {
            assert_eq!(three.bench.known(three.boats, gone).await, None, "{gone}");
        }
    }

    let three = Three::new().await;
    let (_, merge) = three.joined(three.ada, three.augusta, None).await;
    let undoing = three.bench.begin(acme).await;
    let undone = three.undoing(&undoing, merge).await;
    undone.expect("two people");
    let writing = three.bench.begin(acme).await;
    {
        let mut zone = change(three.boats, three.augusta, None);
        zone.changes.time_zone = Some("Europe/Lisbon".to_owned());
        let written = three.bench.change(&writing, zone);
        tokio::pin!(written);
        let too_early = timeout(Wait::from_millis(300), &mut written).await;
        too_early.expect_err("it waits for the undo");
        three.bench.keep(undoing).await;
        assert_eq!(written.await.id, three.augusta);
    }
    three.bench.keep(writing).await;
    let zone_of = async |of: ContactId| three.whole(of).await.person.time_zone;
    assert_eq!(zone_of(three.ada).await, None);
    assert_eq!(
        zone_of(three.augusta).await.as_deref(),
        Some("Europe/Lisbon")
    );
}

/// Both had worked at one place and look after one thing. Whoever saves the one person they are sees each once, and does
/// not take it away from either of them.
#[tokio::test]
async fn what_both_had_is_still_of_both_after_somebody_saved_it() {
    let three = Three::new().await;
    let save = async |of: ContactId, names: &[&str]| {
        let there = names.iter().map(|name| At::Named {
            site: None,
            name: Some((*name).to_owned()),
        });
        let positions = Positions {
            present: None,
            earlier: there.map(at).collect(),
        };
        let relations = Relations {
            looks_after: names.iter().map(|name| (*name).to_owned()).collect(),
            introduced_by: Vec::new(),
        };
        let saved = three.bench.with(three.boats, async |people| {
            let by = Actor::LocalOwner;
            people.save_positions(of, positions, &by).await?;
            people.save_relations(of, &relations, &by).await
        });
        saved.await.expect("a career");
    };
    for one in [three.ada, three.augusta] {
        save(one, &["The port"]).await;
    }
    let before = three.rows().await;
    let (_, merge) = three.joined(three.ada, three.augusta, None).await;
    three.bench.host.clock().advance(Duration::HOUR);
    save(three.ada, &["The port", "The lock"]).await;
    three.undone(merge).await.expect("two people");
    for (one, many) in [(three.ada, 2), (three.augusta, 1)] {
        let (career, ties) = three.bench.story(three.boats, one).await;
        assert_eq!((career.earlier.len(), ties.looks_after.len()), (many, many));
    }
    let after = three.rows().await;
    let lost: Vec<_> = before.iter().filter(|row| !after.contains(row)).collect();
    assert_eq!(lost, Vec::<&String>::new());
}

/// The company of somebody and the row of the company they work at say the same, also when somebody said it once more
/// between the merge and the undo.
#[tokio::test]
async fn a_company_somebody_said_since_stays_with_its_workplace() {
    let three = Three::new().await;
    let works_at = |name: &str| Profile {
        company: Some(name.to_owned()),
        ..Profile::default()
    };
    three
        .bench
        .changed(three.boats, three.augusta, works_at("The port"))
        .await;
    let (_, merge) = three.joined(three.ada, three.augusta, None).await;
    three.bench.host.clock().advance(Duration::HOUR);
    let said = NewFact {
        observed_at: three.bench.host.context(&PeopleModule).now(),
        ..a_fact("people.company", "The port")
    };
    let put = PutFacts {
        project: three.boats,
        contact: three.ada,
        facts: vec![said],
        actor: Actor::LocalOwner,
    };
    three.bench.note_facts(put).await.expect("a fact");
    three.undone(merge).await.expect("two people");
    let (ada, augusta) = (
        three.whole(three.ada).await.person,
        three.whole(three.augusta).await.person,
    );
    assert_eq!(ada.company.as_deref(), Some("The port"));
    assert!(ada.company_id.is_some());
    assert_eq!(ada.company_id, augusta.company_id);
}

/// A consent is of the person who gave it. They signed up again while they were one with somebody else by mistake, and
/// that one has no consent afterwards.
#[tokio::test]
async fn a_source_stays_with_the_one_it_was_given_for() {
    let three = Three::new().await;
    let (_, merge) = three.joined(three.ada, three.augusta, None).await;
    three.bench.host.clock().advance(Duration::HOUR);
    let form = |place: &str| Source {
        kind: SourceKind::SignedUp,
        place: place.to_owned(),
        host: None,
        at: three.bench.host.context(&PeopleModule).now(),
        basis: Basis::Consent,
        allows_mail: AllowsMail::Yes,
    };
    let mut again = with_address(three.boats, AUGUSTA);
    again.source = form("The newsletter");
    let again = three.bench.person(again).await.expect("a person");
    assert_eq!(again.contact.id, three.ada, "they are one by now");
    let mut shop = change(three.boats, three.augusta, None);
    shop.source = Some(form("The shop"));
    let txn = three.bench.begin(two_workspaces()[0].id).await;
    three.bench.change(&txn, shop).await;
    three.bench.keep(txn).await;
    let consents = async |of: ContactId| {
        let whole = three.whole(of).await;
        let places = whole.places();
        let given = places
            .iter()
            .filter(|row| row.basis == kinds::Basis::Consent);
        let mut given: Vec<_> = given
            .map(|row| (row.place.clone(), row.gave_address))
            .collect();
        given.sort_unstable();
        given
    };
    let both = |gave_address: bool| {
        [
            ("The newsletter".to_owned(), gave_address),
            ("The shop".to_owned(), false),
        ]
    };
    let in_between = "each is there, and neither gave the address the one person has";
    assert_eq!(consents(three.ada).await, both(false), "{in_between}");
    three.undone(merge).await.expect("two people");
    assert_eq!(consents(three.ada).await, []);
    assert_eq!(consents(three.augusta).await, both(true));
}

/// A merge keeps the note it took the place of, and an undo brings it back. So whoever is erased is found in it too.
#[tokio::test]
async fn an_erase_names_the_note_a_merge_keeps() {
    let three = Three::new().await;
    let mia = three.bench.added(three.boats, "mia@example.com").await.id;
    let note = |text: &str| Profile {
        note: Some(text.to_owned()),
        ..Profile::default()
    };
    let asks = note("Ask mia@example.com first");
    three.bench.changed(three.boats, three.ada, asks).await;
    let chosen = BTreeSet::from([Take::Note]);
    three.joined(three.ada, three.augusta, Some(chosen)).await;
    let nora = three.bench.added(three.boats, "nora@example.com").await.id;
    // The one with the note went into somebody else since.
    three.joined(nora, three.ada, None).await;
    let acme = two_workspaces()[0].id;
    let txn = three.bench.begin(acme).await;
    let erased = leave::erase(&txn, acme, mia, None).await;
    let erased = erased.expect("an erase");
    three.bench.keep(txn).await;
    assert_eq!(erased.told.number, 1);
    let named: Vec<_> = erased.told.first.iter().collect();
    let [one] = &named[..] else {
        unreachable!("{named:?}");
    };
    assert_eq!((one.contact, &one.field), (nora, &None));
}

/// Whoever wants to erase somebody hears before that a second person goes with them, and how to keep that one.
#[tokio::test]
async fn before_an_erase_every_merge_that_can_be_undone_is_named() {
    let three = Three::new().await;
    let tools = a_project();
    let acme = two_workspaces()[0].id;
    let two = async |of: ContactId, project: Option<ProjectId>| {
        let txn = three.bench.begin(acme).await;
        let now = three.bench.host.clock().now();
        let found = leave::merged::still_two(&txn, acme, of, project, now).await;
        three.bench.undo(txn).await;
        let found = found.expect("the merges").into_iter();
        let ids = found.map(|one| (one.project, one.stays.contact_id, one.goes.contact_id));
        ids.collect::<Vec<_>>()
    };
    let earlier = (three.boats, three.augusta.uuid(), three.lovelace.uuid());
    // Whichever of the two is asked for, both go.
    for of in [three.augusta, three.lovelace] {
        assert_eq!(two(of, None).await, [earlier]);
        assert_eq!(two(of, Some(three.boats)).await, [earlier]);
    }
    assert_eq!(two(three.ada, None).await, []);

    // The latest first, because it has to be undone before the other one.
    let (_, merge) = three.joined(three.ada, three.augusta, None).await;
    let later = (three.boats, three.ada.uuid(), three.augusta.uuid());
    assert_eq!(two(three.lovelace, None).await, [later, earlier]);
    // Another project knows one of them alone. An erase there takes nobody else, and one everywhere takes all.
    let lovelace = three.bench.added(tools, LOVELACE).await.id;
    assert_eq!(lovelace, three.lovelace);
    assert_eq!(two(lovelace, Some(tools)).await, []);
    assert_eq!(two(lovelace, None).await, [later, earlier]);

    three.undone(merge).await.expect("two people");
    assert_eq!(two(three.ada, None).await, []);
    three.bench.host.clock().advance(Duration::days(31));
    assert_eq!(two(three.augusta, None).await, [], "nobody can undo it");
}

/// Whoever asks what is held about one of the two gets the merge, with what it keeps for an undo.
#[tokio::test]
async fn what_is_held_about_somebody_names_their_merge() {
    let three = Three::new().await;
    let acme = two_workspaces()[0].id;
    let plan = PeopleModule.data_plan().expect("a plan");
    let Personal::Held(plan) = plan.personal() else {
        unreachable!("people are what this module holds");
    };
    let cx = three.bench.host.context(&PeopleModule);
    let txn = three.bench.begin(acme).await;
    for (of, merges) in [(three.augusta, 1), (three.lovelace, 1), (three.ada, 0)] {
        let person = OnePerson {
            ids: vec![of],
            project: None,
            before: None,
        };
        let mut written = Written::default();
        let exported = plan.export_person(&cx, &txn, &person, &mut written).await;
        exported.expect("an export");
        let held = written.0.iter().filter(|table| **table == tables::MERGES);
        assert_eq!(held.count(), merges);
    }
    three.bench.undo(txn).await;
}

/// An erase of somebody leaves nothing of what a merge wrote down about them.
#[tokio::test]
async fn nothing_is_left_of_a_merge_after_an_erase() {
    let three = Three::new().await;
    three.joined(three.ada, three.augusta, None).await;
    let acme = two_workspaces()[0].id;
    let txn = three.bench.begin(acme).await;
    let erased = leave::erase(&txn, acme, three.lovelace, None).await;
    erased.expect("an erase");
    three.bench.keep(txn).await;
    let txn = three.bench.begin(acme).await;
    let merges = merge::Entity::find().all(txn.conn()).await.expect("merges");
    three.bench.undo(txn).await;
    assert_eq!(merges.len(), 0);
    // The shops where they worked have names of their own, so they stay with where they came from.
    let mut left = three.rows().await;
    left.retain(|row| !row.contains("subject: Company"));
    assert_eq!(left, Vec::<String>::new());
}
