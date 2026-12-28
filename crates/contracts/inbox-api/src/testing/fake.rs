// SPDX-License-Identifier: Apache-2.0
//! `inbox` in memory. It reads no mailbox: a test hands over what came in.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_connections_api::AccountId;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::{ContactId, WorkspaceId};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_mail_api::Address;
use ever_pinler_mailbox_api::{Content, SenderProof};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::FakeTransaction;

use super::rows::{Place, Row, Rows};
use crate::{
    AddMessage, AddedMessage, Answers, AskAnswers, AskCoverage, AskMessages, AskReplyAddresses,
    AskReplyProof, Conversation, ConversationKind, Coverage, Direction, InboxThreads,
    MAX_OF_A_RECORD, MessagePage, NoReply, OpenConversation, ReadConversations, ReadSpan,
    ReplyProof, SenderId, Sorted, StartFrom, Started, StillHold, TakeIn, TakenIn, ThreadMessage,
    ThreadMessageId, WhichConversations, conversation_not_found, key_in_use, unknown_person,
};

/// A key in a project.
type Key = (WorkspaceId, ProjectId, String);

#[derive(Debug, Clone, Default)]
struct State {
    rows: Rows,
    added: HashMap<Key, (AddMessage, ThreadMessage)>,
    started: HashMap<Key, (StartFrom, Started)>,
    /// The mails that were taken in, by the account and what it calls them.
    taken: HashSet<(WorkspaceId, AccountId, String)>,
    /// The accounts whose mails nobody reads any more.
    stopped: HashSet<(WorkspaceId, AccountId)>,
}

/// The inbox without a database and without a mailbox. A copy shares the same conversations.
#[derive(Debug, Clone, Default)]
pub struct FakeInbox {
    state: Arc<Mutex<State>>,
}

impl FakeInbox {
    /// Makes a sender. With a span its answers are read, and its mails go out with a signed address.
    pub fn add_sender(
        &self,
        workspace: WorkspaceId,
        project: ProjectId,
        read: Option<ReadSpan>,
    ) -> SenderId {
        self.state().rows.add_sender(workspace, project, read)
    }

    /// Makes a person known by the address they write from.
    pub fn add_contact(
        &self,
        workspace: WorkspaceId,
        project: ProjectId,
        address: &str,
    ) -> ContactId {
        let address = Address::parse(address).expect("an address");
        self.state().rows.add_person(workspace, project, address)
    }

    /// Forgets a person. Their conversations stay until a test takes them away, as they do until every module was asked.
    pub fn erase_contact(&self, workspace: WorkspaceId, contact: ContactId) {
        self.state().rows.erase_person(workspace, contact);
    }

    /// Reads the mails of this account no more. Every account is read until then, for each project with a sender whose
    /// answers are read.
    pub fn stop_reading(&self, workspace: WorkspaceId, account: AccountId) {
        self.state().stopped.insert((workspace, account));
    }

    /// Sorts an answer, as a rule, a model or a person does.
    pub fn sort(&self, workspace: WorkspaceId, message: ThreadMessageId, sorted: Sorted) {
        self.state().rows.sort(workspace, message, sorted);
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Changes everything or nothing, until the transaction is undone.
    fn change<T>(
        &self,
        transaction: &dyn Transaction,
        step: impl FnOnce(&mut State) -> Result<T, Problem>,
    ) -> Result<T, Problem> {
        let mut state = self.state();
        let before = state.clone();
        let done = step(&mut state);
        if done.is_err() {
            *state = before;
            return done;
        }
        let shared = Arc::clone(&self.state);
        FakeTransaction::on_undo(transaction, move || {
            *shared.lock().unwrap_or_else(PoisonError::into_inner) = before;
        });
        done
    }
}

impl State {
    fn open(
        &mut self,
        workspace: WorkspaceId,
        asked: OpenConversation,
    ) -> Result<Conversation, Problem> {
        if self.rows.is_erased(workspace, asked.contact) {
            return Err(unknown_person());
        }
        let place = Place {
            workspace,
            project: asked.project,
            contact: asked.contact,
            record: asked.record,
        };
        let id = ThreadMessageId(self.rows.next());
        let sent = asked.sent;
        if self.rows.at(&place).is_none() {
            let (kind, title) = (ConversationKind::Mail, asked.title);
            self.rows.begin(place.clone(), kind, title, sent.at);
        }
        let row = self.rows.at(&place).expect("the one that is there now");
        if !row.knows(sent.id) {
            row.put(ThreadMessage {
                text: asked.text,
                sent: Some(sent.id),
                ..message(id, Direction::Ours, sent.at)
            });
            row.note_sent(sent);
        }
        Ok(row.conversation.clone())
    }

