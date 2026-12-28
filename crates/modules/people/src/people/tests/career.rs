// SPDX-License-Identifier: Apache-2.0
//! Where somebody worked and who introduced them, when two turn out to be one person and when one of them is erased.

use ever_pinler_people_api::CompanyId;
use time::macros::date;

use super::*;
use crate::companies::change::CompanyChange;
use crate::or_nothing::OrNothing;
use crate::people::positions::{At, Career, Position, Positions};
use crate::people::relations::{Introducer, Relations, Ties};
use crate::tables::{company, position, relation};

/// A position by the company alone.
pub(super) fn at(company: At) -> Position {
    Position {
        path: "earlier.0".to_owned(),
        at: Some(company),
        role: None,
        from: None,
        to: None,
    }
}

fn earlier(positions: Vec<Position>) -> Positions {
    Positions {
        present: None,
        earlier: positions,
    }
}

impl ModuleBench {
    /// Does something with the people of a project, and keeps it.
    pub(super) async fn with<T>(
        &self,
        project: ProjectId,
        work: impl AsyncFnOnce(People<'_>) -> T,
    ) -> T {
        let [acme, _] = two_workspaces();
        let cx = self.host.context(&PeopleModule);
        let txn = self.begin(acme.id).await;
        let people = People {
            cx: &cx,
            txn: &txn,
            project,
        };
        let done = work(people).await;
        self.keep(txn).await;
        done
    }

    /// Writes down that somebody worked here once and what they look after, and who introduced them.
    pub(super) async fn past(
        &self,
        project: ProjectId,
        of: ContactId,
        company: &str,
        by: Option<ContactId>,
    ) {
        let [acme, _] = two_workspaces();
        let cx = self.host.context(&PeopleModule);
        let txn = self.begin(acme.id).await;
        let people = People {
            cx: &cx,
            txn: &txn,
            project,
        };
        let earlier = Position {
            path: "earlier.0".to_owned(),
            at: Some(At::Named {
                site: None,
                name: Some(company.to_owned()),
            }),
            role: None,
            from: None,
            to: None,
        };
        let positions = Positions {
            present: None,
            earlier: vec![earlier],
        };
        let saved = people.save_positions(of, positions, &Actor::LocalOwner);
        saved.await.expect("positions");
        let relations = Relations {
            looks_after: vec![format!("The shop of {company}")],
            introduced_by: by.map(Introducer::Known).into_iter().collect(),
        };
        let saved = people.save_relations(of, &relations, &Actor::LocalOwner);
        saved.await.expect("relations");
        self.keep(txn).await;
    }

    pub(super) async fn story(&self, project: ProjectId, of: ContactId) -> (Career, Ties) {
        let [acme, _] = two_workspaces();
        let cx = self.host.context(&PeopleModule);
        let txn = self.begin(acme.id).await;
        let people = People {
            cx: &cx,
            txn: &txn,
            project,
        };
        let whole = people.one(of).await.expect("a person");
        let career = people.career_of(&whole).await.expect("a career");
        let ties = people.ties_of(&whole).await.expect("relations");
        self.undo(txn).await;
        (career, ties)
    }
}

#[tokio::test]
async fn whoever_was_two_people_keeps_the_past_of_both_and_an_erase_takes_all_of_it() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let [acme, _] = two_workspaces();
    let boats = a_project();
    let add = async |address: &str| {
        let person = bench.person(with_address(boats, address)).await;
        person.expect("a person").contact.id
    };
    let ada = add("ada@example.com").await;
    let also = add("ada@boats.example.com").await;
    let mia = add("mia@example.com").await;
    bench.past(boats, ada, "Birch Boats", Some(mia)).await;
    bench.past(boats, also, "Cedar Tools", Some(ada)).await;
    bench.past(boats, mia, "Cedar Tools", Some(also)).await;

    let txn = bench.begin(acme.id).await;
    let merge = MergeContacts {
        project: boats,
        stays: ada,
        goes: also,
        actor: Actor::LocalOwner,
    };
    let merged = bench.people().merge(&call_in(&acme), &txn, merge).await;
    merged.expect("an answer").expect("one person");
    bench.keep(txn).await;

    for id in [ada, also] {
        let (career, ties) = bench.story(boats, id).await;
        let names = career.earlier.into_iter().map(|one| one.company);
        let names = names.map(|company| company.expect("a company").name);
        let mut names: Vec<String> = names.flatten().collect();
        names.sort_unstable();
        assert_eq!(names, ["Birch Boats", "Cedar Tools"]);
        assert_eq!(ties.looks_after.len(), 2);
        // Nobody introduced herself.
        let of = |others: Vec<crate::people::relations::Other>| {
            let ids = others.into_iter().map(|other| other.id);
            ids.collect::<Vec<_>>()
        };
        assert_eq!(of(ties.introduced_by), [Some(mia.uuid())]);
        assert_eq!(of(ties.introduced), [Some(mia.uuid())]);
    }

