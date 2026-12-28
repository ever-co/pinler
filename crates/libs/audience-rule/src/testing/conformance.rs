// SPDX-License-Identifier: Apache-2.0
//! What every implementation of `people.audience@1` holds to. The module `people` and the fake run the same suite:
//!
//! ```ignore
//! #[tokio::test]
//! async fn a_rule_has_the_answers_of_the_file() {
//!     conformance::answering(&ModuleBench::new().await).await;
//! }
//! ```
//!
//! Each function wants a bench of its own, without any person, on which it is the time of the [`File`].
//!
//! A module runs it twice: once with every field of the file as a fact ([`File::fields`]), and once with the fields that
//! other parts answer for themselves ([`File::kept_by_modules`]). A rule has the same answers either way. [`waiting`] is
//! only for the second one.

use std::collections::BTreeSet;
use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract::{Answer, Call, Failure};
use ever_pinler_core::id::ContactId;
use ever_pinler_core::name::ModuleId;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::problem::Problem;
use ever_pinler_people_api::{
    Audience, CheckRule, CountGroup, ExplainRule, Explained, Group, GroupCount, GroupToRead,
    KeepSnapshot, LONGEST_KEPT, MAX_PEOPLE, NarrowSnapshot, PageOfGroup, Rule, RuleInWords,
    SNAPSHOT_KEY_LENGTH, SNAPSHOT_STAYS, SegmentId, Snapshot, SnapshotId, TakeSnapshot, WhoFits,
    field_not_available, segment_not_found, snapshot_not_found,
};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{CountedIds, Transactions, call_in, two_workspaces};
use serde_json::{Value, json};
use time::{Duration, OffsetDateTime};

use super::{File, Person};

/// The largest page: more people than the file has.
const WHOLE: u32 = 200;

/// What a suite needs of the thing it tests: its service, and what stands around it.
#[async_trait]
pub trait Bench: Transactions {
    /// The service under test. Every part that declares a field of the file is on.
    fn audience(&self) -> Arc<dyn Audience>;

    /// Makes a project in this workspace, and the workspace when it is not there.
    async fn add_project(&self, workspace: &Workspace) -> ProjectId;

    /// Gives the tags and audiences of the file their names in a project. No other project knows them.
    async fn add_names(&self, workspace: &Workspace, project: ProjectId, file: &File);

    /// Notes somebody with everything the file says about them. Each call is somebody new, also with the same person of
    /// the file.
    async fn add_person(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        file: &File,
        person: &Person,
    ) -> ContactId;

    /// The same for somebody made up, who shows a first project how people look.
    async fn add_example(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        file: &File,
        person: &Person,
    ) -> ContactId;

    /// From now on the file says this about somebody, and nothing else is known about them.
    async fn change_person(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        contact: ContactId,
        file: &File,
        person: &Person,
    );

    /// Notes in a project somebody whom another one of the same workspace knows, with everything the file says about this
    /// person and nothing the other project knows. They keep their id, and here they are not made up.
    async fn add_known(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        contact: ContactId,
        file: &File,
        person: &Person,
    );

    /// Merges two people of a project, as a person does it.
    async fn merge(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        stays: ContactId,
        goes: ContactId,
    );

    /// Erases a person as an owner does it: from this project, or from the whole workspace.
    async fn erase(&self, workspace: &Workspace, contact: ContactId, project: Option<ProjectId>);

    /// Saves a rule under a name.
    async fn add_segment(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        rule: &Rule,
    ) -> SegmentId;

    /// Switches a part off in a workspace.
    async fn switch_off(&self, workspace: &Workspace, module: ModuleId);
}

/// The same with parts that answer for fields of their own.
#[async_trait]
pub trait OwnBench: Bench {
    /// From now on this part does not answer in time, or it answers again.
    async fn keep_silent(&self, module: ModuleId, is_silent: bool);
}

/// Somebody who asks, and the place they ask from. The first desk of a case stands in a project of Acme.
struct Desk<'a, B> {
    bench: &'a B,
    audience: Arc<dyn Audience>,
    file: Arc<File>,
    workspace: Workspace,
    project: ProjectId,
    call: Call,
}

/// What stands in a project that others know by its id.
struct Here {
    /// Somebody who fits the rule of the segment.
    person: ContactId,
    segment: SegmentId,
    snapshot: SnapshotId,
}

impl<'a, B: Bench> Desk<'a, B> {
    async fn new(bench: &'a B) -> Self {
        let [workspace, _] = two_workspaces();
        let project = bench.add_project(&workspace).await;
        let file = File::read();
        bench.add_names(&workspace, project, &file).await;
        Self {
            bench,
            audience: bench.audience(),
            file: Arc::new(file),
            project,
            call: call_in(&workspace),
            workspace,
        }
    }

    /// The same questions from another place.
    fn asked_from(&self, workspace: &Workspace, project: ProjectId) -> Self {
        Self {
            bench: self.bench,
            audience: Arc::clone(&self.audience),
            file: Arc::clone(&self.file),
            workspace: workspace.clone(),
            project,
            call: call_in(workspace),
        }
    }

    async fn add(&self, person: &Person) -> ContactId {
        let bench = self.bench;
        bench
            .add_person(&self.workspace, self.project, &self.file, person)
            .await
    }

