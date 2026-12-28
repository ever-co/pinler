// SPDX-License-Identifier: Apache-2.0
//! The conversations of the fake.

use std::collections::HashSet;

use ever_pinler_core::id::{ContactId, WorkspaceId};
use ever_pinler_core::record::RecordRef;
use ever_pinler_mail_api::{Address, MessageId};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::CountedIds;
use time::OffsetDateTime;

use crate::{
    AnswerClass, Answers, AnswersAbout, Conversation, ConversationId, ConversationKind,
    ConversationState, Direction, LastWord, Measured, NeverAgain, NoReply, NotMeasured, ReadSpan,
    ReplyProof, SenderId, SentMail, SentMessageId, Sorted, ThreadMessage, ThreadMessageId,
};

/// A conversation with its messages and the mails of ours it knows.
#[derive(Debug, Clone)]
pub(super) struct Row {
    pub workspace: WorkspaceId,
    pub conversation: Conversation,
    messages: Vec<ThreadMessage>,
    sent: Vec<SentMail>,
    /// The numbers of their mails.
    numbers: Vec<MessageId>,
    /// The messages they wrote as mails from their own address, whose server says that it is genuine.
    proven: Vec<ThreadMessageId>,
}

/// Where a conversation belongs.
#[derive(Debug, Clone)]
pub(super) struct Place {
    pub workspace: WorkspaceId,
    pub project: ProjectId,
    pub contact: ContactId,
    pub record: RecordRef,
}

#[derive(Debug, Clone)]
struct Sender {
    workspace: WorkspaceId,
    project: ProjectId,
    id: SenderId,
    read: Option<ReadSpan>,
}

#[derive(Debug, Clone)]
struct Person {
    workspace: WorkspaceId,
    project: ProjectId,
    id: ContactId,
    address: Address,
}

#[derive(Debug, Clone, Default)]
pub(super) struct Rows {
    all: Vec<Row>,
    senders: Vec<Sender>,
    people: Vec<Person>,
    /// Who was erased. Whoever a test never made known counts as known.
    erased: HashSet<(WorkspaceId, ContactId)>,
    /// How many ids were given out.
    given: u64,
}

impl Row {
    /// Puts a message at its place in time.
    pub(super) fn put(&mut self, message: ThreadMessage) {
        let conversation = &mut self.conversation;
        conversation.last_at = conversation.last_at.max(message.at);
        let is_word = message.direction == Direction::Theirs && message.automatic.is_none();
        if is_word {
            if conversation.state != ConversationState::Yours {
                conversation.waits_since = Some(message.at);
            }
            conversation.state = ConversationState::Yours;
        }
        self.messages.push(message);
        self.messages.sort_by_key(|one| (one.at, one.id));
        self.find_last_word();
    }

    /// We answered, so it is their turn.
    pub(super) fn answered(&mut self) {
        self.conversation.state = ConversationState::Theirs;
        self.conversation.waits_since = None;
    }

    fn find_last_word(&mut self) {
        let mut words = self.messages.iter().rev().filter(|one| is_a_word(one));
        self.conversation.last_word = words.next().map(|one| LastWord {
            message: one.id,
            at: one.at,
            sorted: one.sorted,
        });
    }

    pub(super) fn knows(&self, sent: SentMessageId) -> bool {
        self.sent.iter().any(|one| one.id == sent)
    }

    pub(super) fn note_sent(&mut self, sent: SentMail) {
        self.sent.push(sent);
    }

    pub(super) fn has_number(&self, number: &MessageId) -> bool {
        self.numbers.contains(number)
    }

    /// Notes what a mail of theirs says about itself.
    pub(super) fn note_theirs(
        &mut self,
        id: ThreadMessageId,
        number: Option<MessageId>,
        is_proven: bool,
    ) {
        self.numbers.extend(number);
        self.proven.extend(is_proven.then_some(id));
    }

    /// When we wrote last, for the order in which somebody goes on who names no mail.
    fn last_ours(&self) -> Option<OffsetDateTime> {
        self.sent.iter().map(|one| one.at).max()
    }

    /// The mail of ours that somebody answers who names none.
    pub(super) fn last_sent(&self) -> Option<SentMessageId> {
        let last = self.sent.iter().max_by_key(|one| one.at);
        last.map(|one| one.id)
    }