    let txn = bench.begin(acme.id).await;
    let erased = leave::erase(&txn, acme.id, ada, None).await;
    erased.expect("an erase");
    bench.keep(txn).await;
    let txn = bench.begin(acme.id).await;
    let positions = position::Entity::find().all(txn.conn()).await;
    let positions = positions.expect("an answer").into_iter();
    let left: Vec<_> = positions.map(|row| row.contact_id).collect();
    assert_eq!(left, [mia.uuid()]);
    let relations = relation::Entity::find().all(txn.conn()).await;
    let relations = relations.expect("an answer").into_iter();
    let left: Vec<_> = relations
        .map(|row| (row.contact_id, row.other_id))
        .collect();
    assert_eq!(left, [(mia.uuid(), None)], "only what she looks after");
}

/// Whoever was put at a company stays there when they only get another address.
#[tokio::test]
async fn a_new_address_leaves_somebody_where_they_were_put() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let boats = a_project();
    let mut companies = Vec::new();
    for (site, name) in [
        ("birch.example.com", "Birch Boats"),
        ("birch.example.org", "Birch Boats"),
        ("elm.example.com", ""),
    ] {
        let company = bench.company(boats, Some(site), name).await.company.id;
        companies.push(company);
    }
    // One of two companies with one name, and one that has no name.
    for (place, address) in [(1, "ada@example.org"), (2, "eva@example.org")] {
        let person = bench.person(with_address(boats, address)).await;
        let person = person.expect("a person").contact.id;
        let since = date!(2024 - 03 - 01);
        let present = Position {
            from: Some(since),
            ..at(At::Known(companies[place].uuid()))
        };
        let positions = Positions {
            present: Some(OrNothing::This(present)),
            earlier: Vec::new(),
        };
        let saved = bench.with(boats, async |people| {
            let saved = people.save_positions(person, positions, &Actor::LocalOwner);
            saved.await
        });
        saved.await.expect("positions");
        let address = format!("{place}@cedar.example.com");
        bench.moved(boats, person, &address).await;
        let there = bench.workplace(boats, person).await;
        assert_eq!(there, Some(companies[place].uuid()));
        let (career, _) = bench.story(boats, person).await;
        assert_eq!(career.present.expect("a position").from, Some(since));
    }
    // And one that has another name now.
    let (tom, there) = bench
        .worker(boats, "tom@example.org", Some("Fir Works"))
        .await;
    let change = CompanyChange {
        name: Some("Fir Shipyard".to_owned()),
        ..CompanyChange::default()
    };
    let company = CompanyId(there.expect("a company"));
    let changed = bench.with(boats, async |people| {
        let changed = people.change_company(company, change, &Actor::LocalOwner);
        changed.await
    });
    changed.await.expect("another name");
    bench.moved(boats, tom, "tom@cedar.example.com").await;
    assert_eq!(bench.workplace(boats, tom).await, there);
}

#[tokio::test]
async fn a_company_of_somebody_real_is_not_made_up() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let boats = a_project();
    let mut companies = Vec::new();
    for name in ["Birch Boats", "Birch Group"] {
        companies.push(bench.company(boats, None, name).await.company.id);
    }
    bench
        .with(boats, async |people| {
            company::Entity::update_many()
                .col_expr(company::Column::Example, Expr::value(true))
                .filter(people.companies())
                .exec(people.txn.conn())
                .await
        })
        .await
        .expect("two examples");
    let ada = bench.person(with_address(boats, "ada@example.com")).await;
    let ada = ada.expect("a person").contact.id;
    let [birch, group] = companies[..] else {
        panic!("two companies");
    };
    let saved = bench.with(boats, async |people| {
        let positions = earlier(vec![at(At::Known(birch.uuid()))]);
        let saved = people.save_positions(ada, positions, &Actor::LocalOwner);
        saved.await
    });
    saved.await.expect("positions");
    let examples = async || {
        let rows = bench.companies_of(boats).await.into_iter();
        let examples = rows.filter(|row| row.example);
        examples.map(|row| row.id).collect::<Vec<_>>()
    };
    assert_eq!(examples().await, [group.uuid()]);
    let owned = bench.with(boats, async |people| {
        let change = CompanyChange {
            belongs_to: Some(OrNothing::This(group.uuid())),
            ..CompanyChange::default()
        };
        let changed = people.change_company(birch, change, &Actor::LocalOwner);
        changed.await
    });
    owned.await.expect("an owner");
    assert_eq!(examples().await, [] as [Uuid; 0]);
}

