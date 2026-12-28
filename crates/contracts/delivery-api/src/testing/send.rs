// SPDX-License-Identifier: Apache-2.0
//! `delivery.send@1` and `delivery.senders@1` of the fake, and what a test says around them.

use std::iter::successors;

use async_trait::async_trait;
use ever_pinler_approvals_api::{Fingerprint, PurposeKind};
use ever_pinler_connections_api::AccountId;
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract::{Answer, Call, Nothing};
use ever_pinler_core::id::{ContactId, WorkspaceId};
use ever_pinler_core::name::{DeclName, ModuleId, RecordKind};
use ever_pinler_core::problem::{MissingSetup, Problem};
use ever_pinler_core::record::RecordRef;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_mail_api::Address;
use ever_pinler_people_api::Basis;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_templates_api::{GoesTo, VersionId};
use ever_pinler_test_utils::CountedIds;
use time::{Duration, OffsetDateTime, UtcOffset};

use super::fake::{FakeDelivery, State};
use super::letters::test_mark;
use super::list::{Audiences, Cause, Noted};
use super::post::{Kept, OwnSender, Paused, ServiceDoes, TakenMail};
use crate::{
    Addressee, AskComing, AskGoodHours, AskMay, AskReady, Block, BlockReason, Changed, ComingDay,
    DAYS_OF_REACTIONS, DeliverySend, DeliverySenders, EntryReason, FindMessages, FoundMail,
    FoundMessage, GoodHours, Lacking, Level, ListSenders, MAX_DAYS_AHEAD, MarketingProof, MayWrite,
    Measures, MessageStanding, MessageState, MessagesOf, NotSent, NoteReport, PauseMessages,
    PauseReason, Purpose, QueueMessages, Queued, ReadFor, ReadMessages, Readiness, Sender,
    SenderFace, SenderId, SenderState, SentMail, SentMessageId, StillWanted, StopMessages, To,
    WaitReason, WhichMail, letter_pace, sender_not_found,
};

/// How many mails of a kind but letters the fake sends a day at most.
const MOST_A_DAY: u32 = 10_000;

impl FakeDelivery {
    /// Makes a sender of a project that has everything, its first one the default.
    pub fn add_sender(&self, workspace: WorkspaceId, project: ProjectId, name: &str) -> Sender {
        let mut state = self.state();
        let senders = &mut state.post.senders;
        let count = u64::try_from(senders.len()).unwrap_or(u64::MAX);
        let id = SenderId(CountedIds::nth(0x5E0D_0000 + count));
        let is_first = !senders.iter().any(|own| own.project == project);
        let address = Address::parse(&format!("news{count}@acme.example.com"));
        let face = SenderFace {
            name: name.to_owned(),
            address: address.expect("an address"),
            reply_to: None,
            company: Some("Acme Example Ltd".to_owned()),
            postal_address: Some("1 Harbour Way, Exampletown".to_owned()),
            privacy_page: None,
        };
        let sender = Sender {
            id,
            mark: mark_of(&face),
            face,
            account: Some(AccountId(CountedIds::nth(0xACC_0000 + count))),
            state: SenderState::Open,
            is_default: is_first,
            time_zone: "Europe/Lisbon".to_owned(),
            measures: Measures {
                reports: true,
                clicks: true,
            },
        };
        senders.push(OwnSender {
            workspace,
            project,
            sender: sender.clone(),
            paused: None,
            reactions: Vec::new(),
        });
        sender
    }

    /// Changes what people see of a sender, which gives it another mark.
    pub fn change_sender(&self, id: SenderId, change: impl FnOnce(&mut SenderFace)) {
        self.with_sender(id, |own| {
            change(&mut own.sender.face);
            own.sender.mark = mark_of(&own.sender.face);
        });
    }

    /// Says how far a sender is, and why it is paused.
    pub fn set_sender(&self, id: SenderId, state: SenderState, paused: Option<PauseReason>) {
        self.with_sender(id, |own| {
            own.sender.state = state;
            own.paused = paused;
        });
    }

    /// Says in which time zone a sender counts, and what it measures.
    pub fn count_in(&self, id: SenderId, time_zone: &str, measures: Measures) {
        self.with_sender(id, |own| {
            time_zone.clone_into(&mut own.sender.time_zone);
            own.sender.measures = measures;
        });
    }

    /// Lets so many people click or answer at this time. The fake counts the hours in UTC, whatever the time zone of the
    /// sender is.
    pub fn react(&self, id: SenderId, at: OffsetDateTime, count: u32) {
        self.with_sender(id, |own| own.reactions.push((at, count)));
    }