    /// Notes the first people of the file, and answers their ids in its order.
    async fn fill(&self, count: usize) -> Vec<ContactId> {
        let mut ids = Vec::new();
        for person in &self.file.people[..count] {
            ids.push(self.add(person).await);
        }
        ids
    }

    /// Notes here whom the other project knows as somebody else of the file.
    async fn add_known(&self, contact: ContactId, person: usize) {
        let person = &self.file.people[person];
        self.bench
            .add_known(&self.workspace, self.project, contact, &self.file, person)
            .await;
    }

    async fn erase(&self, contact: ContactId, project: Option<ProjectId>) {
        self.bench.erase(&self.workspace, contact, project).await;
    }

    async fn check(&self, rule: &Rule) -> Result<RuleInWords, Problem> {
        let asked = CheckRule {
            project: self.project,
            rule: rule.clone(),
        };
        let said = self.audience.check(&self.call, asked).await;
        said.expect("an answer")
    }

    async fn page(
        &self,
        group: GroupToRead,
        after: Option<ContactId>,
        limit: u32,
    ) -> Result<Vec<ContactId>, Problem> {
        let page = PageOfGroup {
            project: self.project,
            group,
            after,
            limit,
        };
        let page = self.audience.page(&self.call, page).await;
        page.expect("an answer")
    }

    /// Everybody of a group that fits on one page.
    async fn who(&self, group: GroupToRead) -> Vec<ContactId> {
        let page = self.page(group, None, WHOLE).await;
        page.expect("a page")
    }

    async fn count(&self, group: Group) -> Result<GroupCount, Problem> {
        let asked = CountGroup {
            project: self.project,
            group,
        };
        let count = self.audience.count(&self.call, asked).await;
        count.expect("an answer")
    }

    /// Who of these people belong to a group.
    async fn try_who_fits(
        &self,
        group: Group,
        contacts: &[ContactId],
    ) -> Result<Vec<ContactId>, Problem> {
        let asked = WhoFits {
            project: self.project,
            group,
            contacts: contacts.to_vec(),
        };
        let fitting = self.audience.who_fits(&self.call, asked).await;
        fitting.expect("an answer")
    }

    async fn who_fits(&self, rule: &Rule, contacts: &[ContactId]) -> Vec<ContactId> {
        let fitting = self.try_who_fits(Group::Rule(rule.clone()), contacts).await;
        fitting.expect("a right rule")
    }

    /// A page has these people, each of them is said to fit, and so many count, with an address and without. As many belong
    /// to the group when all of them are asked about at once.
    async fn finds(&self, rule: &Rule, people: &[ContactId], counts: [u32; 2]) {
        let group = Group::Rule(rule.clone());
        let read = self.who(group.clone().into()).await;
        assert_eq!(read, sorted(people.iter().copied()));
        let count = self.count(group).await.expect("a number");
        assert_eq!([count.people, count.with_address], counts);
        for contact in people {
            assert!(self.explain(rule, *contact).await.fits, "{contact} fits");
        }
        let fitting = self.who_fits(rule, people).await;
        assert_eq!(u32::try_from(fitting.len()), Ok(count.people));
    }

    async fn try_explain(&self, rule: &Rule, contact: ContactId) -> Result<Explained, Problem> {
        let asked = ExplainRule {
            project: self.project,
            rule: rule.clone(),
            contact,
        };
        let explained = self.audience.explain(&self.call, asked).await;
        explained.expect("an answer")
    }

    async fn explain(&self, rule: &Rule, contact: ContactId) -> Explained {
        let explained = self.try_explain(rule, contact).await;
        explained.expect("a right rule")
    }

    fn wanted(&self, key: &str, group: Group) -> TakeSnapshot {
        TakeSnapshot {
            key: key.to_owned(),
            project: self.project,
            group,
            actor: Actor::LocalOwner,
        }
    }

    async fn ask_for(&self, key: &str, group: Group) -> Answer<Result<Snapshot, Problem>> {
        let transaction = self.bench.begin(self.workspace.id).await;
        let wanted = self.wanted(key, group);
        let taken = self
            .audience
            .snapshot(&self.call, &transaction, wanted)
            .await;
        self.bench.keep(transaction).await;
        taken
    }

    async fn take(&self, key: &str, group: Group) -> Snapshot {
        let taken = self.ask_for(key, group).await;
        taken.expect("an answer").expect("a snapshot")
    }

    /// A snapshot of a rule has these people and their number.
    async fn fixes(&self, key: &str, rule: &Rule, people: &[ContactId]) -> Snapshot {
        let taken = self.take(key, Group::Rule(rule.clone())).await;
        assert_eq!(usize::try_from(taken.count), Ok(people.len()), "{key}");
        let read = self.who(GroupToRead::Snapshot(taken.id)).await;
        assert_eq!(read, sorted(people.iter().copied()), "{key}");
        taken
    }

    fn smaller(
        &self,
        key: &str,
        snapshot: SnapshotId,
        without: &[ContactId],
        is_last: bool,
    ) -> NarrowSnapshot {
        NarrowSnapshot {
            key: key.to_owned(),
            project: self.project,
            snapshot,
            without: without.to_vec(),
            is_last,
            actor: Actor::LocalOwner,
        }
    }

