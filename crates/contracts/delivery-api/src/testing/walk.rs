// SPDX-License-Identifier: Apache-2.0
//! The seven steps, as the fake walks them.

use ever_pinler_approvals_api::PurposeKind;
use ever_pinler_mail_api::{Address, MessageId};
use ever_pinler_people_api::{AllowsMail, address_rules::is_read_there};
use time::{Duration, OffsetDateTime};

use super::fake::State;
use super::list::Audiences;
use super::post::{Kept, ServiceDoes, TakenMail};
use crate::{
    Addressee, AfterLostAnswer, AskWanted, BlockReason, MarketingProof, MessageState, NotSent,
    OwnedMessage, PauseReason, ProofIsFor, Purpose, STEPS, SenderState, Step, StillWanted, To,
    WaitReason, each_wanted, letter_pace,
};

/// What a step says.
enum Says {
    Yes,
    Blocked(BlockReason),
    Waits(WaitReason, Option<OffsetDateTime>),
}

impl State {
    /// Works off everything that may go now, in the order it was queued.
    pub(super) fn work(&mut self) {
        for index in 0..self.post.kept.len() {
            if self.post.kept[index].state == MessageState::Sending {
                self.asks_once_more(index);
            }
        }
        for index in 0..self.post.kept.len() {
            if self.post.kept[index].state.has_not_left() {
                self.walk(index);
            }
        }
    }

    fn walk(&mut self, index: usize) {
        let now = self.post.now;
        let kept = &self.post.kept[index];
        if kept.message.not_after.is_some_and(|last| last < now) {
            return self.post.kept[index].ends(NotSent::WaitedTooLong, now);
        }
        if let Some((reason, until)) = self.rests(kept) {
            return self.post.kept[index].waits(reason, until);
        }
        for step in STEPS {
            let says = match step {
                Step::DoNotWrite => self.do_not_write(&self.post.kept[index]),
                Step::Proof => self.proof(&self.post.kept[index]),
                Step::Country => self.country(&self.post.kept[index]),
                Step::Sender => self.sender(&self.post.kept[index]),
                Step::Pace => self.pace(&self.post.kept[index]),
                Step::Send => return self.send(index),
                Step::Record => Says::Yes,
            };
            match says {
                Says::Yes => {}
                Says::Blocked(reason) => {
                    return self.post.kept[index].ends(NotSent::Blocked(reason), now);
                }
                Says::Waits(reason, until) => {
                    return self.post.kept[index].waits(reason, until);
                }
            }
        }
    }

    /// What keeps a message from its first step.
    fn rests(&self, kept: &Kept) -> Option<(WaitReason, Option<OffsetDateTime>)> {
        if self.post.is_paused(kept) {
            return Some((WaitReason::PausedWithItsRecord, None));
        }
        let group = kept.message.group;
        if group.is_some_and(|group| self.post.held_groups.contains(&group)) {
            return Some((WaitReason::GroupHeld, None));
        }
        let start = kept.message.not_before;
        let is_early = start.is_some_and(|start| start > self.post.now);
        is_early.then_some((WaitReason::NotYet, start))
    }

    /// Blocks at once what the list speaks against, and says how many messages that were.
    pub(super) fn block_what_waits(&mut self) -> u64 {
        let now = self.post.now;
        let mut blocked = 0;
        for index in 0..self.post.kept.len() {
            let kept = &self.post.kept[index];
            if !kept.state.has_not_left() {
                continue;
            }
            if let Says::Blocked(reason) = self.do_not_write(kept) {
                self.post.kept[index].ends(NotSent::Blocked(reason), now);
                blocked += 1;
            }
        }
        blocked
    }