    fn with_sender(&self, id: SenderId, change: impl FnOnce(&mut OwnSender)) {
        let mut state = self.state();
        let mut senders = state.post.senders.iter_mut();
        change(senders.find(|own| own.sender.id == id).expect("a sender"));
    }

    /// Says that the owner of a proof stands by it. Nobody does for one that was not named here.
    pub fn stand_by(&self, purpose: &Purpose) {
        self.state().post.proofs.push(purpose.clone());
    }

    /// Says that no owner stands by a proof of this person any more.
    pub fn end_proofs(&self, contact: ContactId) {
        let is_theirs = |one: &Purpose| {
            let is_for = one.proof_is_for();
            is_for.is_some_and(|proof| proof.contact == contact)
        };
        self.state().post.proofs.retain(|one| !is_theirs(one));
    }

    /// Says whether the country of a person asks for consent first.
    pub fn ask_consent_first(&self, contact: ContactId, asks: bool) {
        let mut state = self.state();
        state.post.consent_first.remove(&contact);
        if asks {
            state.post.consent_first.insert(contact);
        }
    }

    /// Says whether only a host of source code gave the address of a person.
    pub fn came_from_a_host(&self, contact: ContactId, did: bool) {
        let mut state = self.state();
        state.post.from_a_host.remove(&contact);
        if did {
            state.post.from_a_host.insert(contact);
        }
    }

    /// Says at which address a person with an account confirmed that they read mail.
    pub fn confirm_address(&self, actor: Actor, address: &str) {
        let address = Address::parse(address).expect("an address");
        self.state().post.accounts.insert(actor, address);
    }

    /// Says what an owner of messages answers, or that it does not answer.
    pub fn owner_says(&self, name: DeclName, answer: Option<StillWanted>) {
        self.state().post.owners.insert(name, answer);
    }

    /// Says what the mail service does with the next mail. After that it takes them again.
    pub fn service_does(&self, does: ServiceDoes) {
        self.state().post.service.push_back(does);
    }

    /// Lets this many messages wait in one workspace.
    pub fn let_wait(&self, most: usize) {
        self.state().post.most_waiting = most;
    }

    /// Sends what may go at this time.
    pub fn work(&self, now: OffsetDateTime) {
        let mut state = self.state();
        state.post.now = now;
        state.work();
    }

    /// Every mail the service took, in the order it got them.
    #[must_use]
    pub fn taken(&self) -> Vec<TakenMail> {
        self.state().post.taken.clone()
    }
}

/// The mark of a sender for a test. The module makes it with the library `approval-mark`.
fn mark_of(face: &SenderFace) -> Fingerprint {
    test_mark(&serde_json::to_string(face).expect("JSON"))
}

/// The record of a message, as the cause of an entry on the list.
fn record_of(kept: &Kept) -> RecordRef {
    let (module, kind) = (
        ModuleId::from_static("delivery"),
        RecordKind::from_static("message"),
    );
    RecordRef::new(module, kind, kept.id.0)
}

/// The record of the version a message was made from.
fn version_of(version: VersionId) -> RecordRef {
    let (module, kind) = (
        ModuleId::from_static("templates"),
        RecordKind::from_static("version"),
    );
    RecordRef::new(module, kind, version.0)
}

/// What the inbox gets of a mail that went out.
fn found_message(kept: &Kept) -> Option<FoundMessage> {
    let message = &kept.message;
    let parts = message.message.parts();
    let text = message.message.text(|_, link| match &link.goes_to {
        GoesTo::Page { address, .. } => address.clone(),
        GoesTo::LetsIn { .. } | GoesTo::WayOut => "(their own link)".to_owned(),
    });
    Some(FoundMessage {
        project: message.project,
        contact: kept.to(),
        record: message.record.clone(),
        conversation: message.conversation,
        purpose: message.purpose.kind(),
        subject: parts.subject.clone(),
        text: Some(text),
        mail: SentMail {
            id: kept.id,
            number: kept.number.clone(),
            sender: message.sender,
            group: message.group,
            version: parts.version.map(version_of),
            at: kept.left_at?,
        },
    })
}

