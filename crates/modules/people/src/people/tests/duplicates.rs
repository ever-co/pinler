// SPDX-License-Identifier: Apache-2.0
//! What becomes of a pair when one of the two is merged, erased or not alike any more.

use std::collections::BTreeSet;

use ever_pinler_core::scope::TenantScope;
use ever_pinler_people_api::FillRule;

use super::companies::a_fact;
use super::erased::change;
use super::*;
use crate::same::compare::compare;
use crate::tables::duplicate::{self, PairState, Reason};

impl ModuleBench {
    async fn compared(&self, project: ProjectId) {
        let cx = self.host.context(&PeopleModule);
        let scope = TenantScope::for_workspace(two_workspaces()[0].id);
        let done = compare(&cx, &scope, project).await;
        done.expect("compared");
    }

    async fn pairs(&self) -> Vec<duplicate::Model> {
        let txn = self.begin(two_workspaces()[0].id).await;
        let pairs = duplicate::Entity::find()
            .order_by_asc(duplicate::Column::Id)
            .all(txn.conn())
            .await;
        self.undo(txn).await;
        pairs.expect("an answer")
    }

    /// The two of each pair, the smaller id first.
    async fn both(&self) -> Vec<[ContactId; 2]> {
        let pairs = self.pairs().await.into_iter();
        pairs
            .map(|row| [ContactId(row.one), ContactId(row.other)])
            .collect()
    }

    /// Somebody says that the two of the only pair are different.
    async fn apart(&self, project: ProjectId) {
        let [acme, _] = two_workspaces();
        let cx = self.host.context(&PeopleModule);
        let pair = self.pairs().await[0].id;
        let txn = self.begin(acme.id).await;
        let people = People {
            cx: &cx,
            txn: &txn,
            project,
        };
        let kept = people.keep_apart(pair, &Actor::LocalOwner).await;
        kept.expect("a pair");
        self.keep(txn).await;
    }

    async fn merged(&self, project: ProjectId, stays: ContactId, goes: ContactId) {
        let [acme, _] = two_workspaces();
        let txn = self.begin(acme.id).await;
        let merge = MergeContacts {
            project,
            stays,
            goes,
            actor: Actor::LocalOwner,
        };
        let merged = self.people().merge(&call_in(&acme), &txn, merge).await;
        merged.expect("an answer").expect("one person");
        self.keep(txn).await;
    }
}

fn pair(one: ContactId, other: ContactId) -> [ContactId; 2] {
    [one.min(other), one.max(other)]
}

#[tokio::test]
async fn a_pair_follows_a_merge_and_goes_with_an_erase() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let [acme, _] = two_workspaces();
    let boats = a_project();
    let ines = bench.added(boats, "ines@example.com").await.id;
    bench.host.clock().advance(Duration::SECOND);
    let news = bench.added(boats, "ines+news@example.com").await.id;
    bench.host.clock().advance(Duration::SECOND);
    let shop = bench.added(boats, "ines+shop@example.com").await.id;
    let mia = bench.added(boats, "mia@example.com").await.id;
    bench.compared(boats).await;
    assert_eq!(
        BTreeSet::from_iter(bench.both().await),
        BTreeSet::from([pair(ines, news), pair(ines, shop)])
    );
    // Whoever stays takes the place of the one who goes.
    bench.merged(boats, news, ines).await;
    bench.compared(boats).await;
    assert_eq!(bench.both().await, [pair(news, shop)]);
    // "They are two" is said about the person, under every id they have.
    bench.apart(boats).await;
    bench.merged(boats, mia, ines).await;
    bench.compared(boats).await;
    let pairs = bench.pairs().await;
    assert_eq!(pairs.len(), 1);
    assert_eq!(pairs[0].state, PairState::Different);

    let txn = bench.begin(acme.id).await;
    let erased = leave::erase(&txn, acme.id, shop, None).await;
    erased.expect("an erase");
    bench.keep(txn).await;
    assert_eq!(bench.both().await, Vec::<[ContactId; 2]>::new());
}