    fn add(&mut self, workspace: WorkspaceId, asked: AddMessage) -> Result<ThreadMessage, Problem> {
        let id = ThreadMessageId(self.rows.next());
        let row = self
            .rows
            .row_mut(workspace, asked.project, asked.conversation);
        let row = row.ok_or_else(conversation_not_found)?;
        let added = match asked.message.clone() {
            AddedMessage::Ours { sent, text } => {
                let added = ThreadMessage {
                    text: Some(text),
                    sent: Some(sent.id),
                    ..message(id, Direction::Ours, sent.at)
                };
                row.put(added.clone());
                row.note_sent(sent);
                row.answered();
                added
            }
            AddedMessage::Theirs { text, at, noted_by } => {
                let added = ThreadMessage {
                    text: Some(text),
                    sent: row.last_sent(),
                    noted_by: Some(noted_by),
                    ..message(id, Direction::Theirs, at)
                };
                row.put(added.clone());
                added
            }
        };
        let key = (workspace, asked.project, asked.key.clone());
        self.added.insert(key, (asked, added.clone()));
        Ok(added)
    }

    fn start(&mut self, workspace: WorkspaceId, asked: StartFrom) -> Result<Started, Problem> {
        if self.rows.is_erased(workspace, asked.contact) {
            return Err(unknown_person());
        }
        let place = Place {
            workspace,
            project: asked.project,
            contact: asked.contact,
            record: asked.record.clone(),
        };
        let id = ThreadMessageId(self.rows.next());
        if self.rows.at(&place).is_none() {
            let (kind, title) = (ConversationKind::Form, asked.title.clone());
            self.rows.begin(place.clone(), kind, title, asked.at);
        }
        let row = self.rows.at(&place).expect("the one that is there now");
        row.put(ThreadMessage {
            text: Some(asked.text.clone()),
            ..message(id, Direction::Theirs, asked.at)
        });
        let conversation = row.conversation.clone();
        let row = self.rows.row(workspace, asked.project, conversation.id);
        let row = row.ok_or_else(conversation_not_found)?;
        let proof = self.rows.proof(row).map_err(NoReply::problem)?;
        let started = Started {
            conversation,
            proof,
        };
        let key = (workspace, asked.project, asked.key.clone());
        self.started.insert(key, (asked, started.clone()));
        Ok(started)
    }

    fn take(&mut self, workspace: WorkspaceId, asked: &TakeIn) -> TakenIn {
        if self.stopped.contains(&(workspace, asked.account)) {
            return TakenIn::NotOurs;
        }
        let served = self.rows.served(workspace);
        let head = &asked.mail.head;
        let text = match &asked.mail.content {
            Content::Report(report) => {
                let number = report.returned.as_ref();
                let is_ours =
                    number.is_some_and(|one| self.rows.knows_number(workspace, &served, one));
                return if is_ours {
                    TakenIn::Taken
                } else {
                    TakenIn::NotOurs
                };
            }
            Content::Text(text) => text.text.clone(),
        };
        let id = ThreadMessageId(self.rows.next());
        let from = head.from.as_ref();
        let from = from.filter(|_| head.sender_proof != SenderProof::Forged);
        let found = self
            .rows
            .of_answer(workspace, &head.answers, &head.recipients, from);
        let Some((row, sent)) = found else {
            return TakenIn::NotOurs;
        };
        let (project, contact) = (row.conversation.project, row.conversation.contact);
        if !served.contains(&project) {
            return TakenIn::NotOurs;
        }
        let conversation = row.conversation.id;
        let place = (workspace, project, contact);
        let number = head.number.as_ref();
        let is_here = number.is_some_and(|number| row.has_number(number));
        let is_elsewhere = |number| sent.is_none() && self.rows.has_theirs(place, number);
        if is_here || number.is_some_and(is_elsewhere) {
            return TakenIn::Taken;
        }
        let own = |from: &Address| self.rows.is_of(workspace, project, contact, from);
        let is_proven = head.sender_proof == SenderProof::Proven
            && head.automatic.is_none()
            && head.from.as_ref().is_some_and(own);
        let row = self.rows.row_mut(workspace, project, conversation);
        let row = row.expect("the one that was just found");
        row.put(ThreadMessage {
            text,
            sent,
            automatic: head.automatic,
            ..message(id, Direction::Theirs, head.at)
        });
        row.note_theirs(id, head.number.clone(), is_proven);
        TakenIn::Taken
    }
}

/// A message of which nothing is known yet.
const fn message(
    id: ThreadMessageId,
    direction: Direction,
    at: time::OffsetDateTime,
) -> ThreadMessage {
    ThreadMessage {
        id,
        direction,
        at,
        text: None,
        sent: None,
        automatic: None,
        sorted: None,
        noted_by: None,
    }
}

fn page(row: &Row, asked: &AskMessages) -> MessagePage {
    let all = row.messages();
    let is_last = |one: &ThreadMessage| Some(one.id) == asked.after;
    let start = all.iter().position(is_last).map_or(0, |place| place + 1);
    let limit = usize::from(asked.limit.max(1));
    let messages: Vec<ThreadMessage> = all.iter().skip(start).take(limit).cloned().collect();
    let is_end = start + messages.len() >= all.len();
    let next = messages.last().map(|one| one.id).filter(|_| !is_end);
    MessagePage { messages, next }
}

#[async_trait]
impl InboxThreads for FakeInbox {
    async fn open(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: OpenConversation,
    ) -> Answer<Result<Conversation, Problem>> {
        let workspace = call.scope()?.workspace();
        Ok(self.change(transaction, |state| {
            asked.check()?;
            state.open(workspace, asked)
        }))
    }