impl State {
    fn queue(
        &mut self,
        workspace: WorkspaceId,
        asked: QueueMessages,
    ) -> Result<Vec<Queued>, Problem> {
        let mut queued = Vec::new();
        for message in asked.messages {
            let address = match &message.to {
                To::Contact(contact) => {
                    let known = self.list.known(workspace, message.project, *contact);
                    known.and_then(|known| known.address())
                }
                To::WhoActs(actor) => self.post.accounts.get(actor).cloned(),
            };
            queued.push(self.post.queue(workspace, message, address)?);
        }
        self.block_what_waits();
        let standing = |id: SentMessageId| {
            let mut kept = self.post.kept.iter();
            kept.find(|one| one.id == id).map(Kept::standing)
        };
        let answers = queued.into_iter().map(|(id, is_new)| Queued {
            was_there: !is_new,
            standing: standing(id).expect("the message that was queued"),
        });
        Ok(answers.collect())
    }

    fn may(&self, workspace: WorkspaceId, asked: &AskMay, contact: ContactId) -> MayWrite {
        let who = Addressee::Contact(contact);
        let audiences = if asked.purpose == PurposeKind::Outreach {
            Audiences::Every
        } else {
            asked.audience.into()
        };
        let standing = self.standing(workspace, asked.project, audiences, who);
        let mut blocks = standing.blocks;
        blocks.retain(|block| block.reason.blocks(asked.purpose));
        let proof = self.post.proofs.iter().find(|proof| {
            let is_for = proof.proof_is_for();
            let is_theirs = is_for
                .is_some_and(|proof| (proof.project, proof.contact) == (asked.project, contact));
            let is_there = match proof {
                Purpose::Marketing {
                    proof: MarketingProof::Consent(proof),
                    ..
                } => asked.audience == Some(proof.audience()),
                _ => true,
            };
            proof.kind() == asked.purpose && is_theirs && is_there
        });
        for (is_so, reason) in [
            (proof.is_none(), BlockReason::NoProof),
            (
                self.post.from_a_host.contains(&contact),
                BlockReason::SourceForbids,
            ),
            (
                self.post.consent_first.contains(&contact),
                BlockReason::Country,
            ),
        ] {
            if is_so && reason.blocks(asked.purpose) {
                blocks.push(Block::plain(Level::Project, reason));
            }
        }
        match proof {
            Some(Purpose::Marketing {
                proof: MarketingProof::Consent(proof),
                ..
            }) if blocks.is_empty() => MayWrite::Subscribed(proof.clone()),
            Some(Purpose::Outreach { proof, .. }) if blocks.is_empty() => {
                if proof.basis() == Basis::Customer {
                    MayWrite::Customer(proof.clone())
                } else {
                    MayWrite::OneLetter(proof.clone())
                }
            }
            _ => MayWrite::DoNotWrite(blocks),
        }
    }

    fn stop(&mut self, workspace: WorkspaceId, asked: &StopMessages) -> Changed {
        let now = self.post.now;
        let mut messages = 0;
        for one in self.post.named(workspace, asked.project, &asked.which) {
            one.ends(NotSent::Stopped, now);
            messages += 1;
        }
        Changed { messages }
    }

    /// Pauses what is named, or lets it go on.
    fn pause(&mut self, workspace: WorkspaceId, asked: &PauseMessages, is_paused: bool) -> Changed {
        let things: Vec<Paused> = match &asked.which {
            MessagesOf::Group(group) => vec![Paused::Group(*group)],
            MessagesOf::Records(records) => records.iter().cloned().map(Paused::Record).collect(),
            MessagesOf::Contact(_) => Vec::new(),
        };
        for thing in things {
            if let (Paused::Group(group), false) = (&thing, is_paused) {
                self.post.let_group_go(*group);
            }
            let place = (workspace, asked.project, thing);
            if is_paused {
                self.post.paused.insert(place);
            } else {
                self.post.paused.remove(&place);
            }
        }
        let mut messages = 0;
        for one in self.post.named(workspace, asked.project, &asked.which) {
            let was_held = one.state == MessageState::Held;
            if is_paused {
                one.waits(WaitReason::PausedWithItsRecord, None);
            } else if was_held {
                (one.state, one.why) = (MessageState::Waiting, None);
            }
            messages += u64::from(was_held != is_paused);
        }
        Changed { messages }
    }

    fn found(&self, workspace: WorkspaceId, which: &WhichMail) -> FoundMail {
        let own = self.post.kept.iter();
        let mut own = own.filter(|one| one.workspace == workspace);
        let is_it = |one: &&Kept| match which {
            WhichMail::Number(number) => one.number.as_ref() == Some(number),
            WhichMail::Message(id) => one.id == *id,
        };
        if let Some(found) = own.clone().find(is_it).and_then(found_message) {
            return FoundMail::Ours(Box::new(found));
        }
        let is_a_number = matches!(which, WhichMail::Number(_));
        if is_a_number && own.any(|one| one.later.is_some()) {
            return FoundMail::NotKnownYet;
        }
        FoundMail::NotOurs
    }