    /// The smaller snapshot, or the sentence of a refusal, or the code of a mistake.
    async fn narrow(&self, asked: NarrowSnapshot) -> Result<Snapshot, String> {
        let transaction = self.bench.begin(self.workspace.id).await;
        let answer = self.audience.narrow(&self.call, &transaction, asked).await;
        self.bench.keep(transaction).await;
        let answer = answer.map_err(|mistake| mistake.code.into_owned())?;
        answer.map_err(|refused| refused.message)
    }

    /// Asks to keep a snapshot, in a transaction that is kept or undone.
    async fn keep(
        &self,
        snapshot: SnapshotId,
        until: OffsetDateTime,
        is_undone: bool,
    ) -> Result<Snapshot, Problem> {
        let asked = KeepSnapshot {
            project: self.project,
            snapshot,
            until,
            actor: Actor::LocalOwner,
        };
        let transaction = self.bench.begin(self.workspace.id).await;
        let answer = self.audience.keep(&self.call, &transaction, asked).await;
        if is_undone {
            self.bench.undo(transaction).await;
        } else {
            self.bench.keep(transaction).await;
        }
        answer.expect("an answer")
    }

    /// The same in a transaction that is undone.
    async fn narrow_and_undo(&self, asked: NarrowSnapshot) -> Snapshot {
        let transaction = self.bench.begin(self.workspace.id).await;
        let answer = self.audience.narrow(&self.call, &transaction, asked).await;
        self.bench.undo(transaction).await;
        answer.expect("an answer").expect("a snapshot")
    }

    /// Whoever asks from here finds the people of this place, and nobody of the one they know the ids of.
    async fn sees_only(&self, own: &[ContactId], here: &Here) {
        let count = self.count(Group::Rule(everybody())).await;
        let count = count.expect("a number").people;
        assert_eq!(usize::try_from(count), Ok(own.len()));
        let read = self.who(GroupToRead::Rule(everybody())).await;
        assert_eq!(read, sorted(own.to_vec()));
        for rule in [&everybody(), &self.file.cases[1].rule] {
            let stranger = self.explain(rule, here.person).await;
            let holds = stranger.conditions.iter().any(|one| one.holds);
            assert!(!stranger.fits && !holds, "nobody this project knows");
        }
        let everybody_named = [own, &[here.person]].concat();
        assert_eq!(self.who_fits(&everybody(), &everybody_named).await, own);
        let said = self.check(&self.file.cases[0].rule).await;
        let said = said.expect("a right rule").sentence;
        for name in ["Product news", "customer"] {
            assert!(!said.contains(name), "a name of another project: {said}");
        }
    }

    /// Whoever asks from here gets nothing for the ids of another place, and has the keys for themselves.
    async fn reaches_nothing(&self, own: &[ContactId], here: &Here) {
        let segment = Group::Segment(here.segment);
        let counted = self.count(segment.clone()).await;
        assert_eq!(counted, Err(segment_not_found()));
        let read = self.page(segment.clone().into(), None, 1).await;
        assert_eq!(read, Err(segment_not_found()));
        let fitting = self.try_who_fits(segment.clone(), &[here.person]).await;
        assert_eq!(fitting, Err(segment_not_found()));
        let taken = self.ask_for("round-1", segment).await;
        assert_eq!(taken, Ok(Err(segment_not_found())));
        let read = self
            .page(GroupToRead::Snapshot(here.snapshot), None, 1)
            .await;
        assert_eq!(read, Err(snapshot_not_found()));
        let smaller = self.smaller("smaller", here.snapshot, &[], true);
        assert_eq!(
            self.narrow(smaller).await,
            Err(snapshot_not_found().message)
        );
        let soon = self.file.now + SNAPSHOT_STAYS;
        let kept = self.keep(here.snapshot, soon, false).await;
        assert_eq!(kept, Err(snapshot_not_found()));
        match self.ask_for("round-1", Group::Rule(everybody())).await {
            Ok(Ok(taken)) => {
                assert_ne!(taken.id, here.snapshot, "the key of another place");
                assert_eq!(usize::try_from(taken.count), Ok(own.len()));
            }
            // A project of another workspace need not take a snapshot at all.
            refused => assert_eq!(own, [], "{refused:?}"),
        }
    }

    /// Every method refuses this rule with the same words.
    async fn refuses(&self, rule: &Rule, refusal: &Problem) {
        let group = || Group::Rule(rule.clone());
        assert_eq!(self.check(rule).await.as_ref(), Err(refusal));
        assert_eq!(self.count(group()).await.as_ref(), Err(refusal));
        let page = self.page(group().into(), None, 1).await;
        assert_eq!(page.as_ref(), Err(refusal));
        let nobody = ContactId(uuid::Uuid::nil());
        let fitting = self.try_who_fits(group(), &[nobody]).await;
        assert_eq!(fitting.as_ref(), Err(refusal));
        let explained = self.try_explain(rule, nobody).await;
        assert_eq!(explained.as_ref(), Err(refusal));
        let taken = self.ask_for("refused", group()).await;
        assert_eq!(taken.expect("an answer").as_ref(), Err(refusal));
    }
}

fn rule(json: Value) -> Rule {
    serde_json::from_value(json).expect("a rule")
}

/// Everybody the project knows, said as a rule.
fn everybody() -> Rule {
    rule(json!({
        "not": { "where": { "field": "people.tag", "test": { "any-of": ["t-nobody-has-it"] } } }
    }))
}

