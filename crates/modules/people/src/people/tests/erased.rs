// SPDX-License-Identifier: Apache-2.0
//! An erase reaches every id somebody has, and leaves nothing of what others write about them at the same moment. The
//! suite of the contract asks the first of it with facts too, and runs once they are here.

use ever_pinler_core::name::TableName;
use ever_pinler_module_api::{Erasing, ExportSink, OnePerson, Personal, PlanError};
use serde_json::Value;

use super::*;
use crate::tables::{self, tagged};

const HERS: [&str; 3] = [
    "ines@one.example.com",
    "ines@two.example.com",
    "ines@three.example.com",
];

/// A new address for somebody, or only one more place where they come from.
pub(super) fn change(
    project: ProjectId,
    contact: ContactId,
    address: Option<&str>,
) -> UpdateContact {
    UpdateContact {
        project,
        contact,
        changes: Profile::default(),
        address: address.map(Into::into),
        source: Some(a_page(1)),
        actor: Actor::LocalOwner,
    }
}

impl ModuleBench {
    pub(super) async fn change(&self, txn: &TenantTxn, update: UpdateContact) -> Contact {
        let [acme, _] = two_workspaces();
        let changed = self.people().update(&call_in(&acme), txn, update).await;
        changed.expect("an answer").expect("a person")
    }

    pub(super) async fn moved(
        &self,
        project: ProjectId,
        contact: ContactId,
        address: &str,
    ) -> Contact {
        let txn = self.begin(two_workspaces()[0].id).await;
        let moved = self.change(&txn, change(project, contact, Some(address)));
        let moved = moved.await;
        self.keep(txn).await;
        moved
    }

    pub(super) async fn added(&self, project: ProjectId, address: &str) -> Contact {
        let added = self.person(with_address(project, address)).await;
        added.expect("a person").contact
    }

    /// Nobody has one of these addresses, and nobody but the person themselves can bring them back.
    async fn are_erased(&self, projects: &[ProjectId], addresses: &[&str]) {
        for project in projects {
            for address in addresses {
                assert_eq!(self.known(*project, address).await, None, "{address}");
                let back = self.person(with_address(*project, address)).await;
                assert_eq!(back, Err(address_erased()), "{address}");
            }
        }
    }

    /// How many rows are left of people, of where they come from and of who has which tag.
    pub(super) async fn left(&self) -> [usize; 3] {
        let txn = self.begin(two_workspaces()[0].id).await;
        let people = person::Entity::find().all(txn.conn()).await;
        let sources = source::Entity::find().all(txn.conn()).await;
        let tags = tagged::Entity::find().all(txn.conn()).await;
        self.undo(txn).await;
        [
            people.expect("an answer").len(),
            sources.expect("an answer").len(),
            tags.expect("an answer").len(),
        ]
    }
}

/// Runs an erase that has to wait until the other transaction is kept.
pub(super) async fn erase_beside(
    bench: &ModuleBench,
    other: TenantTxn,
    contact: ContactId,
    project: Option<ProjectId>,
) {
    let [acme, _] = two_workspaces();
    let erasing = bench.begin(acme.id).await;
    {
        let erased = leave::erase(&erasing, acme.id, contact, project);
        tokio::pin!(erased);
        let too_early = timeout(Wait::from_millis(300), &mut erased).await;
        too_early.expect_err("it waits for whoever writes about her");
        bench.keep(other).await;
        erased.await.expect("an erase");
    }
    bench.keep(erasing).await;
}

#[tokio::test]
async fn an_erase_goes_from_each_id_to_the_next_one() {
    for role in ROLES {
        let bench = ModuleBench::new(role).await;
        let [acme, _] = two_workspaces();
        let projects = [a_project(), a_project(), a_project()];
        let [boats, tools, press] = projects;
        // Boats knows the first and the second address, tools the second and the third one, and press the third one alone.
        let first = bench.added(boats, HERS[0]).await.id;
        let second = bench.added(tools, HERS[1]).await.id;
        let third = bench.added(press, HERS[2]).await.id;
        assert_eq!(bench.moved(boats, first, HERS[1]).await.also, [second]);
        assert_eq!(bench.moved(tools, second, HERS[2]).await.also, [third]);
        let mia = bench.added(press, "mia@example.com").await;

        let txn = bench.begin(acme.id).await;
        let erased = leave::erase(&txn, acme.id, first, None).await;
        erased.expect("an erase");
        bench.keep(txn).await;
        bench.are_erased(&projects, &HERS).await;
        let known = bench.known(press, "mia@example.com").await;
        assert_eq!(known, Some(mia), "somebody else");
        // Mia came from somewhere, and so did the company behind her address.
        assert_eq!(bench.left().await, [1, 2, 0]);
    }
}