    pub(super) fn messages(&self) -> &[ThreadMessage] {
        &self.messages
    }

    fn has_word(&self, id: ThreadMessageId) -> bool {
        let mut words = self.messages.iter().filter(|one| is_a_word(one));
        words.any(|one| one.id == id)
    }
}

fn is_a_word(message: &ThreadMessage) -> bool {
    message.direction == Direction::Theirs && message.automatic.is_none()
}

fn says_never_again(message: &ThreadMessage) -> bool {
    let sorted = message.sorted.as_ref();
    sorted.is_some_and(Sorted::ends_the_right_to_reply)
}

fn is_about(about: &AnswersAbout, record: &RecordRef, sent: &SentMail) -> bool {
    match about {
        AnswersAbout::Record(wanted) => wanted == record,
        AnswersAbout::Group(group) => sent.group == Some(*group),
        AnswersAbout::Version(version) => sent.version.as_ref() == Some(version),
    }
}

/// The address the answers to a message go to.
fn signed(sent: SentMessageId) -> Address {
    let text = format!("hello+r{}@example.com", sent.uuid().simple());
    Address::parse(&text).expect("an address")
}

impl Rows {
    pub(super) const fn next(&mut self) -> uuid::Uuid {
        self.given += 1;
        CountedIds::nth(0x1B0_0000 + self.given)
    }

    pub(super) fn add_sender(
        &mut self,
        workspace: WorkspaceId,
        project: ProjectId,
        read: Option<ReadSpan>,
    ) -> SenderId {
        let id = SenderId(self.next());
        self.senders.push(Sender {
            workspace,
            project,
            id,
            read,
        });
        id
    }

    pub(super) fn add_person(
        &mut self,
        workspace: WorkspaceId,
        project: ProjectId,
        address: Address,
    ) -> ContactId {
        let id = ContactId(self.next());
        self.people.push(Person {
            workspace,
            project,
            id,
            address,
        });
        id
    }

    pub(super) fn erase_person(&mut self, workspace: WorkspaceId, contact: ContactId) {
        self.people
            .retain(|one| (one.workspace, one.id) != (workspace, contact));
        self.erased.insert((workspace, contact));
    }

    pub(super) fn is_erased(&self, workspace: WorkspaceId, contact: ContactId) -> bool {
        self.erased.contains(&(workspace, contact))
    }

    /// Whether this is an address the project knows this person by.
    pub(super) fn is_of(
        &self,
        workspace: WorkspaceId,
        project: ProjectId,
        contact: ContactId,
        address: &Address,
    ) -> bool {
        let whose = (workspace, project, contact);
        let mut own = self.people.iter();
        own.any(|one| (one.workspace, one.project, one.id) == whose && one.address == *address)
    }

    /// The projects whose answers are read.
    pub(super) fn served(&self, workspace: WorkspaceId) -> HashSet<ProjectId> {
        let own = self.senders.iter().filter(|one| one.workspace == workspace);
        let read = own.filter(|one| one.read.is_some());
        read.map(|one| one.project).collect()
    }

    /// The conversation of this record and this person, if there is one.
    pub(super) fn at(&mut self, place: &Place) -> Option<&mut Row> {
        self.all.iter_mut().find(|row| {
            let own = &row.conversation;
            row.workspace == place.workspace
                && own.project == place.project
                && own.contact == place.contact
                && own.record == place.record
        })
    }

    pub(super) fn begin(
        &mut self,
        place: Place,
        kind: ConversationKind,
        title: String,
        at: OffsetDateTime,
    ) -> &mut Row {
        let id = ConversationId(self.next());
        self.all.push(Row {
            workspace: place.workspace,
            conversation: Conversation {
                id,
                project: place.project,
                contact: place.contact,
                record: place.record,
                kind,
                title,
                state: ConversationState::Theirs,
                given_to: None,
                waits_since: None,
                away_until: None,
                last_at: at,
                last_word: None,
            },
            messages: Vec::new(),
            sent: Vec::new(),
            numbers: Vec::new(),
            proven: Vec::new(),
        });
        self.all.last_mut().expect("the one that was just added")
    }

    pub(super) fn row(
        &self,
        workspace: WorkspaceId,
        project: ProjectId,
        id: ConversationId,
    ) -> Option<&Row> {
        let mut rows = self.of(workspace, project);
        rows.find(|row| row.conversation.id == id)
    }