fn sorted(ids: impl IntoIterator<Item = ContactId>) -> Vec<ContactId> {
    let mut ids: Vec<ContactId> = ids.into_iter().collect();
    ids.sort_unstable();
    ids
}

/// The ids without this one.
fn except(ids: &[ContactId], gone: ContactId) -> Vec<ContactId> {
    let stay = ids.iter().copied().filter(|id| *id != gone);
    stay.collect()
}

/// Every rule of the file finds the people the file names, on a page, in the number, and when all are asked about at once.
pub async fn answering(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let ids = desk.fill(desk.file.people.len()).await;
    for case in &desk.file.cases {
        let people = desk.file.people.iter().zip(&ids);
        let fitting = people.filter(|(person, _)| case.people.contains(&person.name));
        let (people, fitting): (Vec<&Person>, Vec<ContactId>) = fitting.unzip();
        let last_first = |ids: &[ContactId]| ids.iter().rev().copied().collect::<Vec<_>>();
        let named = desk.who_fits(&case.rule, &last_first(&ids)).await;
        assert_eq!(named, last_first(&fitting), "{}", case.sentence);
        let group = Group::Rule(case.rule.clone());
        let read = desk.who(group.clone().into()).await;
        assert_eq!(read, sorted(fitting), "{}", case.sentence);
        let count = desk.count(group).await.expect("a number");
        let with_address = people.iter().filter(|person| person.has_address());
        let numbers = [count.people, count.with_address].map(usize::try_from);
        let expected = [people.len(), with_address.count()].map(Ok);
        assert_eq!(numbers, expected, "{}", case.sentence);
    }
}

/// A rule is said in words, and each condition of it for one person.
pub async fn explaining(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let ada = desk.fill(1).await.remove(0);
    for case in &desk.file.cases {
        let said = desk.check(&case.rule).await.expect("a right rule");
        assert_eq!(said.sentence, case.sentence);
        assert!(!said.fields.is_empty(), "{}", case.sentence);
        let fits = case.people.contains(&desk.file.people[0].name);
        assert_eq!(desk.explain(&case.rule, ada).await.fits, fits);
    }
    let first = &desk.file.cases[0].rule;
    let explained = desk.explain(first, ada).await;
    let conditions = explained.conditions.iter();
    let conditions: Vec<(&str, &str, bool)> = conditions
        .map(|one| (one.place.as_str(), one.words.as_str(), one.holds))
        .collect();
    let subscribed = "who are subscribed to Product news";
    let expected = [
        ("rule.all.0.where", subscribed, true),
        (
            "rule.all.1.where",
            "whose country is Germany or Austria",
            true,
        ),
        ("rule.all.2.not.where", "with the tag customer", true),
    ];
    assert_eq!(conditions, expected);
    let nobody = ContactId(uuid::Uuid::nil());
    let stranger = desk.explain(&everybody(), nobody).await;
    assert!(!stranger.fits, "nobody the project does not know");
}

/// 20 pages of three, and before each one somebody goes and somebody comes. Nobody is read twice, and nobody who stayed is
/// left out.
pub async fn paging(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let mut here = sorted(desk.fill(desk.file.people.len()).await);
    let there_from_the_start = here.clone();
    let mut read: Vec<ContactId> = Vec::new();
    for (page, person) in desk.file.people.iter().enumerate().take(20) {
        // Once the first one, whose page was read, and once the last one, whose page was not.
        let goes = if page.is_multiple_of(3) {
            here.len() - 1
        } else {
            0
        };
        desk.erase(here.remove(goes), None).await;
        desk.add(person).await;
        let after = read.last().copied();
        let group = GroupToRead::Rule(everybody());
        read.extend(desk.page(group, after, 3).await.expect("a page"));
    }
    let once: BTreeSet<ContactId> = read.iter().copied().collect();
    assert_eq!(once.len(), read.len(), "somebody came twice");
    assert_eq!(read, sorted(read.clone()), "by their id");
    let last = read.last().copied().expect("somebody");
    for id in there_from_the_start {
        let stayed = here.contains(&id) && id <= last;
        assert!(!stayed || once.contains(&id), "{id} was left out");
    }
}

/// Made-up people are on a page, where a project looks at them, and nobody counts them or writes to them.
pub async fn showing_examples(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let ids = desk.fill(3).await;
    let first = &desk.file.people[0];
    let made_up = bench
        .add_example(&desk.workspace, desk.project, &desk.file, first)
        .await;
    let group = Group::Rule(everybody());
    let shown = sorted(ids.iter().copied().chain([made_up]));
    assert_eq!(desk.who(group.clone().into()).await, shown);
    assert!(desk.explain(&everybody(), made_up).await.fits);
    let named = desk.who_fits(&everybody(), &shown).await;
    assert_eq!(named, sorted(ids.clone()), "nobody writes to them");
    let count = desk.count(group.clone()).await.expect("a number");
    assert_eq!((count.people, count.with_address), (3, 3));
    let taken = desk.take("round-1", group).await;
    assert_eq!(taken.count, 3);
    let fixed = desk.who(GroupToRead::Snapshot(taken.id)).await;
    assert_eq!(fixed, sorted(ids));
}

