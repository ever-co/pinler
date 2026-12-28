// SPDX-License-Identifier: Apache-2.0
//! The fake passes the suite, and the suite notices each fault planted into it.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::{ContactId, WorkspaceId};
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_delivery_api::testing::FakeDelivery;
use ever_pinler_delivery_api::testing::conformance::{self, Bench};
use ever_pinler_delivery_api::{
    AddEntry, AddedEntry, Addressee, AskBlocks, AskBlocksHere, AskClients, Block, BlockReason,
    Clients, DeliverySuppression, EntryId, EntryReason, ImportEntries, ImportedEntries, Level,
    LiftEntry, LiftedEntry, MAX_PEOPLE, SignedUpAgain, Standing,
};
use ever_pinler_people_api::WrittenAddress;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{
    CountedIds, FakeTransaction, TEST_NOW, Transactions, call_in, two_workspaces,
};
use time::Duration;

/// What a careless implementation could get wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fault {
    None,
    ForgetsTheLevel,
    PutsAProjectForAll,
    ForgetsTheAudience,
    TakesAnyReason,
    MixesTheOrder,
    LetsUnknownPeopleThrough,
    TakesAnyNumber,
    MixesWorkspaces,
    AsksOneIdOnly,
    BlocksAPersonForADeadAddress,
    TakesTheAddressOfTheId,
    ForgetsAddressesFromBefore,
    ForgetsWhatIsBelowADomain,
    ForgetsTheCompany,
    TellsTheDateOfOthers,
    TellsTheEntryOfOthers,
    ForgetsTheSecondCause,
    SeparatesNobody,
    SaysNobodyIsSeparate,
    SaysItForEverybody,
    AnswersForAnyProject,
    KeepsADeadAddressToItself,
    LoosensWhatWasBefore,
    LiftsWhatStays,
    LiftsWithoutAReason,
    LiftsASecondTime,
    LetsAProgramCorrect,
    LiftsWhatWasSaidLater,
    ImportsAgain,
    TakesOtherLinesForAKey,
    KeepsTheGoodLines,
    ForgetsTheDay,
    WritesToExamples,
    LeavesNobodyOut,
    KeepsWhatIsUndone,
    DoesNotSeeItsOwnTransaction,
}

struct Delivery {
    inner: FakeDelivery,
    fault: Fault,
    is_separate: Arc<AtomicBool>,
    imports: AtomicU64,
    behind: Behind,
}

/// The address each id was made for.
type Behind = Arc<Mutex<HashMap<ContactId, WrittenAddress>>>;

impl Delivery {
    /// Asks for the address an id was made for, whichever the person has now.
    async fn ask_by_id(&self, call: &Call, mut asked: AskBlocks) -> Answer<Vec<Standing>> {
        let people = asked.people.clone();
        let behind = self.behind.lock().expect("a free lock").clone();
        for who in &mut asked.people {
            if let Addressee::Contact(id) = who
                && let Some(address) = behind.get(id)
            {
                *who = Addressee::Address(address.clone());
            }
        }
        let found = self.inner.ask(call, asked).await?;
        let found = found.into_iter().zip(people);
        let found = found.map(|(standing, who)| Standing { who, ..standing });
        Ok(found.collect())
    }

    fn call(&self, call: &Call) -> Call {
        if self.fault == Fault::MixesWorkspaces {
            return call_in(&two_workspaces()[0]);
        }
        call.clone()
    }

    fn is_forgotten(&self, who: &Addressee, block: &Block) -> bool {
        let below = |text: &str| text.contains("@mail.");
        let from_before = |who: &Addressee| *who == Addressee::Address("ada@example.org".into());
        match self.fault {
            Fault::LetsUnknownPeopleThrough => block.reason == BlockReason::NoAddress,
            Fault::WritesToExamples => block.reason == BlockReason::Example,
            Fault::LeavesNobodyOut => block.reason == BlockReason::SharedAddress,
            Fault::KeepsADeadAddressToItself => {
                block.reason == BlockReason::HardBounce && !block.here
            }
            Fault::LoosensWhatWasBefore => {
                self.is_separate.load(Ordering::SeqCst)
                    && block.reason == BlockReason::Complaint
                    && !block.here
            }
            Fault::ForgetsAddressesFromBefore => {
                from_before(who) && block.reason == BlockReason::UnsubscribeAll && !block.here
            }
            Fault::ForgetsWhatIsBelowADomain => {
                block.company && matches!(who, Addressee::Address(text) if below(&text.0))
            }
            _ => false,
        }
    }

