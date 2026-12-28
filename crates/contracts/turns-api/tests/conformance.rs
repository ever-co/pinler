// SPDX-License-Identifier: Apache-2.0
//! The fake passes the suite, and the suite notices each fault planted into it.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract::{Answer, Call, Nothing};
use ever_pinler_core::id::{ContactId, PersonId, WorkspaceId};
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{CountedIds, FakeTransaction, Transactions};
use ever_pinler_turns_api::testing::conformance::{self, Bench};
use ever_pinler_turns_api::testing::{FakeTurns, NEEDS_ANSWER, forms};
use ever_pinler_turns_api::{
    AskWaiting, CloseTurn, HowClosed, MAX_WAITING, OpenTurn, Turn, TurnClosed, TurnId, TurnsList,
    VALUE_LENGTH,
};
use time::OffsetDateTime;

const EDITOR: Actor = Actor::Person(PersonId(CountedIds::nth(1)));
const VIEWER: Actor = Actor::Person(PersonId(CountedIds::nth(2)));

/// What a careless implementation could get wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fault {
    None,
    ShowsEveryProject,
    MakesAnotherRow,
    KeepsWhatIsUndone,
    CutsLongValues,
    TakesAnyKind,
    SaysNothing,
    SaysItTwice,
    BringsTheSameBack,
    KeepsAwayWhatChanged,
    KeepsTheLaterTime,
    TurnsTheOrderAround,
    TakesAnyLimit,
    ShowsItToEverybody,
    ForgetsWhoItIsAbout,
    TakesANameOfNobody,
    ErasesOneIdOnly,
    ErasesInEveryProject,
    KeepsWhatIsClosed,
    TellsOfTheErase,
}

struct Turns {
    inner: FakeTurns,
    fault: Fault,
    projects: Arc<Mutex<Vec<ProjectId>>>,
}

impl Turns {
    async fn close_first(&self, call: &Call, open: &OpenTurn, how: HowClosed) {
        let own = FakeTransaction::begin();
        let close = CloseTurn {
            kind: open.kind.clone(),
            record: open.record.clone(),
            how,
            actor: EDITOR,
        };
        self.inner.close(call, &own, close).await.expect("closed");
        own.keep();
    }

    fn was(&self, call: &Call, open: &OpenTurn) -> Option<Turn> {
        let workspace = call.scope().expect("a workspace").workspace();
        let mut rows = self.inner.rows(workspace).into_iter();
        rows.find(|row| row.record == open.record && row.kind == open.kind)
    }
}

#[async_trait]
impl TurnsList for Turns {
    async fn open(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut open: OpenTurn,
    ) -> Answer<Result<Turn, Problem>> {
        let was = self.was(call, &open);
        let later = was.as_ref().and_then(|row| row.put_off_until);
        let how = was.as_ref().and_then(|row| Some(row.closed.as_ref()?.how));
        match self.fault {
            Fault::MakesAnotherRow if was.is_some() => {
                open.record.id = CountedIds::nth(0xBAD);
            }
            Fault::KeepsWhatIsUndone => {
                let own = FakeTransaction::begin();
                let answer = self.inner.open(call, &own, open).await;
                own.keep();
                return answer;
            }
            Fault::CutsLongValues => {
                for value in open.values.values_mut() {
                    *value = value.chars().take(VALUE_LENGTH).collect();
                }
            }
            Fault::TakesAnyKind => open.kind = forms()[4].kind.clone(),
            Fault::ForgetsWhoItIsAbout if open.kind != NEEDS_ANSWER => open.contact = None,
            Fault::TakesANameOfNobody if open.contact.is_none() => {
                open.contact = Some(ContactId(CountedIds::nth(0xBAD)));
            }
            Fault::BringsTheSameBack if how == Some(HowClosed::NotNeeded) => {
                self.close_first(call, &open, HowClosed::Gone).await;
            }
            _ => {}
        }
        let answer = self.inner.open(call, transaction, open.clone()).await?;
        match (self.fault, later, how) {
            (Fault::KeepsTheLaterTime, Some(until), _) => {
                self.inner
                    .put_off(answer.as_ref().expect("a row").id, until);
            }
            (Fault::KeepsAwayWhatChanged, _, Some(HowClosed::NotNeeded)) => {
                self.close_first(call, &open, HowClosed::NotNeeded).await;
            }
            _ => {}
        }
        Ok(answer)
    }

    async fn close(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut close: CloseTurn,
    ) -> Answer<Nothing> {
        if self.fault == Fault::TakesAnyKind {
            close.kind = forms()[4].kind.clone();
        }
        self.inner.close(call, transaction, close).await
    }

    async fn waiting(&self, call: &Call, mut ask: AskWaiting) -> Answer<Vec<Turn>> {
        match self.fault {
            Fault::TakesAnyLimit => ask.limit = ask.limit.clamp(1, MAX_WAITING),
            Fault::ShowsItToEverybody => ask.who = EDITOR,
            Fault::ShowsEveryProject => {
                let mut every = Vec::new();
                let projects = self.projects.lock().expect("the projects").clone();
                for project in projects {
                    let ask = AskWaiting {
                        project,
                        ..ask.clone()
                    };
                    every.extend(self.inner.waiting(call, ask).await?);
                }
                return Ok(every);
            }
            _ => {}
        }
        let mut rows = self.inner.waiting(call, ask).await?;
        if self.fault == Fault::TurnsTheOrderAround {
            rows.reverse();
        }
        Ok(rows)
    }
}