/// A snapshot keeps its people, whoever comes later. Only an erased person goes, and then its number is smaller too.
pub async fn fixing(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let ids = desk.fill(10).await;
    let group = Group::Rule(everybody());
    let transaction = bench.begin(desk.workspace.id).await;
    let wanted = desk.wanted("round-1", group.clone());
    let undone = desk
        .audience
        .snapshot(&desk.call, &transaction, wanted)
        .await;
    let undone = undone.expect("an answer").expect("a snapshot");
    bench.undo(transaction).await;
    let page = desk.page(GroupToRead::Snapshot(undone.id), None, 1).await;
    assert_eq!(page, Err(snapshot_not_found()), "it was undone");

    let taken = desk.take("round-1", group.clone()).await;
    assert_eq!(taken.count, 10);
    desk.add(&desk.file.people[10]).await;
    let again = desk.take("round-1", group.clone()).await;
    assert_eq!(again, taken, "the same key is the same snapshot");
    let whole = GroupToRead::Snapshot(taken.id);
    assert_eq!(desk.who(whole.clone()).await, sorted(ids.clone()));
    let next = desk.take("round-2", group.clone()).await;
    assert_eq!((next.count, &next.mark), (11, &taken.mark), "the same rule");

    desk.erase(ids[7], None).await;
    assert_eq!(desk.who(whole).await, sorted(except(&ids, ids[7])));
    let again = desk.take("round-1", group).await;
    assert_eq!((again.id, again.count), (taken.id, 9), "one was erased");

    let other = Group::Rule(desk.file.cases[0].rule.clone());
    let mistake = desk.ask_for("round-1", other.clone()).await;
    assert_eq!(mistake.expect_err("another group").code, "key_in_use");
    let other = desk.take("round-3", other).await;
    assert_ne!(other.mark, taken.mark, "another rule");
}

/// Whoever no longer fits the rule of a snapshot stays in it, and in one that is made from it.
pub async fn staying(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let ada = desk.fill(10).await.remove(0);
    let germans = Group::Rule(desk.file.cases[1].rule.clone());
    let there = desk.who(germans.clone().into()).await;
    assert!(there.contains(&ada), "she lives in Germany");
    let taken = desk.take("round-1", germans.clone()).await;
    let in_austria = &desk.file.people[2];
    bench
        .change_person(&desk.workspace, desk.project, ada, &desk.file, in_austria)
        .await;
    let others = except(&there, ada);
    assert_eq!(desk.who(germans.clone().into()).await, others, "she moved");
    assert_eq!(desk.who(GroupToRead::Snapshot(taken.id)).await, there);
    assert_eq!(desk.take("round-1", germans).await, taken);
    let smaller = desk.smaller("smaller", taken.id, &others[..1], true);
    let smaller = desk.narrow(smaller).await.expect("a snapshot");
    assert_eq!(smaller.count, taken.count - 1);
    let stay = desk.who(GroupToRead::Snapshot(smaller.id)).await;
    assert_eq!(stay, except(&there, others[0]));
}

/// A smaller snapshot is made in one call or in several, and the one it came from stays.
pub async fn narrowing(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let ids = desk.fill(10).await;
    let taken = desk.take("round-1", Group::Rule(everybody())).await;
    let from_it =
        |without: &[ContactId], is_last: bool| desk.smaller("smaller", taken.id, without, is_last);
    let undone = desk.narrow_and_undo(from_it(&ids[..1], true)).await;
    let page = desk.page(GroupToRead::Snapshot(undone.id), None, 1).await;
    assert_eq!(page, Err(snapshot_not_found()), "it was undone");

    let first = desk.narrow(from_it(&ids[..2], false)).await;
    let first = first.expect("a snapshot");
    assert_eq!((first.count, &first.mark), (8, &taken.mark));
    let undone = desk.narrow_and_undo(from_it(&ids[5..], true)).await;
    assert_eq!((undone.id, undone.count), (first.id, 3));
    let page = desk.page(GroupToRead::Snapshot(first.id), None, 1).await;
    assert_eq!(page, Err(snapshot_not_found()), "it is not complete");
    let early = desk.smaller("smallest", first.id, &ids[2..3], true);
    assert_eq!(desk.narrow(early).await, Err(snapshot_not_found().message));
    for _ in 0..2 {
        let last = desk.narrow(from_it(&ids[1..3], true)).await;
        let last = last.expect("a snapshot");
        assert_eq!((last.id, last.count), (first.id, 7));
    }
    let late = desk.narrow(from_it(&ids[3..4], true)).await;
    assert_eq!(late, Err("snapshot_done".to_owned()));
    let other = desk.smaller("smaller", first.id, &ids[1..2], true);
    assert_eq!(desk.narrow(other).await, Err("key_in_use".to_owned()));
    let smaller = desk.who(GroupToRead::Snapshot(first.id)).await;
    assert_eq!(smaller, sorted(ids[3..].to_vec()));
    let whole = desk.who(GroupToRead::Snapshot(taken.id)).await;
    assert_eq!(whole, sorted(ids.clone()), "the one it came from stays");

    desk.erase(ids[9], None).await;
    let again = desk.narrow(from_it(&[], true)).await;
    let again = again.expect("a snapshot");
    assert_eq!((again.id, again.count), (first.id, 6), "one was erased");
}

