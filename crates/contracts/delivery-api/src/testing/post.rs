// SPDX-License-Identifier: Apache-2.0
//! The messages of the fake: what is queued, what paused, what went out.

use std::collections::{HashMap, HashSet, VecDeque};

use ever_pinler_approvals_api::PurposeKind;
use ever_pinler_core::actor::Actor;
use ever_pinler_core::id::{ContactId, WorkspaceId};
use ever_pinler_core::name::DeclName;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::record::RecordRef;
use ever_pinler_mail_api::{Address, MessageId};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{CountedIds, TEST_NOW};
use time::OffsetDateTime;

use crate::{
    GroupId, MAX_WAITING, MessageStanding, MessageState, MessagesOf, NewMessage, NotSent,
    PauseReason, Purpose, Sender, SenderId, SentMessageId, StillWanted, To, WaitReason, Why,
    footer_missing, holds_the_group, key_in_use, reminded_already, sender_not_found,
    too_many_waiting,
};

/// What the mail service does with the next mail.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ServiceDoes {
    /// It takes it.
    #[default]
    Takes,
    /// It refuses it.
    Refuses,
    /// It takes it, and its answer is lost.
    LosesTheAnswer,
    /// It takes it, and whoever handed it over dies before they noted anything.
    OutlivesTheSender,
    /// It takes it under a number of its own, and says so only when it is asked once more, the next time something is sent.
    AnswersLater,
}

/// A mail as the mail service got it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TakenMail {
    /// The message.
    pub id: SentMessageId,
    /// Its key.
    pub key: String,
    /// Its number.
    pub number: MessageId,
    /// Who gets it.
    pub to: Address,
}

/// A sender with what stands around it.
#[derive(Debug, Clone)]
pub(super) struct OwnSender {
    pub workspace: WorkspaceId,
    pub project: ProjectId,
    pub sender: Sender,
    pub paused: Option<PauseReason>,
    /// When people clicked or answered, and how many did.
    pub reactions: Vec<(OffsetDateTime, u32)>,
}

/// What a pause is about.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) enum Paused {
    Group(GroupId),
    Record(RecordRef),
}

#[derive(Debug, Clone)]
pub(super) struct Kept {
    pub id: SentMessageId,
    pub workspace: WorkspaceId,
    pub message: NewMessage,
    pub address: Option<Address>,
    /// Nothing while the service has it under a number it did not say yet.
    pub number: Option<MessageId>,
    /// The number the service will say.
    pub later: Option<MessageId>,
    pub state: MessageState,
    pub why: Option<Why>,
    pub until: Option<OffsetDateTime>,
    pub since: OffsetDateTime,
    pub left_at: Option<OffsetDateTime>,
    /// Whether the address took it as gone for good, when it came back.
    pub is_dead: bool,
}

/// How many messages of a group were tried and how many of them failed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Tally {
    tried: u32,
    failed: u32,
}

#[derive(Debug, Clone)]
pub(super) struct Post {
    pub now: OffsetDateTime,
    pub kept: Vec<Kept>,
    pub senders: Vec<OwnSender>,
    /// The confirmed addresses of people with an account.
    pub accounts: HashMap<Actor, Address>,
    /// Purposes whose proof its owner stands by.
    pub proofs: Vec<Purpose>,
    /// People whose country asks for consent first.
    pub consent_first: HashSet<ContactId>,
    /// People whose address only a host of source code gave.
    pub from_a_host: HashSet<ContactId>,
    pub owners: HashMap<DeclName, Option<StillWanted>>,
    pub service: VecDeque<ServiceDoes>,
    pub taken: Vec<TakenMail>,
    pub paused: HashSet<(WorkspaceId, ProjectId, Paused)>,
    /// What had happened in a group when a person let it go on.
    looked_at: HashMap<GroupId, Tally>,
    pub held_groups: HashSet<GroupId>,
    pub most_waiting: usize,
}

