// SPDX-License-Identifier: Apache-2.0
//! What every implementation of this contract holds to. The module and the fake run the same suite:
//!
//! ```ignore
//! #[tokio::test]
//! async fn nobody_on_the_list_is_free() {
//!     conformance::noting(&ModuleBench::new().await).await;
//! }
//! ```
//!
//! Each function wants a bench of its own, with an empty list.

use std::slice;
use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::ContactId;
use ever_pinler_core::name::{ModuleId, RecordKind};
use ever_pinler_core::principal::{Caller, Principal, Workspace};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::record::RecordRef;
use ever_pinler_people_api::{WrittenAddress, person_not_found};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_subscribers_api::AudienceId;
use ever_pinler_test_utils::{CountedIds, TEST_NOW, Transactions, call_in, two_workspaces};
use time::{Duration, OffsetDateTime};

use crate::{
    AddEntry, AddedEntry, Addressee, AskBlocks, AskBlocksHere, AskClients, Block, BlockReason,
    DeliverySuppression, EntryFor, EntryId, EntryReason, ImportEntries, ImportOrigin,
    ImportedEntries, ImportedEntry, Level, LiftEntry, LiftedBy, LiftedEntry, MAX_PEOPLE,
    OwnerInPerson, SignedUpAgain, Standing, entry_not_found, never_lifted, only_an_owner_lifts,
    person_lifts, say_why,
};

const NEWS: AudienceId = AudienceId(CountedIds::nth(0xA0D_0001));
const BETAS: AudienceId = AudienceId(CountedIds::nth(0xA0D_0002));
const WHY: &str = "Asked for it by phone.";

/// What a suite needs of the thing it tests: its service, and what stands around it.
#[async_trait]
pub trait Bench: Transactions {
    /// The service.
    fn suppression(&self) -> Arc<dyn DeliverySuppression>;

    /// Makes a project in this workspace, and the workspace when it is not there.
    async fn add_project(&self, workspace: &Workspace) -> ProjectId;

    /// Makes one person known in a project, with one id for each address. The first is the one they have now, the others
    /// are from before. Without an address they have one id.
    async fn add_person(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        addresses: &[&str],
    ) -> Vec<ContactId>;

    /// Makes somebody made up, to whom nothing is sent.
    async fn add_example(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        address: &str,
    ) -> ContactId;

    /// Says whether the projects of a workspace are separate clients.
    async fn separate_clients(&self, workspace: &Workspace, on: bool);

    /// Leaves out addresses several people read, such as `info@`, in this project.
    async fn leave_out_shared(&self, workspace: &Workspace, project: ProjectId);
}

/// Two projects of Acme and one of Birch, with what the steps below need.
struct Desk<'a, B> {
    bench: &'a B,
    list: Arc<dyn DeliverySuppression>,
    acme: Workspace,
    boats: ProjectId,
    tents: ProjectId,
    call: Call,
}

/// Whoever reads this address.
fn at(address: &str) -> Addressee {
    Addressee::Address(WrittenAddress::from(address))
}

fn message(number: u64) -> RecordRef {
    let (module, kind) = (
        ModuleId::from_static("inbox"),
        RecordKind::from_static("message"),
    );
    RecordRef::new(module, kind, CountedIds::nth(0x3E5_0000 + number))
}

/// The level this reason goes to, the furthest one.
fn level_of(reason: EntryReason) -> Level {
    let levels = [Level::Workspace, Level::Project, Level::Audience(NEWS)];
    let fitting = levels.into_iter().find(|one| reason.goes_as_far_as(*one));
    fitting.expect("every reason has a level")
}

fn owner_of(workspace: &Workspace) -> OwnerInPerson {
    let principal = Principal {
        workspace: workspace.clone(),
        caller: Caller::LocalOwner,
    };
    OwnerInPerson::of(&principal).expect("an owner")
}