/// A snapshot is there for its days, and longer for whoever still works with it.
pub async fn keeping(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let ids = desk.fill(3).await;
    let taken = desk.take("round-1", Group::Rule(everybody())).await;
    let days = |days: i64| taken.at + Duration::days(days);
    assert_eq!(taken.kept_until, taken.at + SNAPSHOT_STAYS);
    let kept = async |until, is_undone| {
        let kept = desk.keep(taken.id, until, is_undone).await;
        kept.expect("a snapshot").kept_until
    };
    kept(days(800), true).await;
    assert_eq!(kept(days(10), false).await, taken.kept_until, "undone");
    assert_eq!(kept(days(400), false).await, days(400));
    assert_eq!(kept(days(200), false).await, days(400), "never shorter");
    let again = desk.take("round-1", Group::Rule(everybody())).await;
    let expected = Snapshot {
        kept_until: days(400),
        ..taken.clone()
    };
    assert_eq!(again, expected, "whoever asks for it sees it");

    let part = desk.smaller("smaller", taken.id, &ids[..1], false);
    let part = desk.narrow(part).await.expect("a snapshot");
    let early = desk.keep(part.id, days(400), false).await;
    assert_eq!(early, Err(snapshot_not_found()), "it is not complete");
    let last = desk.smaller("smaller", taken.id, &[], true);
    let own = desk.narrow(last).await.expect("a snapshot").kept_until;
    assert_eq!(own, taken.at + SNAPSHOT_STAYS, "each for itself");
    assert_eq!(kept(days(9_000), false).await, taken.at + LONGEST_KEPT);
    desk.erase(ids[2], None).await;
    let whole = desk.who(GroupToRead::Snapshot(taken.id)).await;
    assert_eq!(whole, sorted(ids[..2].to_vec()), "one was erased");
}

/// A segment answers like its rule. Another project and another workspace find neither the segment, nor the snapshot, nor
/// the people, also when they know the ids.
pub async fn keeping_apart(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let ids = desk.fill(10).await;
    let case = &desk.file.cases[1];
    let segment = bench
        .add_segment(&desk.workspace, desk.project, &case.rule)
        .await;
    let people = desk.file.people.iter().zip(&ids);
    let fitting = people.filter(|(person, _)| case.people.contains(&person.name));
    let fitting = sorted(fitting.map(|(_, id)| *id));
    assert_eq!(desk.who(GroupToRead::Segment(segment)).await, fitting);
    let everybody_here = sorted(ids.clone());
    let named = desk
        .try_who_fits(Group::Segment(segment), &everybody_here)
        .await;
    assert_eq!(named.as_ref(), Ok(&fitting));
    let taken = desk.take("round-1", Group::Rule(everybody())).await;
    let here = Here {
        person: fitting[0],
        segment,
        snapshot: taken.id,
    };

    let [acme, birch] = two_workspaces();
    let other = desk.asked_from(&acme, bench.add_project(&acme).await);
    let theirs = desk.asked_from(&birch, bench.add_project(&birch).await);
    let with_our_project = desk.asked_from(&birch, desk.project);
    let (in_other, in_theirs) = (other.fill(2).await, theirs.fill(3).await);
    let places = [
        (other, in_other),
        (theirs, in_theirs),
        (with_our_project, Vec::new()),
    ];
    for (place, own) in &places {
        place.sees_only(own, &here).await;
        place.reaches_nothing(own, &here).await;
    }
    assert_eq!(desk.who(GroupToRead::Segment(segment)).await, fitting);
    assert_eq!(desk.who(GroupToRead::Snapshot(taken.id)).await, sorted(ids));
    let again = desk.take("round-1", Group::Rule(everybody())).await;
    assert_eq!(again, taken);
}

/// Somebody two projects know is asked about by what each of them knows: what fits, whether there is an address, whether they
/// are made up. Erased in one project they stay in the other one and in its snapshots.
pub async fn sharing(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let other = bench.add_project(&desk.workspace).await;
    let other = desk.asked_from(&desk.workspace, other);
    let ids = desk.fill(3).await;
    let (ada, bela, cleo) = (ids[0], ids[1], ids[2]);
    let person = &desk.file.people[0];
    let made_up = bench
        .add_example(&desk.workspace, desk.project, &desk.file, person)
        .await;
    // Over there Ada lives in Switzerland and Cleo in Germany, both without an address, and nobody is made up.
    for (contact, person) in [(ada, 3), (cleo, 4), (made_up, 1)] {
        other.add_known(contact, person).await;
    }
    let germans = &desk.file.cases[1].rule;
    desk.finds(germans, &[ada, bela, made_up], [2, 2]).await;
    other.finds(germans, &[cleo, made_up], [2, 1]).await;
    for (place, contact) in [(&desk, cleo), (&other, ada), (&other, bela)] {
        let explained = place.explain(germans, contact).await;
        let holds = explained.conditions.iter().any(|one| one.holds);
        assert!(!explained.fits && !holds, "{contact} lives elsewhere here");
        assert_eq!(place.who_fits(germans, &[contact]).await, []);
    }
    desk.fixes("germans", germans, &[ada, bela]).await;
    other.fixes("germans", germans, &[cleo, made_up]).await;

    let whole = everybody();
    let shown = [ada, bela, cleo, made_up];
    desk.finds(&whole, &shown, [3, 3]).await;
    let there = [ada, cleo, made_up];
    other.finds(&whole, &there, [3, 1]).await;
    desk.fixes("round-1", &whole, &ids).await;
    let taken = other.fixes("round-1", &whole, &there).await;
    desk.erase(cleo, Some(desk.project)).await;
    desk.finds(&whole, &[ada, bela, made_up], [2, 2]).await;
    desk.fixes("round-1", &whole, &[ada, bela]).await;
    other.finds(&whole, &there, [3, 1]).await;
    let again = other.fixes("round-1", &whole, &there).await;
    assert_eq!(again, taken, "the other project keeps its snapshot");
    desk.erase(ada, None).await;
    other.finds(&whole, &[cleo, made_up], [2, 1]).await;
    other.fixes("round-1", &whole, &[cleo, made_up]).await;
}