struct FakeBench {
    inner: FakeTurns,
    fault: Fault,
    projects: Arc<Mutex<Vec<ProjectId>>>,
    /// The events of an erase, for the fault that sends some.
    told: Mutex<Vec<TurnClosed>>,
}

/// What a careless erase would tell the others.
fn gone(turn: &Turn) -> TurnClosed {
    TurnClosed {
        turn_id: turn.id,
        project_id: turn.project,
        kind: turn.kind.clone(),
        record: turn.record.clone(),
        how: HowClosed::Gone,
    }
}

impl FakeBench {
    fn with(fault: Fault) -> Self {
        let inner = FakeTurns::new(forms());
        inner.only_looks(VIEWER);
        Self {
            inner,
            fault,
            projects: Arc::default(),
            told: Mutex::default(),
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
    fn turns(&self) -> Arc<dyn TurnsList> {
        if self.fault == Fault::None {
            return Arc::new(self.inner.clone());
        }
        Arc::new(Turns {
            inner: self.inner.clone(),
            fault: self.fault,
            projects: Arc::clone(&self.projects),
        })
    }

    async fn add_project(&self, _: &Workspace) -> ProjectId {
        let mut projects = self.projects.lock().expect("the projects");
        let project = ProjectId(CountedIds::nth(0x9A0_0000 + projects.len() as u64));
        projects.push(project);
        project
    }

    fn decides(&self) -> Actor {
        EDITOR
    }

    fn only_looks(&self) -> Actor {
        VIEWER
    }

    async fn put_off(&self, _: &Workspace, row: TurnId, until: OffsetDateTime) {
        self.inner.put_off(row, until);
    }

    async fn erase_person(
        &self,
        workspace: &Workspace,
        ids: &[ContactId],
        mut project: Option<ProjectId>,
    ) {
        let theirs = |turn: &Turn| turn.contact.is_some_and(|one| ids.contains(&one));
        let rows = self.inner.rows(workspace.id).into_iter().filter(theirs);
        let mut ids = ids.to_vec();
        match self.fault {
            Fault::ErasesOneIdOnly => ids.truncate(1),
            Fault::ErasesInEveryProject => project = None,
            Fault::KeepsWhatIsClosed => {
                let waits = rows.filter(|turn| turn.closed.is_none());
                ids = waits.filter_map(|turn| turn.contact).collect();
            }
            Fault::TellsOfTheErase => {
                let mut told = self.told.lock().expect("the events");
                told.extend(rows.map(|turn| gone(&turn)));
            }
            _ => {}
        }
        self.inner.erase_person(workspace.id, &ids, project);
    }

    async fn closed(&self, _: &Workspace) -> Vec<TurnClosed> {
        let mut closed = self.inner.closed();
        match self.fault {
            Fault::SaysNothing => closed.clear(),
            Fault::SaysItTwice => closed.extend(closed.clone()),
            Fault::TellsOfTheErase => {
                closed.extend(self.told.lock().expect("the events").clone());
            }
            _ => {}
        }
        closed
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
        opening,
        undoing,
        refusing,
        closing,
        putting_away,
        putting_off,
        ordering,
        deciding,
        erasing,
    )
}

#[tokio::test]
async fn the_fake_passes_the_suite() {
    assert_eq!(failed(Fault::None).await, [] as [&str; 0]);
}

#[tokio::test]
async fn the_suite_notices_every_planted_fault() {
    let table = [
        (Fault::ShowsEveryProject, "opening"),
        (Fault::MakesAnotherRow, "opening"),
        (Fault::KeepsWhatIsUndone, "undoing"),
        (Fault::CutsLongValues, "refusing"),
        (Fault::TakesAnyKind, "refusing"),
        (Fault::TakesANameOfNobody, "refusing"),
        (Fault::SaysNothing, "closing"),
        (Fault::SaysItTwice, "closing"),
        (Fault::BringsTheSameBack, "putting_away"),
        (Fault::KeepsAwayWhatChanged, "putting_away"),
        (Fault::KeepsTheLaterTime, "putting_off"),
        (Fault::TurnsTheOrderAround, "ordering"),
        (Fault::TakesAnyLimit, "ordering"),
        (Fault::ShowsItToEverybody, "deciding"),
        (Fault::ForgetsWhoItIsAbout, "erasing"),
        (Fault::ErasesOneIdOnly, "erasing"),
        (Fault::ErasesInEveryProject, "erasing"),
        (Fault::KeepsWhatIsClosed, "erasing"),
        (Fault::TellsOfTheErase, "erasing"),
    ];
    for (fault, case) in table {
        let failed = failed(fault).await;
        assert!(
            failed.contains(&case),
            "{fault:?} fails {failed:?}, not {case}"
        );
    }
}
