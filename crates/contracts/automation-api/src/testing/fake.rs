// SPDX-License-Identifier: Apache-2.0
//! `automation.enrol@1` in memory.

use std::cmp::Reverse;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::{ContactId, WorkspaceId};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_people_api::person_not_found;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_subscribers_api::AudienceId;
use ever_pinler_test_utils::{CountedIds, FakeTransaction};

use crate::{
    AutomationEnrol, AutomationId, Enrol, EnrolmentId, EnrolmentLeft, EnrolmentStarted, Leave,
    LeaveFrom, Left, MERGED, Stands, automation_not_found, key_in_use, not_running,
};

/// What a made-up automation lets happen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MadeUp {
    /// How many come in before the others wait in line.
    pub places: usize,
    /// Whether somebody who left may come in again.
    pub again: bool,
    /// The audience its mails go to. One that writes no marketing has none.
    pub writes_to: Option<AudienceId>,
}

/// Where a mail of a stay is, before anybody heard what became of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MailStands {
    /// It is queued and waits for its turn.
    Waits,
    /// The mail service has it.
    HandedOver,
}

/// Something the others were told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Told {
    /// Somebody came in.
    Started(EnrolmentStarted),
    /// Somebody left.
    Left(EnrolmentLeft),
}

/// A project of a workspace.
type Place = (WorkspaceId, ProjectId);

#[derive(Debug, Clone)]
struct Automation {
    place: Place,
    id: AutomationId,
    is_on: bool,
    made_up: MadeUp,
}

/// The end of a stay.
#[derive(Debug, Clone, Copy)]
struct Over {
    /// When, in turns.
    at: u64,
    /// Whether it is over for every id of the person.
    for_every_id: bool,
}

#[derive(Debug, Clone)]
struct Stay {
    id: EnrolmentId,
    asked: Enrol,
    place: Place,
    /// What the first answer was.
    stands: Stands,
    /// When it began, in turns.
    began: u64,
    over: Option<Over>,
    mails: Vec<MailStands>,
}

impl Stay {
    const fn is_open(&self) -> bool {
        self.over.is_none()
    }

    /// When it was over for every id of the person, and nothing for one that is open.
    fn over_for_all(&self) -> Option<u64> {
        let over = self.over.filter(|over| over.for_every_id);
        over.map(|over| over.at)
    }

    /// What the others are told when they come in.
    fn started(&self) -> Told {
        Told::Started(EnrolmentStarted {
            enrolment_id: self.id,
            automation_id: self.asked.automation,
            version: 1,
            project_id: self.place.1,
            contact_id: self.asked.contact,
        })
    }

    /// What the others are told when they leave.
    fn left(&self, code: &str) -> Told {
        Told::Left(EnrolmentLeft {
            enrolment_id: self.id,
            automation_id: self.asked.automation,
            version: 1,
            project_id: self.place.1,
            contact_id: self.asked.contact,
            code: code.to_owned(),
        })
    }

    /// Ends it. What waits is taken back, and what the mail service has stays there.
    fn end(&mut self, over: Over) -> Left {
        self.over = Some(over);
        let waits = |one: &MailStands| *one == MailStands::Waits;
        let taken_back = count(self.mails.extract_if(.., |one| waits(one)));
        Left {
            ended: 1,
            taken_back,
            handed_over: count(self.mails.iter()),
        }
    }
}

fn count(some: impl Iterator) -> u32 {
    u32::try_from(some.count()).unwrap_or(u32::MAX)
}

#[derive(Debug, Clone, Default)]
struct State {
    automations: Vec<Automation>,
    people: Vec<(Place, ContactId)>,
    /// The ids that went in a merge, each with the id that stayed.
    merged: Vec<(Place, ContactId, ContactId)>,
    stays: Vec<Stay>,
    told: Vec<(WorkspaceId, Told)>,
    made: u64,
    /// How often something began or ended. It tells what came first.
    turns: u64,
}

/// Automations without an engine: people come in and leave, and nobody goes a step. A copy shares the same ones.
#[derive(Debug, Clone, Default)]
pub struct FakeAutomations(Arc<Mutex<State>>);

impl FakeAutomations {
    /// Adds an automation that is on.
    #[must_use]
    pub fn add(&self, workspace: WorkspaceId, project: ProjectId, made_up: MadeUp) -> AutomationId {
        let mut state = self.state();
        let id = AutomationId(state.next_id());
        state.automations.push(Automation {
            place: (workspace, project),
            id,
            is_on: true,
            made_up,
        });
        id
    }