/// Two people who became one are asked about once, under the id that stayed, by what was known about either. Once erased they
/// are in no snapshot, with neither id, whether they were erased everywhere or in this project.
pub async fn merging(bench: &impl Bench) {
    merging_and_erasing(&Desk::new(bench).await, None).await;
    let desk = Desk::new(bench).await;
    merging_and_erasing(&desk, Some(desk.project)).await;
}

async fn merging_and_erasing<B: Bench>(desk: &Desk<'_, B>, from: Option<ProjectId>) {
    let ids = desk.fill(7).await;
    let (ada, bela, edda) = (ids[0], ids[1], ids[4]);
    let (emil, fay) = (ids[5], ids[6]);
    let letter = desk.file.about["boat-letter"];
    let left = rule(json!({
        "where": { "field": "subscribers.status", "about": letter, "test": { "any-of": ["left"] } }
    }));
    let tagged = rule(json!({
        "where": { "field": "people.tag", "test": { "any-of": ["t-beta"] } }
    }));
    desk.finds(&left, &[fay], [1, 1]).await;
    desk.finds(&tagged, &[emil, fay], [2, 2]).await;
    let whole = everybody();
    desk.finds(&whole, &ids, [7, 5]).await;
    let before = desk.fixes("round-1", &whole, &ids).await;

    let merge = |stays, goes| {
        let place = (&desk.workspace, desk.project);
        desk.bench.merge(place.0, place.1, stays, goes)
    };
    merge(ada, fay).await;
    desk.finds(&left, &[ada], [1, 1]).await;
    desk.fixes("left", &left, &[ada]).await;
    desk.finds(&tagged, &[ada, emil], [2, 2]).await;
    let others = except(&ids, fay);
    desk.finds(&whole, &others, [6, 4]).await;
    assert_eq!(desk.who_fits(&whole, &ids).await, others, "the old id");

    desk.erase(ada, from).await;
    let others = except(&others, ada);
    desk.finds(&whole, &others, [5, 3]).await;
    let after = desk.fixes("round-1", &whole, &others).await;
    assert_eq!(after.id, before.id, "the same snapshot");

    // Nobody knew an address of Edda, so the one of Bela comes along.
    merge(edda, bela).await;
    let others = except(&others, bela);
    desk.finds(&whole, &others, [4, 3]).await;
}

/// What cannot be asked is refused at its place, by every method alike.
pub async fn refusing(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    desk.fill(3).await;
    let about = CountedIds::nth(5);
    let table = [
        (
            json!({ "field": "people.shoe-size", "test": { "equals": 42 } }),
            "rule.all.0.where.field",
            "names a field that does not exist: people.shoe-size",
        ),
        (
            json!({ "field": "people.country", "test": { "contains": "D" } }),
            "rule.all.0.where.test",
            "cannot be compared this way",
        ),
        (
            json!({ "field": "people.country", "test": { "none-of": ["DE", "de"] } }),
            "rule.all.0.where.test",
            "must be one of its choices",
        ),
        (
            json!({ "field": "people.tag", "about": about, "test": { "any-of": ["t-press"] } }),
            "rule.all.0.where.about",
            "cannot be given for this field",
        ),
    ];
    for (condition, place, sentence) in table {
        let wrong = rule(json!({ "all": [{ "where": condition }] }));
        let refused = desk.count(Group::Rule(wrong.clone())).await;
        let refused = refused.expect_err(place);
        let told = refused.errors.iter();
        let told: Vec<(&str, &str)> = told.map(|one| (&*one.path, &*one.message)).collect();
        assert_eq!(told, [(place, sentence)]);
        desk.refuses(&wrong, &refused).await;
    }

    let scoring = ModuleId::from_static("scoring");
    let scored = json!({ "where": { "field": "scoring.score", "test": { "more-than": 80 } } });
    let scored = rule(scored);
    let saved = bench
        .add_segment(&desk.workspace, desk.project, &scored)
        .await;
    let saved = Group::Segment(saved);
    let ada = desk.who(saved.clone().into()).await;
    assert_eq!(ada.len(), 1, "the part is still on");
    bench.switch_off(&desk.workspace, scoring).await;
    let is_off = field_not_available("score");
    desk.refuses(&scored, &is_off).await;
    let counted = desk.count(saved.clone()).await;
    assert_eq!(counted.as_ref(), Err(&is_off), "saved before it was off");
    let read = desk.page(saved.clone().into(), None, 1).await;
    assert_eq!(read.as_ref(), Err(&is_off));
    let fitting = desk.try_who_fits(saved.clone(), &ada).await;
    assert_eq!(fitting.as_ref(), Err(&is_off));
    let taken = desk.ask_for("saved", saved).await;
    assert_eq!(taken, Ok(Err(is_off)));

    let unknown = Group::Segment(SegmentId(about));
    let counted = desk.count(unknown.clone()).await;
    assert_eq!(counted, Err(segment_not_found()));
    let read = desk.page(unknown.clone().into(), None, 1).await;
    assert_eq!(read, Err(segment_not_found()));
    let fitting = desk.try_who_fits(unknown.clone(), &[]).await;
    assert_eq!(fitting, Err(segment_not_found()));
    let taken = desk.ask_for("round-1", unknown).await;
    assert_eq!(taken, Ok(Err(segment_not_found())));
    let unknown = SnapshotId(about);
    let read = desk.page(GroupToRead::Snapshot(unknown), None, 1).await;
    assert_eq!(read, Err(snapshot_not_found()));
    let smaller = desk.smaller("smaller", unknown, &[], true);
    assert_eq!(
        desk.narrow(smaller).await,
        Err(snapshot_not_found().message)
    );
}

