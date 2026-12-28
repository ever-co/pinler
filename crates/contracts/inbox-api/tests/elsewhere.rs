// SPDX-License-Identifier: Apache-2.0
//! The fake of the records of other parts passes the suite, and the suite notices each fault planted into it.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call, Nothing};
use ever_pinler_core::id::{ContactId, WorkspaceId};
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::record::RecordRef;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_inbox_api::testing::elsewhere::{
    ElsewhereBench, FakeElsewhere, keeping_apart, kinds, showing, undoing,
};
use ever_pinler_inbox_api::{InboxElsewhere, NoteElsewhere, ShownElsewhere};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{CountedIds, FakeTransaction, Transactions, call_in, two_workspaces};

/// The project a bench makes first.
const FIRST: ProjectId = ProjectId(CountedIds::nth(1));

/// What a careless implementation could get wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fault {
    None,
    KeepsTheFirst,
    KeepsTheLatest,
    KeepsOneRowForAll,
    KeepsWhatWaits,
    NeverLetsGo,
    HidesWhatDoesNotWait,
    ForgetsThePerson,
    KeepsWhatIsUndone,
    TakesAnyKind,
    MixesProjects,
    MixesWorkspaces,
}

struct Elsewhere {
    inner: FakeElsewhere,
    fault: Fault,
}

impl Elsewhere {
    fn standing(&self, call: &Call, asked: &NoteElsewhere) -> Option<ShownElsewhere> {
        let workspace = call.scope().ok()?.workspace();
        let shown = self.inner.shown(workspace, asked.project);
        shown.get(&asked.record).copied()
    }

    /// Whether the fault is to leave this call out.
    fn leaves_out(&self, call: &Call, asked: &NoteElsewhere) -> bool {
        let before = self.standing(call, asked);
        match self.fault {
            Fault::KeepsTheFirst => before.is_some() && asked.shows.is_some(),
            Fault::KeepsTheLatest => {
                let times = before.zip(asked.shows);
                times.is_some_and(|(before, now)| now.at < before.at)
            }
            Fault::KeepsWhatWaits => asked.shows.is_none() && before.is_some_and(|one| one.waits),
            Fault::NeverLetsGo => asked.shows.is_none(),
            _ => false,
        }
    }
}

#[async_trait]
impl InboxElsewhere for Elsewhere {
    async fn note(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut asked: NoteElsewhere,
    ) -> Answer<Nothing> {
        let mut call = call.clone();
        match self.fault {
            Fault::MixesProjects => asked.project = FIRST,
            Fault::MixesWorkspaces => {
                call = call_in(&two_workspaces()[0]);
                asked.project = FIRST;
            }
            Fault::HidesWhatDoesNotWait => asked.shows = asked.shows.filter(|one| one.waits),
            Fault::ForgetsThePerson => {
                asked.shows = asked.shows.map(|one| ShownElsewhere {
                    contact: None,
                    ..one
                });
            }
            Fault::KeepsWhatIsUndone => {
                let own = FakeTransaction::begin();
                let noted = self.inner.note(&call, &own, asked).await;
                own.keep();
                return noted;
            }
            _ => {}
        }
        if self.leaves_out(&call, &asked) {
            return Ok(Nothing {});
        }
        if self.fault == Fault::KeepsOneRowForAll && asked.project != FIRST {
            let elsewhere = NoteElsewhere {
                project: FIRST,
                shows: None,
                ..asked.clone()
            };
            self.inner.note(&call, transaction, elsewhere).await?;
        }
        let noted = self.inner.note(&call, transaction, asked).await;
        match (self.fault, noted) {
            (Fault::TakesAnyKind, Err(_)) => Ok(Nothing {}),
            (_, noted) => noted,
        }
    }
}

struct FakeBench {
    service: Arc<Elsewhere>,
    made: AtomicU64,
}

impl FakeBench {
    fn with(fault: Fault) -> Self {
        let inner = FakeElsewhere::new(kinds());
        Self {
            service: Arc::new(Elsewhere { inner, fault }),
            made: AtomicU64::new(0),
        }
    }

    fn next(&self) -> uuid::Uuid {
        CountedIds::nth(self.made.fetch_add(1, Ordering::SeqCst) + 1)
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
impl ElsewhereBench for FakeBench {
    fn elsewhere(&self) -> Arc<dyn InboxElsewhere> {
        self.service.clone()
    }

    async fn add_project(&self, _: &Workspace) -> ProjectId {
        ProjectId(self.next())
    }

    async fn add_person(&self, _: &Workspace, _: ProjectId) -> ContactId {
        ContactId(self.next())
    }

    async fn shown(
        &self,
        workspace: &Workspace,
        project: ProjectId,
    ) -> BTreeMap<RecordRef, ShownElsewhere> {
        self.service.inner.shown(workspace.id, project)
    }
}

/// Runs every case with this fault, and answers the names of those that failed.
async fn failed(fault: Fault) -> Vec<&'static str> {
    macro_rules! run {
        ($($case:ident),+) => {{
            let mut failed = Vec::new();
            $(
                let bench = FakeBench::with(fault);
                if tokio::spawn(async move { $case(&bench).await }).await.is_err() {
                    failed.push(stringify!($case));
                }
            )+
            failed
        }};
    }
    run!(showing, undoing, keeping_apart)
}

#[tokio::test]
async fn the_fake_passes_the_suite() {
    assert_eq!(failed(Fault::None).await, [] as [&str; 0]);
}

#[tokio::test]
async fn the_suite_notices_every_planted_fault() {
    let table = [
        (Fault::KeepsTheFirst, "showing"),
        (Fault::KeepsTheLatest, "showing"),
        (Fault::KeepsWhatWaits, "showing"),
        (Fault::NeverLetsGo, "showing"),
        (Fault::HidesWhatDoesNotWait, "showing"),
        (Fault::ForgetsThePerson, "showing"),
        (Fault::KeepsWhatIsUndone, "undoing"),
        (Fault::TakesAnyKind, "undoing"),
        (Fault::KeepsOneRowForAll, "keeping_apart"),
        (Fault::MixesProjects, "keeping_apart"),
        (Fault::MixesWorkspaces, "keeping_apart"),
    ];
    for (fault, case) in table {
        let failed = failed(fault).await;
        assert!(
            failed.contains(&case),
            "{fault:?} fails {failed:?}, not {case}"
        );
    }
}