#[tokio::test]
async fn an_id_somebody_gets_during_their_erase_goes_with_them() {
    let [acme, _] = two_workspaces();
    let call = call_in(&acme);
    let projects = [a_project(), a_project()];
    let [boats, tools] = projects;

    // Another project gives her a new address.
    let bench = ModuleBench::new(Role::Runtime).await;
    let first = bench.added(boats, HERS[0]).await.id;
    bench.added(tools, HERS[0]).await;
    let moving = bench.begin(acme.id).await;
    let moved = change(tools, first, Some(HERS[1]));
    bench.change(&moving, moved).await;
    erase_beside(&bench, moving, first, None).await;
    bench.are_erased(&projects, &HERS[..2]).await;
    assert_eq!(bench.left().await, [0; 3]);

    // Or it finds that she is one with somebody it knows, who stays.
    let bench = ModuleBench::new(Role::Runtime).await;
    let first = bench.added(boats, HERS[0]).await.id;
    bench.added(tools, HERS[0]).await;
    let other = bench.added(tools, HERS[2]).await.id;
    let merging = bench.begin(acme.id).await;
    let merge = MergeContacts {
        project: tools,
        stays: other,
        goes: first,
        actor: Actor::LocalOwner,
    };
    let merged = bench.people().merge(&call, &merging, merge).await;
    merged.expect("an answer").expect("one person");
    erase_beside(&bench, merging, first, None).await;
    let hers = [HERS[0], HERS[2]];
    bench.are_erased(&projects, &hers).await;
    assert_eq!(bench.left().await, [0; 3]);
}

#[tokio::test]
async fn what_is_written_about_somebody_during_their_erase_goes_with_them() {
    let [acme, _] = two_workspaces();
    for everywhere in [false, true] {
        let bench = ModuleBench::new(Role::Runtime).await;
        let boats = a_project();
        let project = (!everywhere).then_some(boats);
        let ines = bench.added(boats, HERS[0]).await.id;
        let writing = bench.begin(acme.id).await;
        bench.change(&writing, change(boats, ines, None)).await;
        erase_beside(&bench, writing, ines, project).await;
        assert_eq!(bench.left().await, [0; 3], "her new place");

        let mia = bench.added(boats, "mia@example.com").await.id;
        let writing = bench.begin(acme.id).await;
        let press = tags(boats, &[mia], &["Press".to_owned()]);
        let people = bench.people();
        let tagged = people.tag(&call_in(&acme), &writing, press).await;
        assert_eq!(tagged, Ok(Ok(TagsChanged { changed: 1 })));
        erase_beside(&bench, writing, mia, project).await;
        assert_eq!(bench.left().await, [0; 3], "her new tag");
    }
}

#[tokio::test]
async fn the_address_of_somebody_who_was_removed_is_kept_for_them() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let [acme, _] = two_workspaces();
    let boats = a_project();
    let ines = bench.added(boats, HERS[0]).await.id;
    bench.moved(boats, ines, HERS[1]).await;
    let mia = bench.added(boats, "mia@example.com").await;
    let txn = bench.begin(acme.id).await;
    let removed = person::Entity::update_many()
        .col_expr(person::Column::RemovedAt, Expr::value(TEST_NOW))
        .filter(person::Column::ContactId.eq(ines.uuid()))
        .exec(txn.conn());
    removed.await.expect("removed");
    bench.keep(txn).await;

    // The first one leads to her, and the second one is the one she has.
    for address in [HERS[0], HERS[1]] {
        let txn = bench.begin(acme.id).await;
        let wanted = change(boats, mia.id, Some(address));
        let refused = bench.people().update(&call_in(&acme), &txn, wanted).await;
        bench.keep(txn).await;
        let refused = refused.expect("an answer").expect_err("it is hers");
        assert_eq!(refused.code, "address_removed", "{address}");
        let mias = bench.known(boats, "mia@example.com").await;
        assert_eq!(mias.as_ref(), Some(&mia), "nothing changed");
    }
}