#[tokio::test]
async fn nobody_is_compared_with_the_people_of_another_project() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let (boats, tools) = (a_project(), a_project());
    bench.added(boats, "ines@example.com").await;
    bench.added(tools, "ines+news@example.com").await;
    for project in [boats, tools] {
        bench.compared(project).await;
    }
    assert_eq!(bench.both().await, Vec::<[ContactId; 2]>::new());
    // The pair of one project is there for this project alone.
    let ines = bench.added(tools, "ines@example.com").await.id;
    bench.compared(tools).await;
    bench.compared(boats).await;
    let pairs = bench.pairs().await;
    assert_eq!(pairs.len(), 1);
    assert_eq!(pairs[0].project_id, tools.uuid());
    assert!([pairs[0].one, pairs[0].other].contains(&ines.uuid()));
}

#[tokio::test]
async fn a_pair_that_is_none_any_more_is_taken_back_and_its_reasons_stay_true() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let boats = a_project();
    let named = async |address: &str, first: &str, company: &str| {
        let mut person = with_address(boats, address);
        person.fill = FillRule::Overwrite;
        person.profile.first_name = Some(first.to_owned());
        person.profile.last_name = Some("Ferrer".to_owned());
        person.profile.company = Some(company.to_owned());
        bench.person(person).await.expect("a person")
    };
    let why = async || {
        let pairs = bench.pairs().await.into_iter();
        let why = pairs.map(|row| (row.id, row.reasons.0, row.sure));
        why.collect::<Vec<_>>()
    };
    named("ines@example.com", "Ines", "Birch Boats").await;
    named("ines+news@example.com", "Ines", "Birch Boats").await;
    bench.compared(boats).await;
    let first = why().await;
    let id = first[0].0;
    let both = vec![Reason::Mailbox, Reason::NameAndCompany];
    assert_eq!(first, [(id, both, true)]);
    // Compared again, nothing changes.
    bench.compared(boats).await;
    assert_eq!(why().await, first);
    // Somebody else reads the mail of this mailbox, so a person has to look.
    named("ines+news@example.com", "Luis", "Birch Boats").await;
    bench.compared(boats).await;
    assert_eq!(why().await, [(id, vec![Reason::Mailbox], false)]);

    let ines = named("i.ferrer@example.org", "Ines", "Birch Boats").await;
    bench.compared(boats).await;
    assert_eq!(why().await.len(), 2);
    named("i.ferrer@example.org", "Ines", "Cedar Tools").await;
    bench.compared(boats).await;
    assert_eq!(why().await.len(), 1);
    assert!(!bench.both().await.concat().contains(&ines.contact.id));
}

impl ModuleBench {
    /// A night goes by. Which projects the server wants compared, each once it is done.
    async fn night(&self) -> BTreeSet<Uuid> {
        self.host.clock().advance(Duration::DAY);
        let cx = self.host.context(&PeopleModule);
        let before = self.host.jobs().len();
        // Two servers can ask in one night, and one server can ask twice.
        for clock in PeopleModule.tasks().iter().chain(&PeopleModule.tasks()) {
            clock.handler.run(&cx).await.expect("a night");
        }
        let queued = self.host.jobs().split_off(before);
        let projects: Vec<Uuid> = queued.iter().filter_map(|job| job.record).collect();
        for project in &projects {
            self.compared(ProjectId::from(*project)).await;
        }
        let once = BTreeSet::from_iter(projects.iter().copied());
        assert_eq!(once.len(), projects.len(), "a project is compared once");
        once
    }
}