    fn note_report(
        &mut self,
        workspace: WorkspaceId,
        report: &NoteReport,
    ) -> Result<Nothing, Problem> {
        let now = self.post.now;
        let one = self.post.kept.iter_mut().find(|one| {
            let is_it = one.workspace == workspace && one.number.as_ref() == Some(&report.number);
            is_it && one.address.as_ref() == Some(&report.address) && one.left_at.is_some()
        });
        let Some(one) = one else {
            return Ok(Nothing {});
        };
        if one.is_dead {
            return Ok(Nothing {});
        }
        (one.state, one.why, one.since) = (MessageState::Bounced, None, now);
        one.is_dead = report.for_good;
        let (project, cause, group) = (one.message.project, record_of(one), one.message.group);
        if let Some(group) = group {
            self.post.look_at_group(group);
        }
        if report.for_good {
            let noted = Noted {
                who: ReadFor::Address(report.address.clone()),
                level: Level::Workspace,
                reason: EntryReason::HardBounce,
                cause: Cause {
                    project,
                    at: Some(report.at),
                    because: Some(cause),
                },
            };
            self.list.note(workspace, noted)?;
            self.block_what_waits();
        }
        Ok(Nothing {})
    }

    fn ready(&self, workspace: WorkspaceId, asked: AskReady) -> Result<Readiness, Problem> {
        let own = self.post.sender(workspace, asked.project, asked.sender);
        let own = own.ok_or_else(sender_not_found)?;
        let is_paused = own.paused.is_some_and(|pause| pause.stops(asked.purpose));
        let is_marketing = asked.purpose == PurposeKind::Marketing;
        let has_no_street = own.sender.face.postal_address.is_none();
        let found = [
            (own.sender.state == SenderState::Testing, "domain"),
            (own.sender.account.is_none(), "mail-service"),
            (is_marketing && has_no_street, "postal-address"),
            (is_paused, "pause"),
        ];
        let lacks = found.into_iter().filter(|(is_so, _)| *is_so);
        let day = self.post.now.date();
        let sent = self.post.kept.iter().filter(|one| {
            let is_its = (one.workspace, one.message.sender) == (workspace, asked.sender);
            let is_same = one.message.purpose.kind() == asked.purpose;
            is_its && is_same && one.left_at.is_some_and(|at| at.date() == day)
        });
        let is_letter = asked.purpose == PurposeKind::Outreach;
        Ok(Readiness {
            state: own.sender.state,
            lacks: lacks.map(|(_, missing)| lacking(missing)).collect(),
            sent_today: u32::try_from(sent.count()).unwrap_or(u32::MAX),
            most_a_day: if is_letter {
                letter_pace().letters_a_day
            } else {
                MOST_A_DAY
            },
        })
    }

    /// What went today and what waits takes the first places. A made-up sender does not warm up, so each day is like today.
    fn coming(&self, workspace: WorkspaceId, asked: AskComing) -> Result<Vec<ComingDay>, Problem> {
        let AskComing {
            project,
            sender,
            purpose,
            days,
        } = asked;
        let ready = self.ready(
            workspace,
            AskReady {
                project,
                sender,
                purpose,
            },
        )?;
        if !ready.is_ready() {
            return Ok(Vec::new());
        }
        let waiting = self.post.kept.iter().filter(|one| {
            let is_its = (one.workspace, one.message.sender) == (workspace, sender);
            let is_same = one.message.purpose.kind() == purpose;
            is_its && is_same && one.state == MessageState::Waiting
        });
        let mut waiting = u32::try_from(waiting.count()).unwrap_or(u32::MAX);
        let mut free = ready.most_a_day.saturating_sub(ready.sent_today);
        let days = days.clamp(1, MAX_DAYS_AHEAD).into();
        let dates = successors(Some(self.post.now.date()), |day| day.next_day());
        let coming = dates.take(days).map(|on| {
            let taken = waiting.min(free);
            waiting -= taken;
            let places = free - taken;
            free = ready.most_a_day;
            ComingDay { on, places }
        });
        Ok(coming.collect())
    }
}

impl State {
    fn good_hours(
        &self,
        workspace: WorkspaceId,
        asked: AskGoodHours,
    ) -> Result<GoodHours, Problem> {
        let own = self.post.sender(workspace, asked.project, asked.sender);
        let own = own.ok_or_else(sender_not_found)?;
        let since = self.post.now - Duration::days(DAYS_OF_REACTIONS);
        let counted = own.reactions.iter().filter(|(at, _)| *at >= since);
        Ok(GoodHours::among(counted.map(|(at, count)| {
            let at = at.to_offset(UtcOffset::UTC);
            (at.weekday().number_from_monday(), at.hour(), *count)
        })))
    }
}