    fn spoil(&self, mut standing: Standing) -> Standing {
        let Standing { who, blocks } = &mut standing;
        blocks.retain(|block| !self.is_forgotten(who, block));
        for block in blocks {
            match self.fault {
                Fault::ForgetsTheLevel => block.level = Level::Workspace,
                Fault::ForgetsTheCompany => block.company = false,
                Fault::TellsTheDateOfOthers => {
                    block.since = block.since.or(Some(TEST_NOW));
                }
                Fault::BlocksAPersonForADeadAddress if block.reason == BlockReason::Manual => {
                    block.reason = BlockReason::HardBounce;
                }
                _ => {}
            }
        }
        standing
    }

    fn spoil_entry(&self, entry: &mut AddEntry) {
        match self.fault {
            Fault::PutsAProjectForAll if entry.reason == EntryReason::Manual => {
                entry.level = Level::Workspace;
            }
            Fault::BlocksAPersonForADeadAddress if entry.reason == EntryReason::HardBounce => {
                entry.reason = EntryReason::Manual;
            }
            _ => {}
        }
    }
}

const LIFTED: LiftedEntry = LiftedEntry {
    level: Level::Workspace,
    reason: EntryReason::Manual,
};

#[async_trait]
impl DeliverySuppression for Delivery {
    async fn ask(&self, call: &Call, mut asked: AskBlocks) -> Answer<Vec<Standing>> {
        match self.fault {
            Fault::ForgetsTheAudience => asked.audience = None,
            Fault::TakesAnyNumber => asked.people.truncate(MAX_PEOPLE),
            Fault::MixesTheOrder => asked.people.reverse(),
            Fault::TakesTheAddressOfTheId => return self.ask_by_id(call, asked).await,
            _ => {}
        }
        let found = self.inner.ask(&self.call(call), asked).await?;
        Ok(found.into_iter().map(|one| self.spoil(one)).collect())
    }

    async fn ask_here(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: AskBlocksHere,
    ) -> Answer<Standing> {
        let mut found = self.inner.ask_here(call, transaction, asked).await?;
        if self.fault == Fault::DoesNotSeeItsOwnTransaction {
            found.blocks.clear();
        }
        Ok(self.spoil(found))
    }

    async fn add(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut entry: AddEntry,
    ) -> Answer<Result<AddedEntry, Problem>> {
        self.spoil_entry(&mut entry);
        let own = FakeTransaction::begin();
        let added = match self.fault {
            Fault::KeepsWhatIsUndone | Fault::ForgetsTheSecondCause => {
                self.inner.add(call, &own, entry).await
            }
            _ => self.inner.add(call, transaction, entry).await,
        };
        let is_known = matches!(&added, Ok(Ok(added)) if !added.is_new);
        if self.fault == Fault::ForgetsTheSecondCause && is_known {
            own.undo();
        } else {
            own.keep();
        }
        match (self.fault, added) {
            (Fault::TakesAnyReason, Err(_)) => Ok(Ok(AddedEntry {
                is_new: true,
                entry: None,
                stopped: 0,
            })),
            (Fault::TellsTheEntryOfOthers, Ok(Ok(added))) => {
                let entry = added.entry.or(Some(EntryId(CountedIds::nth(1))));
                Ok(Ok(AddedEntry { entry, ..added }))
            }
            (_, added) => added,
        }
    }

    async fn import(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut list: ImportEntries,
    ) -> Answer<Result<ImportedEntries, Problem>> {
        match self.fault {
            Fault::ImportsAgain => {
                let count = self.imports.fetch_add(1, Ordering::SeqCst);
                list.key = format!("{}:{count}", list.key);
            }
            Fault::ForgetsTheDay => {
                for line in &mut list.entries {
                    line.on = None;
                }
            }
            _ => {}
        }
        let first = ImportEntries {
            key: format!("{}:first", list.key),
            entries: list.entries.iter().take(1).cloned().collect(),
            ..list.clone()
        };
        let imported = self.inner.import(call, transaction, list).await;
        match (self.fault, imported) {
            (Fault::TakesOtherLinesForAKey, Err(error)) if error.code == "key_in_use" => {
                Ok(Ok(ImportedEntries { new: 0, stopped: 0 }))
            }
            (Fault::KeepsTheGoodLines, Ok(Err(refused))) => {
                let kept = self.inner.import(call, transaction, first).await?;
                kept.expect("the first line");
                Ok(Err(refused))
            }
            (_, imported) => imported,
        }
    }