    /// Switches one on or off.
    pub fn switch(&self, automation: AutomationId, on: bool) {
        let mut state = self.state();
        let mut all = state.automations.iter_mut();
        if let Some(found) = all.find(|one| one.id == automation) {
            found.is_on = on;
        }
    }

    /// The project knows this person from now on.
    pub fn know(&self, workspace: WorkspaceId, project: ProjectId, contact: ContactId) {
        self.state().people.push(((workspace, project), contact));
    }

    /// Two ids are one person from now on, and `stays` is the id they keep.
    pub fn merge(
        &self,
        workspace: WorkspaceId,
        project: ProjectId,
        goes: ContactId,
        stays: ContactId,
    ) {
        self.state().merge((workspace, project), goes, stays);
    }

    /// This stay reaches the end of its automation.
    pub fn finish(&self, stay: EnrolmentId) {
        let mut state = self.state();
        let at = state.next_turn();
        let mut all = state.stays.iter_mut();
        if let Some(found) = all.find(|one| one.id == stay) {
            found.end(Over {
                at,
                for_every_id: true,
            });
        }
    }

    /// Adds a mail to a stay.
    pub fn add_mail(&self, stay: EnrolmentId, stands: MailStands) {
        let mut state = self.state();
        let mut all = state.stays.iter_mut();
        if let Some(found) = all.find(|one| one.id == stay) {
            found.mails.push(stands);
        }
    }

    /// How many mails to this person wait for their turn.
    #[must_use]
    pub fn waiting_mails(&self, workspace: WorkspaceId, contact: ContactId) -> usize {
        let state = self.state();
        let stays = state.stays.iter();
        let theirs = stays.filter(|one| (one.place.0, one.asked.contact) == (workspace, contact));
        let mails = theirs.flat_map(|one| &one.mails);
        mails.filter(|one| **one == MailStands::Waits).count()
    }

    /// What the others were told, in its order.
    #[must_use]
    pub fn told(&self, workspace: WorkspaceId) -> Vec<Told> {
        let state = self.state();
        let here = state.told.iter().filter(|(one, _)| *one == workspace);
        here.map(|(_, told)| told.clone()).collect()
    }

    /// Who is inside or in line, in the order they came.
    #[must_use]
    pub fn inside(&self, automation: AutomationId) -> Vec<ContactId> {
        let state = self.state();
        let open = state
            .open()
            .filter(|one| one.asked.automation == automation);
        open.map(|one| one.asked.contact).collect()
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Everything is as before when the transaction is undone.
    fn undo_with(&self, transaction: &dyn Transaction, before: State) {
        let shared = self.clone();
        FakeTransaction::on_undo(transaction, move || *shared.state() = before);
    }
}

impl State {
    fn next_id(&mut self) -> uuid::Uuid {
        self.made += 1;
        CountedIds::nth(0xA0_0000 + self.made)
    }

    const fn next_turn(&mut self) -> u64 {
        self.turns += 1;
        self.turns
    }

    fn open(&self) -> impl Iterator<Item = &Stay> {
        self.stays.iter().filter(|one| one.is_open())
    }

    fn automation(&self, place: Place, id: AutomationId) -> Result<Automation, Problem> {
        let mut all = self.automations.iter();
        let found = all.find(|one| one.place == place && one.id == id);
        found.cloned().ok_or_else(automation_not_found)
    }

    /// The id this person has now.
    fn person(&self, place: Place, contact: ContactId) -> ContactId {
        let mut merged = self.merged.iter();
        let went = merged.rfind(|(here, goes, _)| (*here, *goes) == (place, contact));
        went.map_or(contact, |(_, _, stays)| self.person(place, *stays))
    }

    fn merge(&mut self, place: Place, goes: ContactId, stays: ContactId) {
        self.merged.push((place, goes, stays));
        for stay in self.stays.iter_mut().filter(|one| one.place == place) {
            if stay.asked.contact == goes {
                stay.asked.contact = stays;
            }
        }
        let here = self.automations.iter().filter(|one| one.place == place);
        let here: Vec<(AutomationId, bool)> = here.map(|one| (one.id, one.made_up.again)).collect();
        for (automation, again) in here {
            self.keeps_one_stay(automation, again, stays);
        }
    }