/// An entry about whoever reads this address, an hour ago.
fn entry_for(project: ProjectId, address: &str, reason: EntryReason) -> AddEntry {
    AddEntry {
        project,
        who: EntryFor::Address(WrittenAddress::from(address)),
        level: level_of(reason),
        reason,
        at: TEST_NOW - Duration::HOUR,
        because: None,
        note: None,
        actor: Actor::LocalOwner,
    }
}

/// The reasons of a standing with their levels.
fn read(standing: &Standing) -> Vec<(Level, BlockReason)> {
    let blocks = standing.blocks.iter();
    blocks.map(|block| (block.level, block.reason)).collect()
}

impl<'a, B: Bench> Desk<'a, B> {
    async fn new(bench: &'a B) -> Self {
        let [acme, _] = two_workspaces();
        Self {
            bench,
            list: bench.suppression(),
            boats: bench.add_project(&acme).await,
            tents: bench.add_project(&acme).await,
            call: call_in(&acme),
            acme,
        }
    }

    /// One person of Acme with these addresses, by their ids.
    async fn person<const COUNT: usize>(
        &self,
        project: ProjectId,
        addresses: [&str; COUNT],
    ) -> [ContactId; COUNT] {
        let ids = self.bench.add_person(&self.acme, project, &addresses).await;
        ids.try_into().expect("one id for each address")
    }

    async fn try_add(&self, entry: AddEntry) -> Answer<Result<AddedEntry, Problem>> {
        let transaction = self.bench.begin(self.acme.id).await;
        let added = self.list.add(&self.call, &transaction, entry).await;
        self.bench.keep(transaction).await;
        added
    }

    async fn add(&self, entry: AddEntry) -> AddedEntry {
        let added = self.try_add(entry).await;
        added.expect("an answer").expect("an entry")
    }

    async fn note(&self, project: ProjectId, address: &str, reason: EntryReason) -> EntryId {
        let added = self.add(entry_for(project, address, reason)).await;
        assert!(added.is_new, "{address} {reason:?} is new");
        added.entry.expect("the entry of this project")
    }

    async fn ask(
        &self,
        project: ProjectId,
        audience: Option<AudienceId>,
        people: Vec<Addressee>,
    ) -> Vec<Standing> {
        let asked = AskBlocks {
            project,
            audience,
            people: people.clone(),
        };
        let found = self.list.ask(&self.call, asked).await.expect("an answer");
        let named: Vec<Addressee> = found.iter().map(|one| one.who.clone()).collect();
        assert_eq!(named, people, "one answer for each, in their order");
        found
    }

    /// What speaks against one of them, for this project and its audience `NEWS`.
    async fn blocks(&self, project: ProjectId, who: Addressee) -> Vec<Block> {
        let mut found = self.ask(project, Some(NEWS), vec![who]).await;
        found.remove(0).blocks
    }

    async fn reasons(&self, project: ProjectId, address: &str) -> Vec<BlockReason> {
        let blocks = self.blocks(project, at(address)).await;
        blocks.into_iter().map(|block| block.reason).collect()
    }

    /// Whether the projects of a workspace are separate clients, asked for this project.
    async fn are_separate(&self, workspace: &Workspace, project: ProjectId) -> bool {
        let (call, asked) = (call_in(workspace), AskClients { project });
        let transaction = self.bench.begin(workspace.id).await;
        let clients = self.list.clients(&call, &transaction, asked).await;
        let clients = clients.expect("an answer");
        self.bench.keep(transaction).await;
        clients.separate
    }

    async fn lift(&self, asked: LiftEntry) -> Result<Option<LiftedEntry>, Problem> {
        let transaction = self.bench.begin(self.acme.id).await;
        let lifted = self.list.lift(&self.call, &transaction, asked).await;
        self.bench.keep(transaction).await;
        lifted.expect("an answer")
    }

    async fn owner_lifts(&self, entry: EntryId) -> Result<Option<LiftedEntry>, Problem> {
        self.lift(LiftEntry::ByOwner {
            entry,
            why: WHY.to_owned(),
            owner: owner_of(&self.acme),
        })
        .await
    }