    async fn add(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: AddMessage,
    ) -> Answer<Result<ThreadMessage, Problem>> {
        let workspace = call.scope()?.workspace();
        if let Err(refused) = asked.check()? {
            return Ok(Err(refused));
        }
        let key = (workspace, asked.project, asked.key.clone());
        let known = self.state().added.get(&key).cloned();
        if let Some((before, added)) = known {
            let is_same = before == asked;
            return is_same
                .then_some(Ok(added))
                .ok_or_else(|| key_in_use(&asked.key));
        }
        Ok(self.change(transaction, |state| state.add(workspace, asked)))
    }

    async fn read(&self, call: &Call, asked: ReadConversations) -> Answer<Vec<Conversation>> {
        let workspace = call.scope()?.workspace();
        asked.check()?;
        let state = self.state();
        let own = || {
            state
                .rows
                .of(workspace, asked.project)
                .map(|row| &row.conversation)
        };
        let found = match asked.which {
            WhichConversations::These(ids) => {
                let found = ids.iter().filter_map(|id| own().find(|one| one.id == *id));
                found.cloned().collect()
            }
            WhichConversations::About(record) => {
                let mut about: Vec<_> = own().filter(|one| one.record == record).cloned().collect();
                about.sort_by_key(|one| (std::cmp::Reverse(one.last_at), one.id));
                about.truncate(MAX_OF_A_RECORD);
                about
            }
        };
        Ok(found)
    }

    async fn messages(
        &self,
        call: &Call,
        asked: AskMessages,
    ) -> Answer<Result<MessagePage, Problem>> {
        let workspace = call.scope()?.workspace();
        asked.check()?;
        let state = self.state();
        let row = state.rows.row(workspace, asked.project, asked.conversation);
        let row = row.ok_or_else(conversation_not_found);
        Ok(row.map(|row| page(row, &asked)))
    }

    async fn reply_proof(
        &self,
        call: &Call,
        asked: AskReplyProof,
    ) -> Answer<Result<ReplyProof, Problem>> {
        let workspace = call.scope()?.workspace();
        let state = self.state();
        let row = state.rows.row(workspace, asked.project, asked.conversation);
        let row = row.ok_or(NoReply::NoConversation);
        let proof = row.and_then(|row| state.rows.proof(row));
        Ok(proof.map_err(NoReply::problem))
    }

    async fn still_holds(&self, call: &Call, held: StillHold) -> Answer<Vec<Option<NoReply>>> {
        let workspace = call.scope()?.workspace();
        held.check()?;
        let state = self.state();
        let proofs = held.proofs.iter();
        Ok(proofs
            .map(|proof| state.rows.ended(workspace, proof))
            .collect())
    }

    async fn start_from(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: StartFrom,
    ) -> Answer<Result<Started, Problem>> {
        let workspace = call.scope()?.workspace();
        if let Err(refused) = asked.check()? {
            return Ok(Err(refused));
        }
        let key = (workspace, asked.project, asked.key.clone());
        let known = self.state().started.get(&key).cloned();
        if let Some((before, started)) = known {
            let is_same = before == asked;
            return is_same
                .then_some(Ok(started))
                .ok_or_else(|| key_in_use(&asked.key));
        }
        Ok(self.change(transaction, |state| state.start(workspace, asked)))
    }

    async fn reply_addresses(
        &self,
        call: &Call,
        asked: AskReplyAddresses,
    ) -> Answer<Vec<Option<Address>>> {
        let workspace = call.scope()?.workspace();
        asked.check()?;
        let state = self.state();
        let (project, sender) = (asked.project, asked.sender);
        let of_one = |sent| state.rows.reply_address(workspace, project, sender, sent);
        Ok(asked.messages.into_iter().map(of_one).collect())
    }

    async fn answers(&self, call: &Call, asked: AskAnswers) -> Answer<Vec<Answers>> {
        let workspace = call.scope()?.workspace();
        asked.check()?;
        let state = self.state();
        let of_one = |about| state.rows.answers(workspace, asked.project, about);
        Ok(asked.about.into_iter().map(of_one).collect())
    }

    async fn coverage(&self, call: &Call, asked: AskCoverage) -> Answer<Vec<Coverage>> {
        let workspace = call.scope()?.workspace();
        asked.check()?;
        let state = self.state();
        let of_one = |sender| Coverage {
            sender,
            read: state.rows.coverage(workspace, asked.project, sender),
        };
        Ok(asked.senders.into_iter().map(of_one).collect())
    }

    async fn take_in(&self, call: &Call, asked: TakeIn) -> Answer<TakenIn> {
        let workspace = call.scope()?.workspace();
        asked.check()?;
        let mut state = self.state();
        let key = (workspace, asked.account, asked.key.clone());
        if state.taken.contains(&key) {
            return Ok(TakenIn::Taken);
        }
        let taken = state.take(workspace, &asked);
        if taken == TakenIn::Taken {
            state.taken.insert(key);
        }
        Ok(taken)
    }
}