/// The server finds out by itself where something changed. Whoever changes somebody queues nothing.
#[tokio::test]
async fn a_project_is_compared_in_the_night_after_a_change() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let [acme, _] = two_workspaces();
    let (boats, tools) = (a_project(), a_project());
    let one = |project: ProjectId| BTreeSet::from([project.uuid()]);
    let none = BTreeSet::new;
    let ines = bench.added(boats, "ines@example.com").await.id;
    bench.host.clock().advance(Duration::SECOND);
    let news = bench.added(boats, "ines+news@example.com").await.id;
    let shop = bench.added(boats, "ines+shop@example.com").await.id;
    // A project can know companies alone.
    let birch = bench.company(tools, None, "Birch Boats").await.company.id;
    assert_eq!(bench.host.jobs().len(), 0, "a change queues nothing");
    let both = BTreeSet::from([boats.uuid(), tools.uuid()]);
    assert_eq!(bench.night().await, both);
    assert_eq!(bench.both().await.len(), 2);
    assert_eq!(bench.night().await, none(), "nothing changed");

    bench.moved(boats, shop, "shop@example.com").await;
    assert_eq!(bench.night().await, one(boats));
    assert_eq!(bench.both().await, [pair(ines, news)]);
    let site = Some("birch.example.com");
    bench.company(tools, site, "").await;
    let country = vec![a_fact("people.company-country", "PT")];
    let noted = bench.note_about(tools, birch, country).await;
    noted.expect("a fact");
    assert_eq!(bench.night().await, one(tools));

    // Whoever says that two are different makes room for the next pair of the same people.
    let more = bench.added(boats, "ines+more@example.com").await.id;
    assert_eq!(bench.night().await, one(boats));
    assert_eq!(bench.both().await.len(), 2);
    bench.apart(boats).await;
    assert_eq!(bench.night().await, one(boats));
    assert_eq!(bench.both().await.len(), 2, "one of them is decided");
    // So does whoever was in the pairs and is erased.
    let txn = bench.begin(acme.id).await;
    let erased = leave::erase(&txn, acme.id, ines, None).await;
    erased.expect("an erase");
    bench.keep(txn).await;
    assert_eq!(bench.both().await, Vec::<[ContactId; 2]>::new());
    assert_eq!(bench.night().await, one(boats));
    assert_eq!(bench.both().await, [pair(news, more)]);
    assert_eq!(bench.night().await, none());
}

/// Two people of one project can be changed at the same moment, and neither change waits for the other one.
/// Only two who bring the same new company do, because the second one has to find it.
#[tokio::test]
async fn no_change_waits_for_another_one() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let [acme, _] = two_workspaces();
    let boats = a_project();
    let ines = bench.added(boats, "ines@gmail.com").await.id;
    let mia = bench.added(boats, "mia@gmail.com").await.id;
    let (first, second) = (bench.begin(acme.id).await, bench.begin(acme.id).await);
    let (people, call) = (bench.people(), call_in(&acme));
    let moved = people.update(&call, &first, change(boats, ines, Some("ines@outlook.com")));
    moved.await.expect("an answer").expect("a person");
    let moved = people.update(&call, &second, change(boats, mia, Some("mia@outlook.com")));
    let moved = timeout(Wait::from_secs(20), moved).await;
    let moved = moved.expect("it waits for nobody").expect("an answer");
    moved.expect("a person");
    let added = with_address(boats, "tom@outlook.com");
    let added = people.find_or_create(&call, &second, added);
    let added = timeout(Wait::from_secs(20), added).await;
    let added = added.expect("it waits for nobody").expect("an answer");
    added.expect("a person");
    bench.keep(second).await;
    bench.keep(first).await;
}

/// The pairs of a company go with it.
#[tokio::test]
async fn a_company_that_goes_with_somebody_leaves_no_pair() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let [acme, _] = two_workspaces();
    let boats = a_project();
    let mut ada = with_address(boats, "ada@gmail.com");
    ada.profile.first_name = Some("Ada".to_owned());
    ada.profile.last_name = Some("Lovelace".to_owned());
    let ada = bench.person(ada).await.expect("a person").contact.id;
    for site in ["one.example.com", "two.example.com"] {
        bench.company(boats, Some(site), "Ada Lovelace").await;
    }
    bench.compared(boats).await;
    assert_eq!(bench.pairs().await.len(), 1);
    let txn = bench.begin(acme.id).await;
    let erased = leave::erase(&txn, acme.id, ada, Some(boats)).await;
    assert_eq!(erased.expect("an erase").gone.len(), 2);
    bench.keep(txn).await;
    assert_eq!(bench.pairs().await.len(), 0);
}