    async fn signs_up_again(
        &self,
        project: ProjectId,
        contact: ContactId,
        at: OffsetDateTime,
    ) -> Result<Vec<LiftedEntry>, Problem> {
        let word = SignedUpAgain {
            contact,
            project,
            audience: NEWS,
            consent: CountedIds::nth(0xC05),
            at,
        };
        let transaction = self.bench.begin(self.acme.id).await;
        let lifted = self.list.signed_up_again(&self.call, &transaction, word);
        let lifted = lifted.await;
        self.bench.keep(transaction).await;
        lifted.expect("an answer")
    }

    async fn import(&self, list: ImportEntries) -> Answer<Result<ImportedEntries, Problem>> {
        let transaction = self.bench.begin(self.acme.id).await;
        let imported = self.list.import(&self.call, &transaction, list).await;
        self.bench.keep(transaction).await;
        imported
    }
}

/// Each reason blocks as far as it goes, for every spelling of the address, and nothing further.
pub async fn noting(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    for (number, reason) in EntryReason::ALL.into_iter().enumerate() {
        let address = format!("ada{number}@example.com");
        assert_eq!(desk.reasons(desk.boats, &address).await, [], "{reason:?}");
        desk.note(desk.boats, &address, reason).await;

        let expected = [(level_of(reason), BlockReason::from(reason))];
        let spelled = format!(" ADA{number}@Example.com ");
        for text in [&address, &spelled] {
            let found = desk.ask(desk.boats, Some(NEWS), vec![at(text)]).await;
            assert_eq!(read(&found[0]), expected, "{text}");
        }
        let elsewhere = desk.reasons(desk.tents, &address).await;
        let is_for_all = level_of(reason) == Level::Workspace;
        assert_eq!(elsewhere.is_empty(), !is_for_all, "{reason:?} in a project");
        for audience in [None, Some(BETAS)] {
            let found = desk.ask(desk.boats, audience, vec![at(&address)]).await;
            let is_for_news = matches!(level_of(reason), Level::Audience(_));
            assert_eq!(found[0].is_free(), is_for_news, "{reason:?} {audience:?}");
        }
    }
    let here = Level::Project;
    let one = AddEntry {
        level: here,
        ..entry_for(desk.boats, "ines@example.com", EntryReason::Manual)
    };
    desk.add(one).await;
    let blocked = BlockReason::Manual;
    assert_eq!(
        desk.reasons(desk.boats, "ines@example.com").await,
        [blocked]
    );
    assert_eq!(desk.reasons(desk.tents, "ines@example.com").await, []);

    let too_far = AddEntry {
        level: Level::Workspace,
        ..entry_for(desk.boats, "tom@example.com", EntryReason::NotThisProduct)
    };
    let error = desk.try_add(too_far).await.expect_err("a mistake");
    assert_eq!(error.code, "wrong_level");
    let no_address = entry_for(desk.boats, "tom", EntryReason::Manual);
    let refused = desk.try_add(no_address).await.expect("an answer");
    let errors = refused.expect_err("a refusal").errors;
    assert_eq!(errors[0].path, "who");
    assert_eq!(desk.reasons(desk.boats, "tom@example.com").await, []);
}