    fn do_not_write(&self, kept: &Kept) -> Says {
        let message = &kept.message;
        let who = match (&message.to, &kept.address) {
            (To::Contact(contact), _) => Addressee::Contact(*contact),
            (To::WhoActs(_), Some(address)) => Addressee::Address(address.as_str().into()),
            (To::WhoActs(_), None) => return Says::Blocked(BlockReason::NoAddress),
        };
        let audiences = match &message.purpose {
            Purpose::Marketing {
                proof: MarketingProof::Consent(proof),
                ..
            } => Audiences::One(proof.audience()),
            Purpose::Outreach { .. } => Audiences::Every,
            Purpose::Service { .. } | Purpose::Reply { .. } => Audiences::NoneOfThem,
        };
        let standing = self.standing(kept.workspace, message.project, audiences, who);
        let mut reasons = standing.blocks.iter().map(|block| block.reason);
        let found = reasons.find(|reason| message.purpose.is_blocked_by(*reason, self.post.now));
        found.map_or(Says::Yes, Says::Blocked)
    }

    fn proof(&self, kept: &Kept) -> Says {
        let message = &kept.message;
        let purpose = &message.purpose;
        let Some(ProofIsFor { project, contact }) = purpose.proof_is_for() else {
            return Says::Yes;
        };
        let sender = self
            .post
            .sender(kept.workspace, message.project, message.sender);
        // Without its sender nobody can say what was approved. The step for the sender says so.
        let is_approved = sender.is_none_or(|own| message.is_approved(&own.sender.mark).is_ok());
        let is_theirs = project == message.project && message.to == To::Contact(contact);
        if !is_approved || !is_theirs || !self.stands_by(purpose) {
            return Says::Blocked(BlockReason::NoProof);
        }
        let is_forbidden = self.post.from_a_host.contains(&contact)
            || matches!(purpose, Purpose::Outreach { proof, .. }
                if proof.allows_mail() == AllowsMail::No || is_read_there(proof.source()));
        if is_forbidden && BlockReason::SourceForbids.blocks(purpose.kind()) {
            return Says::Blocked(BlockReason::SourceForbids);
        }
        Says::Yes
    }

    /// Whether the owner of the proof stands by it. A proof nobody issued has nobody who does.
    fn stands_by(&self, purpose: &Purpose) -> bool {
        self.post.proofs.iter().any(|own| match (own, purpose) {
            (Purpose::Marketing { proof: own, .. }, Purpose::Marketing { proof, .. }) => {
                own == proof
            }
            (Purpose::Outreach { proof: own, .. }, Purpose::Outreach { proof, .. }) => own == proof,
            (Purpose::Reply { proof: own, .. }, Purpose::Reply { proof, .. }) => own == proof,
            _ => false,
        })
    }

    fn country(&self, kept: &Kept) -> Says {
        let asks = kept
            .to()
            .is_some_and(|contact| self.post.consent_first.contains(&contact));
        if asks && BlockReason::Country.blocks(kept.message.purpose.kind()) {
            return Says::Blocked(BlockReason::Country);
        }
        Says::Yes
    }

    fn sender(&self, kept: &Kept) -> Says {
        let message = &kept.message;
        let Some(own) = self
            .post
            .sender(kept.workspace, message.project, message.sender)
        else {
            return Says::Waits(WaitReason::NoSender, None);
        };
        let pause = own
            .paused
            .filter(|pause| pause.stops(message.purpose.kind()));
        if let Some(pause) = pause {
            let reason = match pause {
                PauseReason::Domain => WaitReason::Domain,
                PauseReason::Login => WaitReason::Login,
                _ => WaitReason::SenderPaused,
            };
            return Says::Waits(reason, None);
        }
        if own.sender.state == SenderState::Testing && !matches!(message.to, To::WhoActs(_)) {
            return Says::Waits(WaitReason::Testing, None);
        }
        self.owner(kept)
    }

    /// Asks whoever owns the message, after everything else that takes no place in the pace.
    fn owner(&self, kept: &Kept) -> Says {
        let message = &kept.message;
        let Some(name) = &message.owner else {
            return Says::Yes;
        };
        let asked = AskWanted {
            messages: vec![OwnedMessage {
                id: kept.id,
                key: message.key.clone(),
                project: message.project,
                record: message.record.clone(),
                contact: kept.to(),
            }],
        };
        let answer = self.post.owners.get(name).cloned().flatten();
        let answers = each_wanted(&asked, answer.map(|one| vec![one]));
        match &answers[0] {
            Some(StillWanted::Yes) => Says::Yes,
            Some(StillWanted::No { .. }) => Says::Waits(WaitReason::NotWanted, None),
            None => Says::Waits(WaitReason::NotAnswered, None),
        }
    }

