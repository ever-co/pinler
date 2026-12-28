// SPDX-License-Identifier: Apache-2.0
//! The fake passes the suite, and the suite notices each fault planted into it.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_receivers_api::testing::conformance::{self, Bench};
use ever_pinler_receivers_api::testing::{FakeReceivers, NewReceiver, WaitingEvent};
use ever_pinler_receivers_api::{
    AskReceivers, ReceiverId, ReceiverLine, ReceiverState, ReceiversSend, TellReceiver,
    ToldReceiver, WORDS_LENGTH,
};
use ever_pinler_test_utils::{CountedIds, FakeTransaction, Transactions};

/// What a careless implementation could get wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fault {
    None,
    SendsTwice,
    LeavesWithoutTheCaller,
    LosesWhatHappensInAPause,
    TellsAnyProject,
    ListsAnyProject,
    CutsLongWords,
    GivesDetailsInAnyOrder,
}

struct Receivers {
    inner: FakeReceivers,
    fault: Fault,
    added: Arc<Mutex<Vec<(ReceiverId, NewReceiver)>>>,
}

impl Receivers {
    fn added(&self, id: ReceiverId) -> Option<NewReceiver> {
        let added = self.added.lock().expect("the receivers");
        let mut added = added.iter();
        added
            .find(|(own, _)| *own == id)
            .map(|(_, one)| one.clone())
    }
}

#[async_trait]
impl ReceiversSend for Receivers {
    async fn tell(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut tell: TellReceiver,
    ) -> Answer<Result<ToldReceiver, Problem>> {
        let receiver = self.added(tell.receiver);
        match self.fault {
            Fault::SendsTwice => {
                let waiting = self.inner.waiting(call.scope()?.workspace()).len();
                tell.key = format!("{}#{waiting}", tell.key);
            }
            Fault::LeavesWithoutTheCaller => {
                let own = FakeTransaction::begin();
                let told = self.inner.tell(call, &own, tell).await;
                own.keep();
                return told;
            }
            Fault::LosesWhatHappensInAPause
                if receiver
                    .as_ref()
                    .is_some_and(|one| one.state == ReceiverState::Paused) =>
            {
                let own = FakeTransaction::begin();
                return self.inner.tell(call, &own, tell).await;
            }
            Fault::TellsAnyProject => {
                let projects = receiver.and_then(|one| one.projects);
                tell.project = projects
                    .and_then(|all| all.first().copied())
                    .unwrap_or(tell.project);
            }
            Fault::CutsLongWords => {
                tell.words = tell.words.chars().take(WORDS_LENGTH).collect();
            }
            _ => {}
        }
        self.inner.tell(call, transaction, tell).await
    }

    async fn receivers(&self, call: &Call, ask: AskReceivers) -> Answer<Vec<ReceiverLine>> {
        let mut lines = self.inner.receivers(call, ask).await?;
        match self.fault {
            Fault::GivesDetailsInAnyOrder => {
                for line in &mut lines {
                    line.details.reverse();
                }
            }
            Fault::ListsAnyProject => {
                let added = self.added.lock().expect("the receivers").clone();
                lines = added
                    .into_iter()
                    .map(|(id, one)| ReceiverLine {
                        id,
                        host: one.host,
                        details: one.details,
                        state: one.state,
                    })
                    .collect();
            }
            _ => {}
        }
        Ok(lines)
    }
}

struct FakeBench {
    inner: FakeReceivers,
    fault: Fault,
    projects: Mutex<u64>,
    added: Arc<Mutex<Vec<(ReceiverId, NewReceiver)>>>,
}

impl FakeBench {
    fn with(fault: Fault) -> Self {
        Self {
            inner: FakeReceivers::default(),
            fault,
            projects: Mutex::default(),
            added: Arc::default(),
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
    fn service(&self) -> Arc<dyn ReceiversSend> {
        if self.fault == Fault::None {
            return Arc::new(self.inner.clone());
        }
        Arc::new(Receivers {
            inner: self.inner.clone(),
            fault: self.fault,
            added: Arc::clone(&self.added),
        })
    }

    async fn add_project(&self, _: &Workspace) -> ProjectId {
        let mut projects = self.projects.lock().expect("the projects");
        *projects += 1;
        ProjectId(CountedIds::nth(0x9A0_0000 + *projects))
    }

    async fn add_receiver(&self, workspace: &Workspace, receiver: NewReceiver) -> ReceiverId {
        let id = self.inner.add(workspace.id, receiver.clone());
        self.added
            .lock()
            .expect("the receivers")
            .push((id, receiver));
        id
    }

    async fn waiting(&self, workspace: &Workspace) -> Vec<WaitingEvent> {
        self.inner.waiting(workspace.id)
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
        telling_once,
        undoing,
        waiting_in_every_state,
        keeping_apart,
        refusing,
        listing,
    )
}

#[tokio::test]
async fn the_fake_passes_the_suite() {
    assert_eq!(failed(Fault::None).await, [] as [&str; 0]);
}

#[tokio::test]
async fn the_suite_notices_every_planted_fault() {
    let table = [
        (Fault::SendsTwice, "telling_once"),
        (Fault::LeavesWithoutTheCaller, "undoing"),
        (Fault::LosesWhatHappensInAPause, "waiting_in_every_state"),
        (Fault::TellsAnyProject, "keeping_apart"),
        (Fault::ListsAnyProject, "keeping_apart"),
        (Fault::CutsLongWords, "refusing"),
        (Fault::GivesDetailsInAnyOrder, "listing"),
    ];
    for (fault, case) in table {
        let failed = failed(fault).await;
        assert!(
            failed.contains(&case),
            "{fault:?} fails {failed:?}, not {case}"
        );
    }
}