    /// Ends every open stay of this person but the one that goes on, if one does.
    fn keeps_one_stay(&mut self, automation: AutomationId, again: bool, contact: ContactId) {
        let at = self.next_turn();
        let is_theirs =
            |one: &&mut Stay| (one.asked.automation, one.asked.contact) == (automation, contact);
        let mut theirs: Vec<&mut Stay> = self.stays.iter_mut().filter(is_theirs).collect();
        let over: Vec<u64> = theirs.iter().filter_map(|one| one.over_for_all()).collect();
        let was_over = |one: &Stay| over.iter().any(|at| *at > one.began || !again);
        let open = theirs.iter().filter(|one| one.is_open() && !was_over(one));
        let goes_on = open.max_by_key(|one| {
            let is_under_way = one.mails.contains(&MailStands::HandedOver);
            (is_under_way, Reverse(one.began))
        });
        let goes_on = goes_on.map(|one| one.id);
        let ends = theirs
            .iter_mut()
            .filter(|one| one.is_open() && Some(one.id) != goes_on);
        for stay in ends {
            stay.end(Over {
                at,
                for_every_id: false,
            });
            self.told.push((stay.place.0, stay.left(MERGED)));
        }
    }

    fn writing_to(&self, audience: AudienceId) -> Vec<AutomationId> {
        let all = self.automations.iter();
        let writes = all.filter(|one| one.made_up.writes_to == Some(audience));
        writes.map(|one| one.id).collect()
    }

    fn enrol(&mut self, place: Place, asked: Enrol) -> Result<Stands, Problem> {
        let automation = self.automation(place, asked.automation)?;
        if !automation.is_on {
            return Err(not_running());
        }
        if !self.people.contains(&(place, asked.contact)) {
            return Err(person_not_found());
        }
        let here = self.stays.iter();
        let here = here.filter(|one| one.asked.automation == asked.automation);
        let theirs: Vec<&Stay> = here
            .clone()
            .filter(|one| one.asked.contact == asked.contact)
            .collect();
        if let Some(open) = theirs.iter().find(|one| one.is_open()) {
            return Ok(Stands::InsideAlready(open.id));
        }
        if !theirs.is_empty() && !automation.made_up.again {
            return Ok(Stands::NotIn {
                code: "in-before".to_owned(),
                why: "Was in it before.".to_owned(),
            });
        }
        let is_full = here.count() >= automation.made_up.places;
        let id = EnrolmentId(self.next_id());
        let stands = if is_full {
            Stands::InLine(id)
        } else {
            Stands::In(id)
        };
        let stay = Stay {
            id,
            asked,
            place,
            stands: stands.clone(),
            began: self.next_turn(),
            over: None,
            mails: Vec::new(),
        };
        if !is_full {
            self.told.push((place.0, stay.started()));
        }
        self.stays.push(stay);
        Ok(stands)
    }

    fn leave(&mut self, place: Place, asked: &Leave) -> Result<Left, Problem> {
        let person = self.person(place, asked.contact);
        let left: Vec<AutomationId> = match asked.from {
            LeaveFrom::Automation(id) => vec![self.automation(place, id)?.id],
            LeaveFrom::Audience(audience) => self.writing_to(audience),
            LeaveFrom::Everything => self.automations.iter().map(|one| one.id).collect(),
        };
        let over = Over {
            at: self.next_turn(),
            for_every_id: asked.reason.counts_for_every_id(),
        };
        let mut all = Left::default();
        for stay in &mut self.stays {
            let is_it = left.contains(&stay.asked.automation);
            let is_theirs = stay.place == place && stay.asked.contact == person;
            if stay.is_open() && is_it && is_theirs {
                let one = stay.end(over);
                self.told.push((place.0, stay.left(asked.reason.code())));
                all.ended += one.ended;
                all.taken_back += one.taken_back;
                all.handed_over += one.handed_over;
            }
        }
        Ok(all)
    }
}

#[async_trait]
impl AutomationEnrol for FakeAutomations {
    async fn enrol(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut asked: Enrol,
    ) -> Answer<Result<Stands, Problem>> {
        asked.check()?;
        let place = (call.scope()?.workspace(), asked.project);
        let mut state = self.state();
        asked.contact = state.person(place, asked.contact);
        let mut stays = state.stays.iter();
        let before = stays.find(|one| one.place.0 == place.0 && one.asked.key == asked.key);
        if let Some(before) = before {
            let same = |stay: &Stay| {
                (stay.place, stay.asked.automation, stay.asked.contact)
                    == (place, asked.automation, asked.contact)
            };
            if !same(before) {
                return Err(key_in_use(&asked.key));
            }
            return Ok(Ok(before.stands.clone()));
        }
        self.undo_with(transaction, state.clone());
        Ok(state.enrol(place, asked))
    }

    async fn leave(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: Leave,
    ) -> Answer<Result<Left, Problem>> {
        let place = (call.scope()?.workspace(), asked.project);
        let mut state = self.state();
        self.undo_with(transaction, state.clone());
        Ok(state.leave(place, &asked))
    }
}