    fn pace(&self, kept: &Kept) -> Says {
        let message = &kept.message;
        let today = self.post.now.date();
        let sent_today = |is_counted: &dyn Fn(&Kept) -> bool| {
            let sent = self.post.kept.iter().filter(|one| {
                one.workspace == kept.workspace
                    && one.left_at.is_some_and(|at| at.date() == today)
                    && is_counted(one)
            });
            u32::try_from(sent.count()).unwrap_or(u32::MAX)
        };
        let tomorrow = today.midnight().assume_utc() + Duration::DAY;
        let letters = sent_today(&|one| {
            one.message.sender == message.sender
                && one.message.purpose.kind() == PurposeKind::Outreach
        });
        let is_letter = message.purpose.kind() == PurposeKind::Outreach;
        if is_letter && letters >= letter_pace().letters_a_day {
            return Says::Waits(WaitReason::LettersFull, Some(tomorrow));
        }
        let approval = message.purpose.approval();
        let most = approval.and_then(|yes| yes.covers().pace.as_ref()?.most_a_day);
        let under_it = sent_today(&|one| one.message.purpose.approval() == approval);
        if most.is_some_and(|most| under_it >= most) {
            return Says::Waits(WaitReason::ApprovalPace, Some(tomorrow));
        }
        Says::Yes
    }

    fn send(&mut self, index: usize) {
        let now = self.post.now;
        let does = self.post.service.pop_front().unwrap_or_default();
        let kept = &mut self.post.kept[index];
        let Some(to) = kept.address.clone() else {
            return kept.ends(NotSent::Blocked(BlockReason::NoAddress), now);
        };
        if does == ServiceDoes::Refuses {
            kept.ends(NotSent::Refused, now);
        } else {
            kept.left_at = Some(now);
            kept.gets_to(MessageState::Sending, now);
            if does == ServiceDoes::AnswersLater {
                kept.later = MessageId::new(&kept.id.to_string(), "service.example.com").ok();
                kept.number = None;
            }
            self.post.taken.extend(taken(kept, to));
            if does == ServiceDoes::Takes {
                kept.gets_to(MessageState::Sent, now);
            }
            if does == ServiceDoes::LosesTheAnswer {
                self.nobody_knows(index);
            }
        }
        if let Some(group) = self.post.kept[index].message.group {
            self.post.look_at_group(group);
        }
    }

    /// The service says the number of a mail it has. When it does not, whoever had the mail in hand is dead and noted
    /// nothing.
    fn asks_once_more(&mut self, index: usize) {
        let now = self.post.now;
        let kept = &mut self.post.kept[index];
        let Some(number) = kept.later.take() else {
            return self.nobody_knows(index);
        };
        kept.number = Some(number);
        kept.gets_to(MessageState::Sent, now);
    }

    /// What was handed over without an answer goes once more only when it says so, with the same number.
    fn nobody_knows(&mut self, index: usize) {
        let now = self.post.now;
        let kept = &mut self.post.kept[index];
        let goes_again = kept.message.after_lost_answer == AfterLostAnswer::SendAgain;
        match kept.address.clone() {
            Some(to) if goes_again => {
                kept.gets_to(MessageState::Sent, now);
                self.post.taken.extend(taken(kept, to));
            }
            _ => kept.ends(NotSent::Unknown, now),
        }
    }
}

/// The mail as the service has it, which knows its number at once.
fn taken(kept: &Kept, to: Address) -> Option<TakenMail> {
    let number = kept.number.as_ref().or(kept.later.as_ref())?;
    Some(TakenMail {
        id: kept.id,
        key: kept.message.key.clone(),
        number: number.clone(),
        to,
    })
}