    pub(super) fn row_mut(
        &mut self,
        workspace: WorkspaceId,
        project: ProjectId,
        id: ConversationId,
    ) -> Option<&mut Row> {
        self.all.iter_mut().find(|row| {
            let own = (row.workspace, row.conversation.project, row.conversation.id);
            own == (workspace, project, id)
        })
    }

    pub(super) fn of(
        &self,
        workspace: WorkspaceId,
        project: ProjectId,
    ) -> impl Iterator<Item = &Row> {
        let own =
            move |row: &&Row| (row.workspace, row.conversation.project) == (workspace, project);
        self.all.iter().filter(own)
    }

    /// The right to answer in this conversation, after everything the person said in the project.
    pub(super) fn proof(&self, row: &Row) -> Result<ReplyProof, NoReply> {
        let own = &row.conversation;
        let theirs = self.of(row.workspace, own.project);
        let theirs = theirs.filter(|one| one.conversation.contact == own.contact);
        let theirs: Vec<&Row> = theirs.collect();
        let all = theirs.iter().flat_map(|one| &one.messages);
        let never = all.filter(|one| says_never_again(one)).map(|one| one.at);
        let never_again = never.max().map(|at| {
            let takes_back = |row: &&Row| {
                let mut later = row.messages.iter().filter(|one| one.at > at);
                later.any(|one| row.proven.contains(&one.id) && !says_never_again(one))
            };
            let wrote_since = theirs.iter().any(takes_back);
            NeverAgain { at, wrote_since }
        });
        ReplyProof::issue(own, never_again)
    }

    /// Why this proof holds no more.
    pub(super) fn ended(&self, workspace: WorkspaceId, proof: &ReplyProof) -> Option<NoReply> {
        let row = self.row(workspace, proof.project(), proof.conversation());
        let is_theirs = |row: &&Row| {
            row.conversation.contact == proof.contact() && row.has_word(proof.message())
        };
        let Some(row) = row.filter(is_theirs) else {
            return Some(NoReply::NoConversation);
        };
        self.proof(row).err()
    }

    /// Sorts an answer, as a rule, a model or a person does.
    pub(super) fn sort(&mut self, workspace: WorkspaceId, id: ThreadMessageId, sorted: Sorted) {
        for row in &mut self.all {
            let own = row
                .messages
                .iter_mut()
                .filter(|_| row.workspace == workspace);
            for message in own.filter(|one| one.id == id) {
                message.sorted = Some(sorted);
            }
            row.find_last_word();
            let last = row.conversation.last_word.as_ref();
            let is_last = last.is_some_and(|word| word.message == id);
            let ends = [AnswerClass::NotInterested, AnswerClass::NeverAgain];
            if is_last && sorted.sure && ends.contains(&sorted.class) {
                row.conversation.state = ConversationState::Done;
                row.conversation.waits_since = None;
            }
        }
    }

    pub(super) fn coverage(
        &self,
        workspace: WorkspaceId,
        project: ProjectId,
        id: SenderId,
    ) -> Option<ReadSpan> {
        let mut own = self.senders.iter();
        let sender =
            own.find(|one| (one.workspace, one.project, one.id) == (workspace, project, id));
        sender.and_then(|sender| sender.read)
    }

    /// Where the answers to this message go. A sender whose answers nobody reads keeps its own address.
    pub(super) fn reply_address(
        &self,
        workspace: WorkspaceId,
        project: ProjectId,
        sender: SenderId,
        sent: SentMessageId,
    ) -> Option<Address> {
        let read = self.coverage(workspace, project, sender);
        read.map(|_| signed(sent))
    }