/// Up to 500 people are answered in their order. Somebody unknown is never free, and no workspace sees the list of another.
pub async fn asking(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let [ines] = desk.person(desk.boats, ["ines@example.com"]).await;
    let nowhere = bench.add_person(&desk.acme, desk.boats, &[]).await[0];
    let unknown = ContactId(CountedIds::nth(0xF_FFFF));
    desk.note(desk.boats, "ines@example.com", EntryReason::Complaint)
        .await;
    let people = vec![
        Addressee::Contact(ines),
        at("tom@example.com"),
        Addressee::Contact(nowhere),
        Addressee::Contact(unknown),
        at("no address"),
        Addressee::Contact(ines),
    ];
    let found = desk.ask(desk.boats, None, people).await;
    let complained = vec![(Level::Workspace, BlockReason::Complaint)];
    let no_address = vec![(Level::Project, BlockReason::NoAddress)];
    let expected = [
        complained.clone(),
        Vec::new(),
        no_address.clone(),
        no_address.clone(),
        no_address.clone(),
        complained,
    ];
    assert_eq!(found.iter().map(read).collect::<Vec<_>>(), expected);
    let there = desk.blocks(desk.tents, Addressee::Contact(ines)).await;
    assert_eq!(
        there[0].reason,
        BlockReason::NoAddress,
        "of another project"
    );

    let many = |count| AskBlocks {
        project: desk.boats,
        audience: None,
        people: vec![at("tom@example.com"); count],
    };
    let most = desk.list.ask(&desk.call, many(MAX_PEOPLE)).await;
    assert_eq!(most.expect("an answer").len(), MAX_PEOPLE);
    let error = desk.list.ask(&desk.call, many(MAX_PEOPLE + 1)).await;
    assert_eq!(error.expect_err("a mistake").code, "too_many");

    let [_, birch] = two_workspaces();
    let project = bench.add_project(&birch).await;
    let asked = AskBlocks {
        project,
        audience: None,
        people: vec![at("ines@example.com")],
    };
    let found = desk.list.ask(&call_in(&birch), asked).await;
    assert!(found.expect("an answer")[0].is_free(), "another workspace");
}

/// Everybody is asked with every id and every address they have or had. Only a dead address blocks nothing but itself, so
/// one from before stops no mail to the address of now.
pub async fn one_person(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let two = ["ada@example.com", "ada@example.org"];
    let [home, work] = desk.person(desk.boats, two).await;
    desk.note(desk.boats, "ada@example.org", EntryReason::HardBounce)
        .await;
    for id in [home, work] {
        let alive = desk.blocks(desk.boats, Addressee::Contact(id)).await;
        assert_eq!(alive, [] as [Block; 0], "a mail goes to the address of now");
    }
    let dead = desk.reasons(desk.boats, "ada@example.org").await;
    assert_eq!(dead, [BlockReason::HardBounce]);

    let by_id = AddEntry {
        who: EntryFor::Contact(work),
        ..entry_for(desk.boats, "", EntryReason::UnsubscribeAll)
    };
    desk.add(by_id).await;
    for who in [
        Addressee::Contact(home),
        Addressee::Contact(work),
        at("ada@example.com"),
        at("ada@example.org"),
    ] {
        let blocks = desk.blocks(desk.boats, who.clone()).await;
        let never = blocks
            .iter()
            .filter(|one| one.reason == BlockReason::UnsubscribeAll);
        assert_eq!(never.count(), 1, "{who:?}");
    }
    let never = BlockReason::UnsubscribeAll;
    let of_now = desk.reasons(desk.tents, "ada@example.com").await;
    assert_eq!(of_now, [never], "an address is known everywhere");
    let from_before = desk.reasons(desk.tents, "ada@example.org").await;
    let both = [never, BlockReason::HardBounce];
    assert_eq!(from_before, both, "and so is one from before");

    let unknown = AddEntry {
        who: EntryFor::Contact(ContactId(CountedIds::nth(0xF_FFFF))),
        ..entry_for(desk.boats, "", EntryReason::Manual)
    };
    let refused = desk.try_add(unknown).await.expect("an answer");
    assert_eq!(refused, Err(person_not_found()));
}

/// A company is everybody at its domain and below.
pub async fn companies(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let company = |level| AddEntry {
        who: EntryFor::Company("WWW.Example.com".to_owned()),
        level,
        ..entry_for(desk.boats, "", EntryReason::Manual)
    };
    desk.add(company(Level::Project)).await;
    for address in ["ada@example.com", "ada@mail.example.com"] {
        let blocks = desk.blocks(desk.boats, at(address)).await;
        assert_eq!(blocks.len(), 1, "{address}");
        assert!(blocks[0].company, "{address}");
        assert_eq!(blocks[0].sentence(), crate::COMPANY_SENTENCE);
    }
    for address in ["ada@notexample.com", "ada@example.org"] {
        assert_eq!(desk.reasons(desk.boats, address).await, [], "{address}");
    }
    assert_eq!(desk.reasons(desk.tents, "ada@example.com").await, []);
    desk.add(company(Level::Workspace)).await;
    let for_all = desk.reasons(desk.tents, "ada@example.com").await;
    assert_eq!(for_all, [BlockReason::Manual]);
    let wrong = AddEntry {
        reason: EntryReason::Legal,
        ..company(Level::Workspace)
    };
    let error = desk.try_add(wrong).await.expect_err("a mistake");
    assert_eq!(error.code, "wrong_level");
}

