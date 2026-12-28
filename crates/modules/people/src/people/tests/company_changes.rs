// SPDX-License-Identifier: Apache-2.0
//! What somebody types about a company, beside what else happens to it at the same moment.

use ever_pinler_people_api::CompanyId;

use super::beside::people;
use super::companies::a_fact;
use super::*;
use crate::companies::change::CompanyChange;
use crate::companies::facts::{TECHNOLOGY, Typed};
use crate::or_nothing::OrNothing;

fn uses(technology: &str) -> CompanyChange {
    CompanyChange {
        facts: vec![Typed {
            path: "technologies.add.0".to_owned(),
            name: TECHNOLOGY,
            text: Some(technology.to_owned()),
        }],
        ..CompanyChange::default()
    }
}

fn now_at(site: &str) -> CompanyChange {
    CompanyChange {
        site: Some(site.to_owned()),
        ..CompanyChange::default()
    }
}

/// Somebody can say that a company uses again what it stopped to use.
#[tokio::test]
async fn a_company_uses_again_what_it_stopped_to_use() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let [acme, _] = two_workspaces();
    let boats = a_project();
    let birch = bench.company(boats, None, "Birch Boats").await.company.id;
    let mut ended = a_fact("people.company-technology", "PostgreSQL");
    ended.ends_at = Some(TEST_NOW);
    let noted = bench.note_about(boats, birch, vec![ended]).await;
    noted.expect("a fact that ended");
    let txn = bench.begin(acme.id).await;
    let cx = bench.host.context(&PeopleModule);
    let people = People {
        cx: &cx,
        txn: &txn,
        project: boats,
    };
    let ids = BTreeSet::from([birch.uuid()]);
    let before = people.known_facts(Subject::Company, &ids, None).await;
    assert_eq!(before.expect("an answer").len(), 0);
    let actor = Actor::LocalOwner;
    let changed = people.change_company(birch, uses("PostgreSQL"), &actor);
    changed.await.expect("a change");
    let after = people.known_facts(Subject::Company, &ids, None).await;
    let after = after.expect("an answer");
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].ends_at, None);
    bench.keep(txn).await;
}

/// Whoever comes second is told to read again, and no broken rule of a table reaches them.
#[tokio::test]
async fn two_who_type_one_site_at_once_do_not_both_get_it() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let [acme, _] = two_workspaces();
    let boats = a_project();
    let birch = bench.company(boats, None, "Birch Boats").await.company.id;
    let cedar = bench.company(boats, None, "Cedar Tools").await.company.id;
    let cx = bench.host.context(&PeopleModule);
    let actor = Actor::LocalOwner;
    let first = bench.begin(acme.id).await;
    let second = bench.begin(acme.id).await;
    let site = "birch.example.com";
    let there = people(&cx, &first, boats);
    let changed = there.change_company(birch, now_at(site), &actor);
    changed.await.expect("a change");
    let halt = {
        let there = people(&cx, &second, boats);
        let late = there.change_company(cedar, now_at(site), &actor);
        tokio::pin!(late);
        let too_early = timeout(Wait::from_millis(300), &mut late).await;
        too_early.expect_err("it waits for the first one");
        bench.keep(first).await;
        late.await.expect_err("somebody else has the site")
    };
    assert!(matches!(halt, Halt::Overtaken), "{halt:?}");
    bench.undo(second).await;

    let third = bench.begin(acme.id).await;
    let there = people(&cx, &third, boats);
    let refused = there.change_company(cedar, now_at(site), &actor);
    let refused = refused.await.expect_err("the site is taken");
    let is_named = matches!(&refused, Halt::Refused(problem) if problem.code == "site_taken");
    assert!(is_named, "{refused:?}");
}

/// Two companies cannot come to belong to each other, also when two people say so at the same moment.
#[tokio::test]
async fn two_companies_never_belong_to_each_other() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let [acme, _] = two_workspaces();
    let boats = a_project();
    let birch = bench.company(boats, None, "Birch Boats").await.company.id;
    let cedar = bench.company(boats, None, "Cedar Tools").await.company.id;
    let cx = bench.host.context(&PeopleModule);
    let actor = Actor::LocalOwner;
    let below = |owner: CompanyId| CompanyChange {
        belongs_to: Some(OrNothing::This(owner.uuid())),
        ..CompanyChange::default()
    };
    let first = bench.begin(acme.id).await;
    let second = bench.begin(acme.id).await;
    let there = people(&cx, &first, boats);
    let changed = there.change_company(birch, below(cedar), &actor);
    changed.await.expect("an owner");
    let halt = {
        let there = people(&cx, &second, boats);
        let late = there.change_company(cedar, below(birch), &actor);
        tokio::pin!(late);
        let too_early = timeout(Wait::from_millis(300), &mut late).await;
        too_early.expect_err("it waits for the first one");
        bench.keep(first).await;
        late.await.expect_err("it would belong to itself")
    };
    let Halt::Refused(problem) = halt else {
        panic!("{halt:?}");
    };
    assert_eq!(problem.errors[0].path, "belongsTo");
}