/// The tables an export wrote rows of.
#[derive(Default)]
pub(super) struct Written(pub(super) Vec<TableName>);

#[async_trait]
impl ExportSink for Written {
    async fn row(&mut self, table: &TableName, row: Value) -> Result<(), PlanError> {
        assert!(row.is_object(), "{row}");
        self.0.push(table.clone());
        Ok(())
    }
}

#[tokio::test]
async fn the_plan_for_one_person_gives_out_what_is_held_and_erases_it() {
    let [acme, _] = two_workspaces();
    for everywhere in [false, true] {
        let bench = ModuleBench::new(Role::Runtime).await;
        let boats = a_project();
        let ines = bench.added(boats, HERS[0]).await.id;
        let mia = bench.added(boats, "mia@example.com").await.id;
        bench.past(boats, ines, "Birch Boats", Some(mia)).await;
        let press = tags(boats, &[ines], &["Press".to_owned()]);
        bench.tag(press).await.expect("a tag");

        let plan = PeopleModule.data_plan().expect("a plan");
        let Personal::Held(plan) = plan.personal() else {
            unreachable!("people are what this module holds");
        };
        let person = OnePerson {
            ids: vec![ines],
            project: (!everywhere).then_some(boats),
            before: None,
        };
        let cx = bench.host.context(&PeopleModule);
        let txn = bench.begin(acme.id).await;
        let mut written = Written::default();
        let exported = plan.export_person(&cx, &txn, &person, &mut written).await;
        exported.expect("an export");
        assert_eq!(
            written.0,
            [
                tables::PERSONS,
                tables::SOURCES,
                tables::TAGGED,
                tables::POSITIONS,
                // What she looks after, and who introduced her.
                tables::RELATIONS,
                tables::RELATIONS,
            ]
        );
        if !everywhere {
            // In one project only the erase itself takes them away.
            let erased = leave::erase(&txn, acme.id, ines, Some(boats)).await;
            assert!(erased.expect("an erase").was_there);
            let again = leave::erase(&txn, acme.id, ines, Some(boats)).await;
            assert_eq!(again.expect("an answer"), Erased::default());
        }
        for _ in 0..2 {
            let erased = plan.erase_person(&cx, &txn, &person).await;
            assert_eq!(erased.expect("an erase"), Erasing::Done);
        }
        let mut written = Written::default();
        let exported = plan.export_person(&cx, &txn, &person, &mut written).await;
        exported.expect("an export");
        assert_eq!(written.0, [], "nothing is left of her");
        bench.keep(txn).await;
        // The company behind Mia's address came from somewhere too, and somebody typed the one where Ines worked.
        assert_eq!(bench.left().await, [1, 3, 0], "Mia stays");
    }
}

/// The host asks every module some time after the erase. In one project the person keeps the id, and may be back by then.
#[tokio::test]
async fn somebody_who_is_back_in_a_project_is_not_erased_once_more() {
    let [acme, _] = two_workspaces();
    let bench = ModuleBench::new(Role::Runtime).await;
    let boats = a_project();
    let ines = bench.added(boats, HERS[0]).await.id;
    let txn = bench.begin(acme.id).await;
    let erased = leave::erase(&txn, acme.id, ines, Some(boats)).await;
    erased.expect("an erase");
    bench.keep(txn).await;
    assert_eq!(bench.added(boats, HERS[0]).await.id, ines);

    let plan = PeopleModule.data_plan().expect("a plan");
    let Personal::Held(plan) = plan.personal() else {
        unreachable!("people are what this module holds");
    };
    let person = OnePerson {
        ids: vec![ines],
        project: Some(boats),
        before: None,
    };
    let txn = bench.begin(acme.id).await;
    let cx = bench.host.context(&PeopleModule);
    let asked = plan.erase_person(&cx, &txn, &person).await;
    assert_eq!(asked.expect("an answer"), Erasing::Done);
    for (project, is_back) in [
        (Some(boats), true),
        (Some(a_project()), false),
        (None, false),
    ] {
        let person = OnePerson {
            project,
            ..person.clone()
        };
        assert_eq!(plan.is_back(&cx, &txn, &person).await, Ok(is_back));
    }
    bench.keep(txn).await;
    assert!(bench.known(boats, HERS[0]).await.is_some(), "she is there");
}