/// Of what another project caused, a project reads level and reason and nothing that tells when or by what.
pub async fn seen_from_another_project(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let who = "ines@example.com";
    let with = |project, number: u64| AddEntry {
        at: TEST_NOW - Duration::days(i64::try_from(number).expect("a small number")),
        because: Some(message(number)),
        ..entry_for(project, who, EntryReason::Complaint)
    };
    let first = desk.add(with(desk.boats, 3)).await;
    let own = Block {
        here: true,
        entry: first.entry,
        since: Some(TEST_NOW - Duration::days(3)),
        because: Some(message(3)),
        ..Block::plain(Level::Workspace, BlockReason::Complaint)
    };
    assert_eq!(
        desk.blocks(desk.boats, at(who)).await,
        slice::from_ref(&own)
    );
    let theirs = Block::plain(Level::Workspace, BlockReason::Complaint);
    assert_eq!(
        desk.blocks(desk.tents, at(who)).await,
        slice::from_ref(&theirs)
    );

    let again = desk.add(with(desk.tents, 1)).await;
    assert_eq!(
        (again.is_new, again.entry),
        (false, None),
        "no id of theirs"
    );
    let also_here = Block {
        here: true,
        since: Some(TEST_NOW - Duration::days(1)),
        because: Some(message(1)),
        ..theirs
    };
    assert_eq!(desk.blocks(desk.tents, at(who)).await, [also_here]);
    assert_eq!(desk.blocks(desk.boats, at(who)).await, [own], "as before");

    let same = desk.add(with(desk.boats, 3)).await;
    assert_eq!(
        (same.is_new, same.entry),
        (false, first.entry),
        "sent twice"
    );
}

/// Projects that are separate clients keep a complaint and a "never again" to themselves, from then on.
pub async fn separate_clients(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let before = "before@example.com";
    desk.note(desk.boats, before, EntryReason::Complaint).await;
    bench.separate_clients(&desk.acme, true).await;
    let complained = [BlockReason::Complaint];
    assert_eq!(
        desk.reasons(desk.tents, before).await,
        complained,
        "from before"
    );

    for (number, reason) in EntryReason::ALL.into_iter().enumerate() {
        let address = format!("ada{number}@example.com");
        desk.note(desk.boats, &address, reason).await;
        let here = desk.reasons(desk.boats, &address).await;
        assert_eq!(here, [BlockReason::from(reason)]);
        let there = desk.reasons(desk.tents, &address).await;
        let is_for_all = level_of(reason) == Level::Workspace && !reason.is_of_one_client();
        assert_eq!(there.is_empty(), !is_for_all, "{reason:?} for the others");
    }
    let both = "both@example.com";
    desk.note(desk.boats, both, EntryReason::Complaint).await;
    desk.note(desk.tents, both, EntryReason::Complaint).await;

    bench.separate_clients(&desk.acme, false).await;
    for address in [before, "ada0@example.com", "ada1@example.com", both] {
        for project in [desk.boats, desk.tents] {
            let reasons = desk.reasons(project, address).await;
            assert_eq!(reasons.len(), 1, "{address} holds for all again");
        }
    }
    bench.separate_clients(&desk.acme, true).await;
    let there = desk.reasons(desk.tents, "ada1@example.com").await;
    assert_eq!(there, complained, "turning it on loosens nothing");
}