    async fn lift(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut asked: LiftEntry,
    ) -> Answer<Result<Option<LiftedEntry>, Problem>> {
        match (self.fault, &mut asked) {
            (Fault::LiftsWithoutAReason, LiftEntry::ByOwner { why, .. }) => {
                "Because it is so.".clone_into(why);
            }
            (Fault::LetsAProgramCorrect, LiftEntry::SortedWrongly { actor, .. }) => {
                *actor = Actor::LocalOwner;
            }
            _ => {}
        }
        let lifted = self.inner.lift(call, transaction, asked).await?;
        match (self.fault, lifted) {
            (Fault::LiftsWhatStays, Err(refused)) if &*refused.code == "never_lifted" => {
                Ok(Ok(Some(LIFTED)))
            }
            (Fault::LiftsASecondTime, Ok(None)) => Ok(Ok(Some(LIFTED))),
            (_, lifted) => Ok(lifted),
        }
    }

    async fn signed_up_again(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut word: SignedUpAgain,
    ) -> Answer<Result<Vec<LiftedEntry>, Problem>> {
        if self.fault == Fault::LiftsWhatWasSaidLater {
            word.at += Duration::DAY;
        }
        self.inner.signed_up_again(call, transaction, word).await
    }

    async fn clients(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: AskClients,
    ) -> Answer<Clients> {
        let clients = self.inner.clients(call, transaction, asked).await?;
        let separate = match self.fault {
            Fault::SaysNobodyIsSeparate => false,
            Fault::SaysItForEverybody => self.is_separate.load(Ordering::SeqCst),
            Fault::AnswersForAnyProject => {
                clients.separate && self.is_separate.load(Ordering::SeqCst)
            }
            _ => clients.separate,
        };
        Ok(Clients { separate })
    }
}

struct FakeBench {
    inner: FakeDelivery,
    fault: Fault,
    projects: AtomicU64,
    is_separate: Arc<AtomicBool>,
    behind: Behind,
}

impl FakeBench {
    fn with(fault: Fault) -> Self {
        Self {
            inner: FakeDelivery::default(),
            fault,
            projects: AtomicU64::new(0),
            is_separate: Arc::default(),
            behind: Arc::default(),
        }
    }
}

#[async_trait]
impl Transactions for FakeBench {
    type Transaction = FakeTransaction;

    async fn begin(&self, _: WorkspaceId) -> FakeTransaction {
        FakeTransaction::begin()
    }

    async fn keep(&self, transaction: FakeTransaction) {
        transaction.keep();
    }

    async fn undo(&self, transaction: FakeTransaction) {
        transaction.undo();
    }
}

#[async_trait]
impl Bench for FakeBench {
    fn suppression(&self) -> Arc<dyn DeliverySuppression> {
        Arc::new(Delivery {
            inner: self.inner.clone(),
            fault: self.fault,
            is_separate: Arc::clone(&self.is_separate),
            imports: AtomicU64::new(0),
            behind: Arc::clone(&self.behind),
        })
    }

    async fn add_project(&self, _: &Workspace) -> ProjectId {
        let count = self.projects.fetch_add(1, Ordering::SeqCst);
        ProjectId(CountedIds::nth(0x9A0_0000 + count))
    }

    async fn add_person(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        addresses: &[&str],
    ) -> Vec<ContactId> {
        if self.fault != Fault::AsksOneIdOnly {
            let ids = self.inner.add_person(workspace.id, project, addresses);
            let made_for = addresses.iter().map(|text| WrittenAddress::from(*text));
            let behind = ids.iter().copied().zip(made_for);
            self.behind.lock().expect("a free lock").extend(behind);
            return ids;
        }
        let apart = addresses.chunks(1);
        let ids = apart.map(|one| self.inner.add_person(workspace.id, project, one));
        ids.flatten().collect()
    }