    /// The conversation an answer belongs to: by the mail it names, by a signed address, by the address of its sender. The
    /// first two may lead to a project the answer was not read for.
    pub(super) fn of_answer(
        &mut self,
        workspace: WorkspaceId,
        numbers: &[MessageId],
        recipients: &[Address],
        from: Option<&Address>,
    ) -> Option<(&mut Row, Option<SentMessageId>)> {
        let served = self.served(workspace);
        let own = |row: &Row| row.workspace == workspace;
        let find = |is_it: &dyn Fn(&SentMail) -> bool| {
            let rows = self.all.iter().enumerate().filter(|(_, row)| own(row));
            let mut found = rows.filter_map(|(place, row)| {
                let sent = row.sent.iter().find(|sent| is_it(sent))?;
                Some((place, Some(sent.id)))
            });
            found.next()
        };
        let by_number = |number: &MessageId| find(&|sent| sent.number.as_ref() == Some(number));
        let is_signed = |sent: &SentMail| recipients.contains(&signed(sent.id));
        let by_address = || {
            let known = self.people.iter().filter(|one| one.workspace == workspace);
            // With two projects it would be a guess whose it is.
            let known = known.filter(|one| served.len() == 1 && served.contains(&one.project));
            let known = known.filter(|one| Some(&one.address) == from);
            let ids: HashSet<_> = known.map(|one| (one.project, one.id)).collect();
            let rows = self.all.iter().enumerate().filter(|(_, row)| {
                let theirs = (row.conversation.project, row.conversation.contact);
                let is_open = row.conversation.state != ConversationState::Done;
                own(row) && is_open && ids.contains(&theirs)
            });
            let newest = rows.max_by_key(|(_, row)| (row.last_ours(), row.conversation.last_at));
            newest.map(|(place, _)| (place, None))
        };
        let nearest = numbers.iter().find_map(by_number);
        let found = nearest.or_else(|| find(&is_signed)).or_else(by_address);
        let (place, sent) = found?;
        Some((&mut self.all[place], sent))
    }

    /// Whether a mail of ours that carries this number went out for one of these projects.
    pub(super) fn knows_number(
        &self,
        workspace: WorkspaceId,
        projects: &HashSet<ProjectId>,
        number: &MessageId,
    ) -> bool {
        let own = self.all.iter().filter(|row| row.workspace == workspace);
        let own = own.filter(|row| projects.contains(&row.conversation.project));
        own.flat_map(|row| &row.sent)
            .any(|sent| sent.number.as_ref() == Some(number))
    }

    /// Whether their mail with this number is in any conversation this project has with them.
    pub(super) fn has_theirs(
        &self,
        (workspace, project, contact): (WorkspaceId, ProjectId, ContactId),
        number: &MessageId,
    ) -> bool {
        let mut own = self.of(workspace, project);
        own.any(|row| row.conversation.contact == contact && row.has_number(number))
    }

    /// The people who answered something.
    pub(super) fn answers(
        &self,
        workspace: WorkspaceId,
        project: ProjectId,
        about: AnswersAbout,
    ) -> Answers {
        let mut senders = Vec::new();
        let mut words = Vec::new();
        for row in self.of(workspace, project) {
            let record = &row.conversation.record;
            let sent = row
                .sent
                .iter()
                .filter(|sent| is_about(&about, record, sent));
            let sent: Vec<&SentMail> = sent.collect();
            senders.extend(sent.iter().map(|one| one.sender));
            let answers = |word: &&ThreadMessage| {
                is_a_word(word) && sent.iter().any(|one| Some(one.id) == word.sent)
            };
            let own = row.messages.iter().filter(answers);
            words.extend(own.map(|word| (row.conversation.contact, word)));
        }
        words.sort_by_key(|(_, word)| (word.at, word.id));
        let mut seen = HashSet::new();
        words.retain(|(contact, _)| seen.insert(*contact));
        let mut counted = Answers {
            about,
            people: 0,
            classes: std::collections::BTreeMap::new(),
            not_sorted: 0,
            measured: self.measured(workspace, project, &senders),
        };
        for (_, word) in words {
            counted.people += 1;
            match word.sorted.filter(|sorted| sorted.sure) {
                Some(sorted) => *counted.classes.entry(sorted.class).or_default() += 1,
                None => counted.not_sorted += 1,
            }
        }
        counted
    }

    fn measured(
        &self,
        workspace: WorkspaceId,
        project: ProjectId,
        senders: &[SenderId],
    ) -> Measured {
        if senders.is_empty() {
            return Measured::Not(NotMeasured::NothingSent);
        }
        let read = senders
            .iter()
            .filter_map(|id| self.coverage(workspace, project, *id));
        let since = read.map(|span| span.since).min();
        since.map_or(Measured::Not(NotMeasured::NobodyReads), |at| {
            Measured::Since { at }
        })
    }
}
