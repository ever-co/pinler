// SPDX-License-Identifier: Apache-2.0
//! `receivers` in memory.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{CountedIds, FakeTransaction};

use crate::{
    AskReceivers, PersonDetail, ReceiverId, ReceiverLine, ReceiverState, ReceiversSend,
    SentEventId, TellReceiver, ToldReceiver, receiver_not_found,
};

/// A receiver somebody adds, as a person does it on the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewReceiver {
    /// The host of its address.
    pub host: String,
    /// The projects it is for, or all of them.
    pub projects: Option<Vec<ProjectId>>,
    /// What it gets about a person.
    pub details: Vec<PersonDetail>,
    /// How it is.
    pub state: ReceiverState,
}

impl NewReceiver {
    /// One that works, for these projects, without a detail about anybody.
    #[must_use]
    pub fn at(host: &str, projects: &[ProjectId]) -> Self {
        Self {
            host: host.to_owned(),
            projects: Some(projects.to_vec()),
            details: Vec::new(),
            state: ReceiverState::Works,
        }
    }

    fn is_for(&self, project: ProjectId) -> bool {
        let projects = self.projects.as_ref();
        projects.is_none_or(|projects| projects.contains(&project))
    }
}

/// What waits for a receiver because a step told it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaitingEvent {
    /// Its line in the log.
    pub send: SentEventId,
    /// What the step said, with its words as they are sent.
    pub told: TellReceiver,
}

#[derive(Debug, Clone, Default)]
struct State {
    receivers: Vec<(WorkspaceId, ReceiverId, NewReceiver)>,
    waiting: Vec<(WorkspaceId, WaitingEvent)>,
    /// How many were ever told, so that an id is never given twice.
    told: u64,
}

/// The service without a database. A copy shares the same receivers.
#[derive(Debug, Clone, Default)]
pub struct FakeReceivers(Arc<Mutex<State>>);

impl FakeReceivers {
    /// Adds a receiver to a workspace.
    pub fn add(&self, workspace: WorkspaceId, receiver: NewReceiver) -> ReceiverId {
        let mut state = self.state();
        let id = ReceiverId(CountedIds::nth(0x5EC_0000 + state.receivers.len() as u64));
        state.receivers.push((workspace, id, receiver));
        id
    }

    /// What waits in a workspace, the oldest first.
    #[must_use]
    pub fn waiting(&self, workspace: WorkspaceId) -> Vec<WaitingEvent> {
        let state = self.state();
        let own = state
            .waiting
            .iter()
            .filter(|(owner, _)| *owner == workspace);
        own.map(|(_, waiting)| waiting.clone()).collect()
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[async_trait]
impl ReceiversSend for FakeReceivers {
    async fn tell(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        tell: TellReceiver,
    ) -> Answer<Result<ToldReceiver, Problem>> {
        let workspace = call.scope()?.workspace();
        let told = match tell.check()? {
            Ok(told) => told,
            Err(problem) => return Ok(Err(problem)),
        };
        let mut state = self.state();
        let mut waiting = state.waiting.iter();
        let before = waiting.find(|(owner, one)| *owner == workspace && one.told.key == told.key);
        if let Some((_, before)) = before {
            return Ok(Ok(ToldReceiver {
                send: before.send,
                was_there: true,
            }));
        }
        let is_there = state.receivers.iter().any(|(owner, id, receiver)| {
            *owner == workspace && *id == told.receiver && receiver.is_for(told.project)
        });
        if !is_there {
            return Ok(Err(receiver_not_found()));
        }
        let send = SentEventId(CountedIds::nth(0x5E4_0000 + state.told));
        state.told += 1;
        state.waiting.push((workspace, WaitingEvent { send, told }));
        let shared = Arc::clone(&self.0);
        FakeTransaction::on_undo(transaction, move || {
            let mut state = shared.lock().unwrap_or_else(PoisonError::into_inner);
            state.waiting.retain(|(_, one)| one.send != send);
        });
        Ok(Ok(ToldReceiver {
            send,
            was_there: false,
        }))
    }

    async fn receivers(&self, call: &Call, ask: AskReceivers) -> Answer<Vec<ReceiverLine>> {
        let workspace = call.scope()?.workspace();
        let state = self.state();
        let own = state
            .receivers
            .iter()
            .filter(|(owner, _, receiver)| *owner == workspace && receiver.is_for(ask.project));
        let mut lines: Vec<ReceiverLine> = own
            .map(|(_, id, receiver)| {
                let details = PersonDetail::ALL.into_iter();
                ReceiverLine {
                    id: *id,
                    host: receiver.host.clone(),
                    details: details
                        .filter(|one| receiver.details.contains(one))
                        .collect(),
                    state: receiver.state,
                }
            })
            .collect();
        lines.sort_by(|one, other| (&one.host, one.id).cmp(&(&other.host, other.id)));
        Ok(lines)
    }
}