/// Whoever shows one project what another one has learns first whether they are separate clients. A project of another
/// workspace always counts as one. Each workspace says it for
/// itself.
pub async fn one_client_or_several(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let [_, birch] = two_workspaces();
    let theirs = bench.add_project(&birch).await;
    bench
        .add_person(&birch, theirs, &["ines@example.com"])
        .await;
    let all = async || {
        [
            desk.are_separate(&desk.acme, desk.boats).await,
            desk.are_separate(&desk.acme, desk.tents).await,
            desk.are_separate(&birch, theirs).await,
            desk.are_separate(&desk.acme, theirs).await,
        ]
    };
    let nobody_is = [false, false, false, true];
    assert_eq!(all().await, nobody_is, "nobody said so");
    bench.separate_clients(&desk.acme, true).await;
    assert_eq!(all().await, [true, true, false, true]);
    bench.separate_clients(&desk.acme, false).await;
    assert_eq!(all().await, nobody_is, "and not any more");
}

/// An owner takes back what an owner may, one by one and with a reason.
pub async fn lifting(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    for (number, reason) in EntryReason::ALL.into_iter().enumerate() {
        let address = format!("ada{number}@example.com");
        let entry = desk.note(desk.boats, &address, reason).await;
        let level = level_of(reason);
        let expected = match reason.lifted_by() {
            LiftedBy::Owner => Ok(Some(LiftedEntry { level, reason })),
            LiftedBy::ThePerson => Err(person_lifts()),
            LiftedBy::Nobody => Err(never_lifted()),
        };
        let is_lifted = expected.is_ok();
        assert_eq!(desk.owner_lifts(entry).await, expected, "{reason:?}");
        let left = desk.reasons(desk.boats, &address).await;
        assert_eq!(left.is_empty(), is_lifted, "{reason:?}");
        if is_lifted {
            assert_eq!(desk.owner_lifts(entry).await, Ok(None), "a second time");
            let next = desk.note(desk.boats, &address, reason).await;
            assert_ne!(next, entry, "the next no is a new entry");
        }
    }
    let who = "ines@example.com";
    let entry = desk.note(desk.boats, who, EntryReason::Manual).await;
    let without_a_reason = LiftEntry::ByOwner {
        entry,
        why: "  because  ".to_owned(),
        owner: owner_of(&desk.acme),
    };
    assert_eq!(desk.lift(without_a_reason).await, Err(say_why()));
    assert_eq!(desk.reasons(desk.boats, who).await.len(), 1);
    let unknown = EntryId(CountedIds::nth(0xF_FFFF));
    assert_eq!(desk.owner_lifts(unknown).await, Err(entry_not_found()));

    let [_, birch] = two_workspaces();
    let transaction = bench.begin(birch.id).await;
    let theirs = LiftEntry::ByOwner {
        entry,
        why: WHY.to_owned(),
        owner: owner_of(&birch),
    };
    let lifted = desk.list.lift(&call_in(&birch), &transaction, theirs).await;
    bench.keep(transaction).await;
    assert_eq!(lifted.expect("an answer"), Err(entry_not_found()));
}

/// A person who corrects how an answer was sorted takes back what the sorting did, and nothing else.
pub async fn sorted_wrongly(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let never = |address: &str, because| AddEntry {
        because,
        ..entry_for(desk.boats, address, EntryReason::UnsubscribeAll)
    };
    let correct = |number, actor| LiftEntry::SortedWrongly {
        project: desk.boats,
        message: message(number),
        actor,
    };
    let [ines, tom] = ["ines@example.com", "tom@example.com"];
    desk.add(never(ines, Some(message(1)))).await;
    desk.add(never(tom, Some(message(2)))).await;
    let program = Actor::Module(ModuleId::from_static("inbox"));
    let refused = desk.lift(correct(1, program)).await;
    assert_eq!(refused, Err(only_an_owner_lifts()));
    assert_eq!(desk.reasons(desk.boats, ines).await.len(), 1);

    let taken_back = LiftedEntry {
        level: Level::Workspace,
        reason: EntryReason::UnsubscribeAll,
    };
    let lifted = desk.lift(correct(1, Actor::LocalOwner)).await;
    assert_eq!(lifted, Ok(Some(taken_back)));
    assert_eq!(desk.reasons(desk.boats, ines).await, []);
    assert_eq!(
        desk.reasons(desk.boats, tom).await.len(),
        1,
        "another answer"
    );
    assert_eq!(desk.lift(correct(1, Actor::LocalOwner)).await, Ok(None));

    let left_by_the_link = AddEntry {
        at: TEST_NOW,
        ..never(tom, None)
    };
    assert!(!desk.add(left_by_the_link).await.is_new);
    let put_there = entry_for(desk.boats, tom, EntryReason::Manual);
    desk.add(put_there).await;
    assert_eq!(desk.lift(correct(2, Actor::LocalOwner)).await, Ok(None));
    let stays = [BlockReason::UnsubscribeAll, BlockReason::Manual];
    assert_eq!(desk.reasons(desk.boats, tom).await, stays, "said twice");
}