/// Somebody who was two people is told each line once. They can have more of them than anybody can write down, and those
/// may stay.
#[tokio::test]
async fn whoever_was_two_people_can_have_more_than_the_limit() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let [acme, _] = two_workspaces();
    let boats = a_project();
    let birch = bench.company(boats, None, "Birch Boats").await.company.id;
    let shop = |number: usize| format!("Shop {number}");
    let was = |number: usize| Position {
        role: Some(format!("Role {number}")),
        ..at(At::Known(birch.uuid()))
    };
    let looks_after = |shops: std::ops::Range<usize>| Relations {
        looks_after: shops.map(shop).collect(),
        introduced_by: Vec::new(),
    };
    let mut people = Vec::new();
    for (address, numbers) in [("ada@example.com", 0..15), ("ada@example.org", 10..25)] {
        let person = bench.person(with_address(boats, address)).await;
        let person = person.expect("a person").contact.id;
        let saved = bench.with(boats, async |people| {
            let positions = earlier(numbers.clone().map(was).collect());
            let saved = people.save_positions(person, positions, &Actor::LocalOwner);
            saved.await.expect("positions");
            let relations = looks_after(numbers);
            let saved = people.save_relations(person, &relations, &Actor::LocalOwner);
            saved.await.expect("relations");
        });
        saved.await;
        people.push(person);
    }
    let merge = MergeContacts {
        project: boats,
        stays: people[0],
        goes: people[1],
        actor: Actor::LocalOwner,
    };
    let txn = bench.begin(acme.id).await;
    let merged = bench.people().merge(&call_in(&acme), &txn, merge).await;
    merged.expect("an answer").expect("one person");
    bench.keep(txn).await;
    let ada = people[0];
    let (career, ties) = bench.story(boats, ada).await;
    assert_eq!((career.earlier.len(), ties.looks_after.len()), (25, 25));

    for (count, is_fine) in [(25, true), (22, true), (23, false), (20, true), (21, false)] {
        let saved = bench.with(boats, async |people| {
            let positions = earlier((0..count).map(was).collect());
            let relations = looks_after(0..count);
            let positions = people.save_positions(ada, positions, &Actor::LocalOwner);
            let positions = positions.await.is_ok();
            let relations = people.save_relations(ada, &relations, &Actor::LocalOwner);
            (positions, relations.await.is_ok())
        });
        assert_eq!(saved.await, (is_fine, is_fine), "{count}");
    }
}

/// What leads to somebody who was removed is not told, so nobody can send it back, and it is not taken for gone.
#[tokio::test]
async fn what_leads_to_somebody_who_was_removed_stays() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let boats = a_project();
    let mia = bench.person(with_address(boats, "mia@example.com")).await;
    let mia = mia.expect("a person").contact.id;
    let ada = bench.person(with_address(boats, "ada@example.com")).await;
    let ada = ada.expect("a person").contact.id;
    bench.past(boats, ada, "Birch Boats", Some(mia)).await;
    let removed = async |at: Option<time::OffsetDateTime>| {
        let changed = bench.with(boats, async |people| {
            let row = people.hold(mia).await.expect("an answer").expect("Mia");
            let mut row = row.into_active_model();
            row.removed_at = sea_orm::Set(at);
            row.update(people.txn.conn()).await
        });
        changed.await.expect("a change");
    };
    removed(Some(TEST_NOW)).await;
    let (_, ties) = bench.story(boats, ada).await;
    assert_eq!(ties.introduced_by, []);
    let relations = Relations {
        looks_after: Vec::new(),
        introduced_by: Vec::new(),
    };
    let saved = bench.with(boats, async |people| {
        let saved = people.save_relations(ada, &relations, &Actor::LocalOwner);
        saved.await
    });
    saved.await.expect("relations");
    removed(None).await;
    let (_, ties) = bench.story(boats, ada).await;
    assert_eq!(ties.looks_after, [] as [&str; 0]);
    let ids: Vec<_> = ties.introduced_by.iter().map(|other| other.id).collect();
    assert_eq!(ids, [Some(mia.uuid())]);
}

#[tokio::test]
async fn whom_somebody_introduced_is_a_list_with_an_end() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let boats = a_project();
    let mia = bench.person(with_address(boats, "mia@example.com")).await;
    let mia = mia.expect("a person").contact.id;
    let added = bench.with(boats, async |people| {
        for one in 0..101 {
            let wanted = with_address(boats, &format!("one{one}@example.com"));
            let found = people.find_or_create(&wanted).await.expect("a person");
            let relations = Relations {
                looks_after: Vec::new(),
                introduced_by: vec![Introducer::Known(mia)],
            };
            let id = found.contact.id;
            let saved = people.save_relations(id, &relations, &Actor::LocalOwner);
            saved.await.expect("relations");
        }
    });
    added.await;
    let (_, ties) = bench.story(boats, mia).await;
    assert_eq!((ties.introduced.len(), ties.introduced_count), (100, 101));
}