fn lacking(missing: &str) -> Lacking {
    Lacking {
        sentence: format!("The {missing} of this sender is missing."),
        setup: MissingSetup {
            missing: missing.to_owned(),
            add_at: "/delivery/senders".to_owned(),
            works_without: "You can write, plan and check everything.".to_owned(),
        },
    }
}

#[async_trait]
impl DeliverySend for FakeDelivery {
    async fn queue(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: QueueMessages,
    ) -> Answer<Result<Vec<Queued>, Problem>> {
        let workspace = call.scope()?.workspace();
        if let Err(refused) = asked.check()? {
            return Ok(Err(refused));
        }
        Ok(self.change(transaction, |state| state.queue(workspace, asked)))
    }

    async fn may(&self, call: &Call, asked: AskMay) -> Answer<Vec<MayWrite>> {
        let workspace = call.scope()?.workspace();
        asked.check()?;
        let state = self.state();
        let contacts = asked.contacts.iter();
        Ok(contacts
            .map(|contact| state.may(workspace, &asked, *contact))
            .collect())
    }

    async fn read(&self, call: &Call, asked: ReadMessages) -> Answer<Vec<MessageStanding>> {
        let workspace = call.scope()?.workspace();
        asked.check()?;
        let state = self.state();
        let find = |id: &SentMessageId| {
            let mut kept = state.post.kept.iter();
            let one = kept.find(|one| one.id == *id && one.workspace == workspace)?;
            (one.message.project == asked.project).then(|| one.standing())
        };
        Ok(asked.messages.iter().filter_map(find).collect())
    }

    async fn stop(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: StopMessages,
    ) -> Answer<Changed> {
        let workspace = call.scope()?.workspace();
        asked.check()?;
        Ok(self.always(transaction, |state| state.stop(workspace, &asked)))
    }

    async fn hold(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: PauseMessages,
    ) -> Answer<Changed> {
        let workspace = call.scope()?.workspace();
        asked.check()?;
        Ok(self.always(transaction, |state| state.pause(workspace, &asked, true)))
    }

    async fn release(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: PauseMessages,
    ) -> Answer<Changed> {
        let workspace = call.scope()?.workspace();
        asked.check()?;
        Ok(self.always(transaction, |state| state.pause(workspace, &asked, false)))
    }

    async fn find(&self, call: &Call, asked: FindMessages) -> Answer<Vec<FoundMail>> {
        let workspace = call.scope()?.workspace();
        asked.check()?;
        let state = self.state();
        let mails = asked.mails.iter();
        Ok(mails.map(|which| state.found(workspace, which)).collect())
    }

    async fn note_report(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        report: NoteReport,
    ) -> Answer<Nothing> {
        let workspace = call.scope()?.workspace();
        let noted = self.change(transaction, |state| state.note_report(workspace, &report));
        Ok(noted.unwrap_or(Nothing {}))
    }
}

#[async_trait]
impl DeliverySenders for FakeDelivery {
    async fn list(&self, call: &Call, asked: ListSenders) -> Answer<Vec<Sender>> {
        let workspace = call.scope()?.workspace();
        let state = self.state();
        let own = state.post.senders.iter();
        let own = own.filter(|one| (one.workspace, one.project) == (workspace, asked.project));
        let mut senders: Vec<Sender> = own.map(|one| one.sender.clone()).collect();
        senders.sort_by(|a, b| (!a.is_default, &a.face.name).cmp(&(!b.is_default, &b.face.name)));
        Ok(senders)
    }

    async fn ready(&self, call: &Call, asked: AskReady) -> Answer<Result<Readiness, Problem>> {
        let workspace = call.scope()?.workspace();
        Ok(self.state().ready(workspace, asked))
    }

    async fn coming(
        &self,
        call: &Call,
        asked: AskComing,
    ) -> Answer<Result<Vec<ComingDay>, Problem>> {
        let workspace = call.scope()?.workspace();
        Ok(self.state().coming(workspace, asked))
    }

    async fn good_hours(
        &self,
        call: &Call,
        asked: AskGoodHours,
    ) -> Answer<Result<GoodHours, Problem>> {
        let workspace = call.scope()?.workspace();
        Ok(self.state().good_hours(workspace, asked))
    }
}