/// Whoever signs up again and confirms takes back their own "no", as far as it was said before, and nobody else's.
pub async fn signing_up_again(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let [ines] = desk.person(desk.boats, ["ines@example.com"]).await;
    let who = "ines@example.com";
    for reason in EntryReason::ALL {
        desk.note(desk.boats, who, reason).await;
    }
    let other_list = AddEntry {
        level: Level::Audience(BETAS),
        ..entry_for(desk.boats, who, EntryReason::NotThisAudience)
    };
    desk.add(other_list).await;
    let too_early = TEST_NOW - Duration::HOUR * 2;
    let lifted = desk.signs_up_again(desk.boats, ines, too_early).await;
    assert_eq!(lifted, Ok(Vec::new()), "what was said after it stays");

    let of_the_person = EntryReason::ALL
        .into_iter()
        .filter(|one| one.lifted_by() == LiftedBy::ThePerson);
    let mut expected: Vec<LiftedEntry> = of_the_person
        .map(|reason| LiftedEntry {
            level: level_of(reason),
            reason,
        })
        .collect();
    expected.sort_unstable();
    let lifted = desk.signs_up_again(desk.boats, ines, TEST_NOW).await;
    assert_eq!(lifted, Ok(expected));
    let again = desk.signs_up_again(desk.boats, ines, TEST_NOW).await;
    assert_eq!(again, Ok(Vec::new()), "a second time");
    let left = desk.reasons(desk.boats, who).await;
    let stays = [
        BlockReason::Complaint,
        BlockReason::HardBounce,
        BlockReason::Erased,
        BlockReason::Legal,
        BlockReason::Manual,
    ];
    assert_eq!(left, stays);
    let betas = desk.ask(desk.boats, Some(BETAS), vec![at(who)]).await;
    let is_left = |one: &Block| one.reason == BlockReason::NotThisAudience;
    assert!(betas[0].blocks.iter().any(is_left), "another list");

    bench.separate_clients(&desk.acme, true).await;
    desk.note(desk.tents, who, EntryReason::UnsubscribeAll)
        .await;
    let lifted = desk.signs_up_again(desk.boats, ines, TEST_NOW).await;
    assert_eq!(lifted, Ok(Vec::new()), "another client");
    let unknown = ContactId(CountedIds::nth(0xF_FFFF));
    let refused = desk.signs_up_again(desk.boats, unknown, TEST_NOW).await;
    assert_eq!(refused, Err(person_not_found()));
}