/// A part that does not answer in time is no "no": everybody who asks a rule about its field hears that it could not be
/// asked, and nothing is fixed. Rules about other fields go on, and so does the sentence.
pub async fn waiting(bench: &impl OwnBench) {
    let desk = Desk::new(bench).await;
    let ids = desk.fill(10).await;
    // Read as "no", this rule would let everybody in.
    let unscored = rule(json!({
        "where": { "field": "scoring.score", "test": "not-known" }
    }));
    let before = desk.who(GroupToRead::Rule(unscored.clone())).await;
    assert!(before.len() < ids.len(), "somebody has a score");
    let scoring = ModuleId::from_static("scoring");
    bench.keep_silent(scoring.clone(), true).await;

    let group = || Group::Rule(unscored.clone());
    desk.check(&unscored).await.expect("a right rule");
    let counted = CountGroup {
        project: desk.project,
        group: group(),
    };
    let page = PageOfGroup {
        project: desk.project,
        group: group().into(),
        after: None,
        limit: WHOLE,
    };
    let fitting = WhoFits {
        project: desk.project,
        group: group(),
        contacts: ids.clone(),
    };
    let explained = ExplainRule {
        project: desk.project,
        rule: unscored.clone(),
        contact: ids[0],
    };
    let failures = [
        desk.audience.count(&desk.call, counted).await.err(),
        desk.audience.page(&desk.call, page).await.err(),
        desk.audience.who_fits(&desk.call, fitting).await.err(),
        desk.audience.explain(&desk.call, explained).await.err(),
        desk.ask_for("unscored", group()).await.err(),
    ];
    for failure in failures {
        let failure = failure.expect("no answer");
        let read = (failure.kind, &*failure.code);
        assert_eq!(read, (Failure::Retry, "field_not_answered"));
    }
    desk.finds(&everybody(), &ids, [10, count_with_address(&desk, 10)])
        .await;

    bench.keep_silent(scoring, false).await;
    desk.fixes("unscored", &unscored, &before).await;
}

fn count_with_address<B>(desk: &Desk<'_, B>, people: usize) -> u32 {
    let people = desk.file.people[..people].iter();
    let count = people.filter(|person| person.has_address()).count();
    u32::try_from(count).expect("a small number")
}

/// A page, a key and a list of people have their sizes. Anything else is a mistake of the caller.
pub async fn limiting(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let ids = desk.fill(3).await;
    for limit in [0, WHOLE + 1] {
        let page = PageOfGroup {
            project: desk.project,
            group: GroupToRead::Rule(everybody()),
            after: None,
            limit,
        };
        let page = desk.audience.page(&desk.call, page).await;
        assert_eq!(page.expect_err("no such page").code, "wrong_limit");
    }
    let taken = desk.take("round-1", Group::Rule(everybody())).await;
    let too_long = "k".repeat(SNAPSHOT_KEY_LENGTH + 1);
    for key in ["", &too_long] {
        let group = Group::Rule(everybody());
        let mistake = desk.ask_for(key, group).await;
        assert_eq!(mistake.expect_err("no such key").code, "wrong_key");
        let smaller = desk.smaller(key, taken.id, &ids[..1], true);
        assert_eq!(desk.narrow(smaller).await, Err("wrong_key".to_owned()));
    }
    let longest = &too_long[1..];
    desk.take(longest, Group::Rule(everybody())).await;
    let nobody = ContactId(uuid::Uuid::nil());
    let crowd = vec![nobody; MAX_PEOPLE + 1];
    let smaller = desk.smaller("smaller", taken.id, &crowd, true);
    assert_eq!(desk.narrow(smaller).await, Err("too_many".to_owned()));
    let smaller = desk.smaller("smaller", taken.id, &crowd[1..], true);
    let same = desk.narrow(smaller).await.expect("a snapshot");
    assert_eq!(same.count, 3, "nobody of them was there");
    for (contacts, code) in [(&crowd[..], Some("too_many")), (&crowd[1..], None)] {
        let asked = WhoFits {
            project: desk.project,
            group: Group::Rule(everybody()),
            contacts: contacts.to_vec(),
        };
        let mistake = desk.audience.who_fits(&desk.call, asked).await.err();
        assert_eq!(mistake.as_ref().map(|mistake| &*mistake.code), code);
    }
}