    async fn add_example(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        address: &str,
    ) -> ContactId {
        self.inner.add_example(workspace.id, project, address)
    }

    async fn separate_clients(&self, workspace: &Workspace, on: bool) {
        if self.fault != Fault::SeparatesNobody {
            self.is_separate.store(on, Ordering::SeqCst);
            self.inner.separate_clients(workspace.id, on);
        }
    }

    async fn leave_out_shared(&self, _: &Workspace, project: ProjectId) {
        self.inner.leave_out_shared(project, true);
    }
}

/// Runs every case with this fault, and answers the names of those that failed.
async fn failed(fault: Fault) -> Vec<&'static str> {
    macro_rules! run {
        ($($case:ident),+ $(,)?) => {{
            let mut failed = Vec::new();
            $(
                let bench = FakeBench::with(fault);
                let case = tokio::spawn(async move { conformance::$case(&bench).await });
                if case.await.is_err() {
                    failed.push(stringify!($case));
                }
            )+
            failed
        }};
    }
    run!(
        noting,
        asking,
        one_person,
        companies,
        seen_from_another_project,
        separate_clients,
        one_client_or_several,
        lifting,
        sorted_wrongly,
        signing_up_again,
        importing,
        beside_the_list,
        undoing,
    )
}

#[tokio::test]
async fn the_fake_passes_the_suite() {
    assert_eq!(failed(Fault::None).await, [] as [&str; 0]);
}

#[tokio::test]
async fn the_suite_notices_every_planted_fault() {
    let table = [
        (Fault::ForgetsTheLevel, "noting"),
        (Fault::PutsAProjectForAll, "noting"),
        (Fault::ForgetsTheAudience, "noting"),
        (Fault::TakesAnyReason, "noting"),
        (Fault::MixesTheOrder, "asking"),
        (Fault::LetsUnknownPeopleThrough, "asking"),
        (Fault::TakesAnyNumber, "asking"),
        (Fault::MixesWorkspaces, "asking"),
        (Fault::AsksOneIdOnly, "one_person"),
        (Fault::BlocksAPersonForADeadAddress, "one_person"),
        (Fault::TakesTheAddressOfTheId, "one_person"),
        (Fault::ForgetsAddressesFromBefore, "one_person"),
        (Fault::ForgetsWhatIsBelowADomain, "companies"),
        (Fault::ForgetsTheCompany, "companies"),
        (Fault::TellsTheDateOfOthers, "seen_from_another_project"),
        (Fault::TellsTheEntryOfOthers, "seen_from_another_project"),
        (Fault::ForgetsTheSecondCause, "seen_from_another_project"),
        (Fault::ForgetsTheSecondCause, "sorted_wrongly"),
        (Fault::SeparatesNobody, "separate_clients"),
        (Fault::SaysNobodyIsSeparate, "one_client_or_several"),
        (Fault::SaysItForEverybody, "one_client_or_several"),
        (Fault::AnswersForAnyProject, "one_client_or_several"),
        (Fault::KeepsADeadAddressToItself, "separate_clients"),
        (Fault::LoosensWhatWasBefore, "separate_clients"),
        (Fault::LiftsWhatStays, "lifting"),
        (Fault::LiftsWithoutAReason, "lifting"),
        (Fault::LiftsASecondTime, "lifting"),
        (Fault::LetsAProgramCorrect, "sorted_wrongly"),
        (Fault::LiftsWhatWasSaidLater, "signing_up_again"),
        (Fault::ImportsAgain, "importing"),
        (Fault::TakesOtherLinesForAKey, "importing"),
        (Fault::KeepsTheGoodLines, "importing"),
        (Fault::ForgetsTheDay, "importing"),
        (Fault::WritesToExamples, "beside_the_list"),
        (Fault::LeavesNobodyOut, "beside_the_list"),
        (Fault::KeepsWhatIsUndone, "undoing"),
        (Fault::DoesNotSeeItsOwnTransaction, "undoing"),
    ];
    for (fault, case) in table {
        let failed = failed(fault).await;
        assert!(
            failed.contains(&case),
            "{fault:?} fails {failed:?}, not {case}"
        );
    }
}