impl Default for Post {
    fn default() -> Self {
        Self {
            now: TEST_NOW,
            kept: Vec::new(),
            senders: Vec::new(),
            accounts: HashMap::new(),
            proofs: Vec::new(),
            consent_first: HashSet::new(),
            from_a_host: HashSet::new(),
            owners: HashMap::new(),
            service: VecDeque::new(),
            taken: Vec::new(),
            paused: HashSet::new(),
            looked_at: HashMap::new(),
            held_groups: HashSet::new(),
            most_waiting: usize::try_from(MAX_WAITING).unwrap_or(usize::MAX),
        }
    }
}

impl Kept {
    /// Whether another message of its group may go to the same address: nothing of this one arrived, and another try can.
    const fn lets_another_try(&self) -> bool {
        match self.state {
            MessageState::Failed | MessageState::Stopped | MessageState::Blocked => true,
            MessageState::Bounced => !self.is_dead,
            _ => false,
        }
    }

    pub(super) const fn to(&self) -> Option<ContactId> {
        match self.message.to {
            To::Contact(contact) => Some(contact),
            To::WhoActs(_) => None,
        }
    }

    pub(super) fn waits(&mut self, reason: WaitReason, until: Option<OffsetDateTime>) {
        let state = if reason == WaitReason::NotYet {
            MessageState::Waiting
        } else {
            MessageState::Held
        };
        (self.state, self.until) = (state, until);
        self.why = Some(Why::Waits(reason));
    }

    /// On its way, or there.
    pub(super) const fn gets_to(&mut self, state: MessageState, now: OffsetDateTime) {
        self.state = state;
        self.why = None;
        self.until = None;
        self.since = now;
    }

    pub(super) const fn ends(&mut self, end: NotSent, now: OffsetDateTime) {
        self.state = end.state();
        self.why = Some(Why::NotSent(end));
        self.until = None;
        self.since = now;
    }

    pub(super) fn standing(&self) -> MessageStanding {
        let words = self.why.map(|why| match why {
            Why::Waits(reason) => reason.words(),
            Why::NotSent(end) => end.words(),
        });
        MessageStanding {
            id: self.id,
            state: self.state,
            why: self.why,
            sentence: words.map(filled_in),
            until: self.until,
            since: self.since,
            number: self.number.clone(),
            version: self.message.message.parts().version,
        }
    }
}

/// The words with something in each of their places.
fn filled_in(words: &str) -> String {
    let mut sentence = String::new();
    for (index, piece) in words.split(['{', '}']).enumerate() {
        sentence.push_str(if index % 2 == 1 { "something" } else { piece });
    }
    sentence
}

impl Post {
    pub(super) fn sender(
        &self,
        workspace: WorkspaceId,
        project: ProjectId,
        id: SenderId,
    ) -> Option<&OwnSender> {
        let mut senders = self.senders.iter();
        senders.find(|own| (own.workspace, own.project, own.sender.id) == (workspace, project, id))
    }

    /// Queues a message, or answers the one that is there. The second value is true for a new one.
    pub(super) fn queue(
        &mut self,
        workspace: WorkspaceId,
        message: NewMessage,
        address: Option<Address>,
    ) -> Result<(SentMessageId, bool), Problem> {
        let mut own = self.kept.iter().filter(|one| one.workspace == workspace);
        if let Some(before) = own.find(|one| one.message.key == message.key) {
            if before.message.says_the_same_as(&message) {
                return Ok((before.id, false));
            }
            return Err(key_in_use());
        }
        let sender = self.sender(workspace, message.project, message.sender);
        let sender = &sender.ok_or_else(sender_not_found)?.sender;
        message.is_approved(&sender.mark)?;
        let is_marketing = message.purpose.kind() == PurposeKind::Marketing;
        if is_marketing && sender.face.postal_address.is_none() {
            return Err(footer_missing());
        }
        if let Some(first) = self.first_in_group(workspace, &message, address.as_ref()) {
            return Ok((first, false));
        }
        self.may_remind(workspace, &message)?;
        let waiting = self
            .kept
            .iter()
            .filter(|one| one.workspace == workspace && one.state.has_not_left());
        if waiting.count() >= self.most_waiting {
            return Err(too_many_waiting());
        }
        let count = u64::try_from(self.kept.len()).unwrap_or(u64::MAX);
        let id = SentMessageId(CountedIds::nth(0x5E4_0000 + count));
        let number = MessageId::new(&id.to_string(), "mail.example.com").expect("a number");
        self.kept.push(Kept {
            id,
            workspace,
            message,
            address,
            number: Some(number),
            later: None,
            state: MessageState::Waiting,
            why: None,
            until: None,
            since: self.now,
            left_at: None,
            is_dead: false,
        });
        Ok((id, true))
    }

