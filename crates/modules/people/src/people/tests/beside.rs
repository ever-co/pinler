// SPDX-License-Identifier: Apache-2.0
//! Two requests at the same moment: one more source beside a new address, and a tag that is given while it goes.

use ever_pinler_core::contract::Failure;
use ever_pinler_module_api::ModuleContext;

use super::erased::{change, erase_beside};
use super::*;
use crate::tables::{note, tag};

const HER_FIRST: &str = "ines@one.example.com";
const HER_NEXT: &str = "ines@two.example.com";

pub(super) fn people<'a>(
    cx: &'a ModuleContext,
    txn: &'a TenantTxn,
    project: ProjectId,
) -> People<'a> {
    People { cx, txn, project }
}

/// Waits a moment, in which the other one is not done, because it needs what a transaction still holds.
async fn waits<T>(other: impl Future<Output = T>) {
    let done = timeout(Wait::from_millis(300), other).await;
    assert!(done.is_err(), "it waits for the other one");
}

#[tokio::test]
async fn one_more_source_brings_no_old_address_back() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let cx = bench.host.context(&PeopleModule);
    let [acme, _] = two_workspaces();
    let boats = a_project();
    let ines = bench.added(boats, HER_FIRST).await.id;

    let moving = bench.begin(acme.id).await;
    let moved = change(boats, ines, Some(HER_NEXT));
    bench.change(&moving, moved).await;
    let noting = bench.begin(acme.id).await;
    {
        let here = people(&cx, &noting, boats);
        let noted = here.add_source(ines, a_page(2), None, Actor::LocalOwner);
        tokio::pin!(noted);
        waits(&mut noted).await;
        bench.keep(moving).await;
        noted.await.expect("one more source");
    }
    bench.keep(noting).await;
    let known = bench.known(boats, HER_NEXT).await.expect("Ines");
    assert_eq!(known.id, ines);
    assert_eq!(known.address, Address::parse(HER_NEXT).ok());
    let pages = known.sources.iter().filter(|one| one.brought_address);
    assert_eq!(pages.count(), 2, "both speak for the new address");
}

#[tokio::test]
async fn a_note_written_during_an_erase_goes_with_them() {
    for everywhere in [false, true] {
        let bench = ModuleBench::new(Role::Runtime).await;
        let cx = bench.host.context(&PeopleModule);
        let [acme, _] = two_workspaces();
        let boats = a_project();
        let ines = bench.added(boats, HER_FIRST).await.id;
        let writing = bench.begin(acme.id).await;
        let here = people(&cx, &writing, boats);
        let written = here.add_note(ines, "Hello", Actor::LocalOwner).await;
        written.expect("a note");
        let project = (!everywhere).then_some(boats);
        erase_beside(&bench, writing, ines, project).await;
        assert_eq!(bench.left().await, [0; 3]);
        let txn = bench.begin(acme.id).await;
        let notes = note::Entity::find().all(txn.conn()).await;
        assert_eq!(notes.expect("an answer").len(), 0);
        bench.undo(txn).await;
    }
}

/// Ines has Press, and Mia gets it while it goes.
struct Going {
    bench: ModuleBench,
    boats: ProjectId,
    mia: ContactId,
    press: Uuid,
    journalists: Uuid,
}

impl Going {
    async fn new() -> Self {
        let bench = ModuleBench::new(Role::Runtime).await;
        let boats = a_project();
        let ines = bench.added(boats, HER_FIRST).await.id;
        let mia = bench.added(boats, "mia@example.com").await.id;
        let both = ["Press".to_owned(), "Journalists".to_owned()];
        let given = bench.tag(tags(boats, &[ines], &both)).await;
        assert_eq!(given, Ok(TagsChanged { changed: 1 }));
        let txn = bench.begin(two_workspaces()[0].id).await;
        let known = tag::Entity::find().all(txn.conn()).await.expect("tags");
        bench.undo(txn).await;
        let named = |name: &str| known.iter().find(|tag| tag.name == name).expect("a tag").id;
        Self {
            boats,
            mia,
            press: named("Press"),
            journalists: named("Journalists"),
            bench,
        }
    }

    /// Joins Press into Journalists, or takes it out of the project.
    async fn goes(&self, cx: &ModuleContext, txn: &TenantTxn, is_joined: bool) {
        let here = people(cx, txn, self.boats);
        let gone = if is_joined {
            here.join_tags(self.press, self.journalists).await
        } else {
            here.remove_tag(self.press).await
        };
        gone.expect("a tag that goes");
    }

    async fn give(&self, txn: &TenantTxn) -> Answer<Result<TagsChanged, Problem>> {
        let [acme, _] = two_workspaces();
        let press = tags(self.boats, &[self.mia], &["Press".to_owned()]);
        self.bench.people().tag(&call_in(&acme), txn, press).await
    }

    async fn has(&self) -> Vec<String> {
        let mia = self.bench.known(self.boats, "mia@example.com").await;
        mia.expect("Mia").tags
    }
}

#[tokio::test]
async fn a_tag_somebody_gets_while_it_goes_goes_with_the_others() {
    for (is_joined, expected) in [(true, vec!["Journalists"]), (false, Vec::new())] {
        let going = Going::new().await;
        let cx = going.bench.host.context(&PeopleModule);
        let [acme, _] = two_workspaces();
        let giving = going.bench.begin(acme.id).await;
        let given = going.give(&giving).await.expect("an answer");
        assert_eq!(given, Ok(TagsChanged { changed: 1 }));
        let leaving = going.bench.begin(acme.id).await;
        {
            let gone = going.goes(&cx, &leaving, is_joined);
            tokio::pin!(gone);
            waits(&mut gone).await;
            going.bench.keep(giving).await;
            gone.await;
        }
        going.bench.keep(leaving).await;
        assert_eq!(going.has().await, expected);
    }
}

#[tokio::test]
async fn a_tag_that_is_gone_is_given_at_the_next_try() {
    for is_joined in [true, false] {
        let going = Going::new().await;
        let cx = going.bench.host.context(&PeopleModule);
        let [acme, _] = two_workspaces();
        let leaving = going.bench.begin(acme.id).await;
        going.goes(&cx, &leaving, is_joined).await;
        let giving = going.bench.begin(acme.id).await;
        {
            let given = going.give(&giving);
            tokio::pin!(given);
            waits(&mut given).await;
            going.bench.keep(leaving).await;
            let error = given.await.expect_err("the tag is gone");
            assert_eq!(error.kind, Failure::Retry, "{error:?}");
        }
        going.bench.undo(giving).await;
        assert_eq!(going.has().await, Vec::<String>::new());

        let again = going.bench.begin(acme.id).await;
        let given = going.give(&again).await.expect("an answer");
        assert_eq!(given, Ok(TagsChanged { changed: 1 }));
        going.bench.keep(again).await;
        assert_eq!(going.has().await, ["Press"]);
    }
}