/// A list from elsewhere is taken over once and as a whole.
pub async fn importing(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let line = |who, reason| ImportedEntry {
        who,
        level: level_of(reason),
        reason,
        on: Some((TEST_NOW - Duration::days(90)).date()),
        note: None,
    };
    let ada = || EntryFor::Address(WrittenAddress::from("ada@example.com"));
    let company = |domain: &str| EntryFor::Company(domain.to_owned());
    let list = |key: &str, entries| ImportEntries {
        project: desk.boats,
        key: key.to_owned(),
        origin: ImportOrigin::List("The list of the old shop".to_owned()),
        entries,
        actor: Actor::LocalOwner,
    };
    desk.note(desk.boats, "tom@example.com", EntryReason::Complaint)
        .await;
    let tom = EntryFor::Address(WrittenAddress::from("tom@example.com"));
    let lines = vec![
        line(ada(), EntryReason::UnsubscribeAll),
        line(tom, EntryReason::Complaint),
        line(company("example.org"), EntryReason::Manual),
    ];
    for _ in 0..2 {
        let imported = desk.import(list("one", lines.clone())).await;
        let imported = imported.expect("an answer").expect("the list");
        assert_eq!(imported.new, 2, "the same each time it is sent");
    }
    let blocks = desk.blocks(desk.boats, at("ada@example.com")).await;
    let day = (TEST_NOW - Duration::days(90)).date();
    assert_eq!(blocks[0].since.map(OffsetDateTime::date), Some(day));
    assert!(blocks[0].here, "of the project it was brought to");
    assert_eq!(desk.reasons(desk.boats, "tom@example.org").await.len(), 1);

    let other = vec![line(ada(), EntryReason::Complaint)];
    let error = desk
        .import(list("one", other))
        .await
        .expect_err("a mistake");
    assert_eq!(error.code, "key_in_use");
    let wrong = vec![
        line(company("example.net"), EntryReason::Manual),
        line(company("nowhere"), EntryReason::Manual),
    ];
    let refused = desk.import(list("two", wrong)).await.expect("an answer");
    let errors = refused.expect_err("a refusal").errors;
    assert_eq!(errors[0].path, "entries.1.who");
    let left = desk.reasons(desk.boats, "ada@example.net").await;
    assert_eq!(left, [], "one wrong line refuses all of them");
    let many = vec![line(ada(), EntryReason::Manual); MAX_PEOPLE + 1];
    let error = desk.import(list("three", many)).await;
    assert_eq!(error.expect_err("a mistake").code, "too_many");
}

/// Example people get nothing, and a project may leave out addresses several people read.
pub async fn beside_the_list(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let example = bench.add_example(&desk.acme, desk.boats, "ada@example.com");
    let example = example.await;
    let blocks = desk.blocks(desk.boats, Addressee::Contact(example)).await;
    let expected = Block::plain(Level::Project, BlockReason::Example);
    assert_eq!(blocks, [expected]);

    let shared = "info@example.com";
    assert_eq!(desk.reasons(desk.boats, shared).await, []);
    bench.leave_out_shared(&desk.acme, desk.boats).await;
    let left_out = [BlockReason::SharedAddress];
    assert_eq!(desk.reasons(desk.boats, shared).await, left_out);
    assert_eq!(
        desk.reasons(desk.tents, shared).await,
        [],
        "another project"
    );
    assert_eq!(desk.reasons(desk.boats, "ines@example.com").await, []);
}

/// Everything happens in the transaction of the caller, and is undone with it.
pub async fn undoing(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let who = "ines@example.com";
    let asked = || AskBlocksHere {
        project: desk.boats,
        audience: Some(NEWS),
        who: at(who),
    };
    let transaction = bench.begin(desk.acme.id).await;
    let entry = entry_for(desk.boats, who, EntryReason::Manual);
    let added = desk.list.add(&desk.call, &transaction, entry).await;
    let entry = added.expect("an answer").expect("an entry").entry;
    let entry = entry.expect("the entry of this project");
    let here = desk.list.ask_here(&desk.call, &transaction, asked()).await;
    assert!(
        !here.expect("an answer").is_free(),
        "seen where it was made"
    );
    bench.undo(transaction).await;
    assert_eq!(desk.reasons(desk.boats, who).await, []);
    assert_eq!(desk.owner_lifts(entry).await, Err(entry_not_found()));

    let entry = desk.note(desk.boats, who, EntryReason::Manual).await;
    let transaction = bench.begin(desk.acme.id).await;
    let lift = LiftEntry::ByOwner {
        entry,
        why: WHY.to_owned(),
        owner: owner_of(&desk.acme),
    };
    let lifted = desk.list.lift(&desk.call, &transaction, lift).await;
    assert!(lifted.expect("an answer").is_ok());
    bench.undo(transaction).await;
    assert_eq!(desk.reasons(desk.boats, who).await, [BlockReason::Manual]);
}