    fn first_in_group(
        &self,
        workspace: WorkspaceId,
        message: &NewMessage,
        address: Option<&Address>,
    ) -> Option<SentMessageId> {
        let (group, address) = (message.group?, address?);
        let first = self.kept.iter().find(|one| {
            let is_same = one.workspace == workspace && one.message.group == Some(group);
            is_same && one.address.as_ref() == Some(address) && !one.lets_another_try()
        })?;
        Some(first.id)
    }

    /// A letter about a record to a person gets one reminder, whether the second one calls itself so or not.
    fn may_remind(&self, workspace: WorkspaceId, message: &NewMessage) -> Result<(), Problem> {
        if message.purpose.kind() != PurposeKind::Outreach {
            return Ok(());
        }
        let first = self.first_letter(message);
        let is_same = |one: &&Kept| {
            let is_theirs = one.workspace == workspace && one.message.to == message.to;
            let is_letter = one.message.purpose.kind() == PurposeKind::Outreach;
            let is_about = self.first_letter(&one.message) == first;
            is_theirs && is_letter && is_about && !one.lets_another_try()
        };
        if self.kept.iter().filter(is_same).count() >= 2 {
            return Err(reminded_already());
        }
        Ok(())
    }

    /// The record of the letter this one reminds of, or its own.
    fn first_letter<'a>(&'a self, message: &'a NewMessage) -> &'a RecordRef {
        let first = message.reminds_of.and_then(|id| {
            let mut kept = self.kept.iter();
            kept.find(|one| one.id == id)
        });
        first.map_or(&message.record, |one| &one.message.record)
    }

    /// The messages of a project somebody names.
    pub(super) fn named(
        &mut self,
        workspace: WorkspaceId,
        project: ProjectId,
        which: &MessagesOf,
    ) -> impl Iterator<Item = &mut Kept> {
        self.kept.iter_mut().filter(move |one| {
            let is_here = (one.workspace, one.message.project) == (workspace, project);
            let is_named = match which {
                MessagesOf::Group(group) => one.message.group == Some(*group),
                MessagesOf::Records(records) => records.contains(&one.message.record),
                MessagesOf::Contact(contact) => one.to() == Some(*contact),
            };
            is_here && is_named && one.state.has_not_left()
        })
    }

    pub(super) fn is_paused(&self, one: &Kept) -> bool {
        let place = |what| (one.workspace, one.message.project, what);
        let group = one.message.group.map(Paused::Group);
        let record = Paused::Record(one.message.record.clone());
        self.paused.contains(&place(record))
            || group.is_some_and(|group| self.paused.contains(&place(group)))
    }

    /// Holds a group in which too much failed since a person last looked at it.
    pub(super) fn look_at_group(&mut self, group: GroupId) {
        let now = self.tally(group);
        let before = self.looked_at.get(&group).copied().unwrap_or_default();
        let since = |now: u32, before: u32| now.saturating_sub(before);
        if holds_the_group(
            since(now.tried, before.tried),
            since(now.failed, before.failed),
        ) {
            self.held_groups.insert(group);
        }
    }

    /// A person looked at the group and lets it go on.
    pub(super) fn let_group_go(&mut self, group: GroupId) {
        if self.held_groups.remove(&group) {
            let tally = self.tally(group);
            self.looked_at.insert(group, tally);
        }
    }

    fn tally(&self, group: GroupId) -> Tally {
        let own = self
            .kept
            .iter()
            .filter(|one| one.message.group == Some(group));
        let mut tally = Tally::default();
        for one in own {
            let has_failed = matches!(one.state, MessageState::Failed | MessageState::Bounced);
            tally.tried += u32::from(has_failed || one.left_at.is_some());
            tally.failed += u32::from(has_failed);
        }
        tally
    }
}
