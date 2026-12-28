// SPDX-License-Identifier: Apache-2.0
//! One series in memory, and how its people go from mail to mail.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use ever_pinler_approvals_api::{Approval, Fingerprint, GoOn};
use ever_pinler_core::actor::Actor;
use ever_pinler_core::id::ContactId;
use ever_pinler_core::name::ModuleId;
use ever_pinler_core::record::{Cause, RecordKind, RecordRef};
use ever_pinler_people_api::SnapshotId;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use super::person::{Line, Person};
use super::world::World;
use super::zone::Zone;
use super::{Place, count};
use crate::{
    ASKED_DAYS_AHEAD, AutomationId, ClockTime, Cost, HOURS_BETWEEN_MAILS, LeftOutFor, MERGED,
    PausedFor, PersonStands, RunStep, SaveSeries, Sends, SeriesMail, SeriesState, SeriesWait,
    SeriesWaits, Settings, StepId, StepStands,
};

/// The least time between two mails to one person.
const PAUSE: Duration = Duration::hours(HOURS_BETWEEN_MAILS as i64);

/// What runs since the yes.
#[derive(Debug, Clone)]
pub(super) struct Run {
    pub(super) approval: Approval,
    pub(super) snapshot: SnapshotId,
    pub(super) mark: Fingerprint,
    /// What each mail did send at the yes.
    pub(super) sends: Vec<Sends>,
    pub(super) actor: Actor,
    pub(super) people: Vec<Person>,
}

/// What somebody said about one mail.
#[derive(Debug, Clone)]
pub(super) enum Decided {
    Yes(Box<Approval>),
    LeftOut(LeftOutFor),
}

#[derive(Debug, Clone)]
pub(super) struct Series {
    pub(super) place: Place,
    pub(super) asked: SaveSeries,
    pub(super) zone: Zone,
    pub(super) automation: AutomationId,
    pub(super) state: SeriesState,
    /// How often it was stopped before it ran.
    pub(super) stops: u32,
    pub(super) paused: Option<PausedFor>,
    pub(super) decided: BTreeMap<StepId, Decided>,
    /// The mails that wait for their owner, each with the mark they were told of last.
    told: BTreeMap<StepId, Fingerprint>,
    pub(super) run: Option<Run>,
}

impl Series {
    pub(super) const fn new(
        place: Place,
        asked: SaveSeries,
        zone: Zone,
        automation: AutomationId,
    ) -> Self {
        Self {
            place,
            asked,
            zone,
            automation,
            state: SeriesState::Draft,
            stops: 0,
            paused: None,
            decided: BTreeMap::new(),
            told: BTreeMap::new(),
            run: None,
        }
    }

    /// The people of a snapshot as they come in. Somebody who has two ids in it comes in once.
    pub(super) fn lets_in(
        &self,
        contacts: &[ContactId],
        world: &World,
        now: OffsetDateTime,
    ) -> Vec<Person> {
        let mut people: Vec<Person> = Vec::new();
        for (number, contact) in contacts.iter().enumerate() {
            let id = world.now(self.place.0, *contact);
            let is_in = people.iter().any(|one| one.contact == id);
            let stay = Uuid::from_u128((self.automation.0.as_u128() << 16) + number as u128);
            let due = self.due(0, now, None);
            people.push(if is_in {
                Person::new(*contact, stay, due).came_as_another()
            } else {
                Person::new(id, stay, due)
            });
        }
        people
    }

    /// When the mail with this number is due, for a wait that begins now. It is never too close to the last one.
    fn due(
        &self,
        number: usize,
        now: OffsetDateTime,
        last_sent: Option<OffsetDateTime>,
    ) -> OffsetDateTime {
        let mail = self.asked.mails.get(number);
        let end = match mail.and_then(|mail| mail.wait) {
            None => now,
            Some(SeriesWait::Hours(hours)) => now + Duration::hours(hours.into()),
            Some(SeriesWait::Days { days, at }) => {
                self.zone.days_later(now, days, at.map(ClockTime::time))
            }
            Some(SeriesWait::Until { at }) => at,
        };
        last_sent.map_or(end, |last| end.max(last + PAUSE))
    }

    pub(super) fn everybody(&self) -> impl Iterator<Item = &Person> {
        self.run.iter().flat_map(|run| &run.people)
    }

    pub(super) fn everybody_mut(&mut self) -> impl Iterator<Item = &mut Person> {
        self.run.iter_mut().flat_map(|run| &mut run.people)
    }

    /// Whether it runs, and nobody waits for the mail with this number or can still come to it.
    pub(super) fn is_past(&self, number: usize) -> bool {
        let mut inside = self.everybody().filter(|one| one.is_inside());
        self.run.is_some() && inside.all(|one| one.at > number || one.has(number))
    }

    pub(super) fn stands(&self, number: usize, mail: &SeriesMail, world: &World) -> StepStands {
        let goes = match self.decided.get(&mail.id) {
            Some(Decided::LeftOut(_)) => return StepStands::LeftOut,
            _ if self.is_past(number) => true,
            Some(Decided::Yes(yes)) => {
                let now = world.as_it_is(self.place, &self.asked.record, mail);
                now.is_some_and(|now| now.is_still(yes))
            }
            None => !mail.asks_owner && self.is_in_the_first_yes(number, mail, world),
        };
        if goes {
            StepStands::Goes
        } else {
            StepStands::Asks
        }
    }

    /// Whether the yes to the whole series lets this mail go as it is now.
    fn is_in_the_first_yes(&self, number: usize, mail: &SeriesMail, world: &World) -> bool {
        let Some(run) = &self.run else {
            return true;
        };
        let asks_each = run.approval.covers().go_on == GoOn::AskEach && number > 0;
        let is_as_read = run.sends.get(number) == world.sends(self.place, mail).as_ref();
        is_as_read && !asks_each
    }

    pub(super) fn left_out_for(&self, step: &StepId) -> Option<LeftOutFor> {
        match self.decided.get(step)? {
            Decided::LeftOut(left_out) => Some(*left_out),
            Decided::Yes(_) => None,
        }
    }

    /// The events for the mails that come near and wait for their owner, once for each time they begin to wait.
    pub(super) fn come_near(&mut self, world: &World, now: OffsetDateTime) -> Vec<SeriesWaits> {
        if self.state != SeriesState::Running {
            return Vec::new();
        }
        let near = now + Duration::days(ASKED_DAYS_AHEAD.into());
        let mut told = Vec::new();
        for (number, mail) in self.asked.mails.iter().enumerate() {
            let state = self.mail(number, mail, world);
            if state.stands != StepStands::Asks {
                self.told.remove(&mail.id);
                continue;
            }
            let due = state.next_at.filter(|due| *due <= near);
            let (Some(due_at), Some(mail_now)) = (due, state.as_it_is) else {
                continue;
            };
            let before = self.told.insert(mail.id.clone(), mail_now.mark.clone());
            if before == Some(mail_now.mark) {
                continue;
            }
            told.push(SeriesWaits {
                automation_id: self.automation,
                project_id: self.place.1,
                record: self.asked.record.clone(),
                step: mail.id.clone(),
                people: state.waiting,
                to_come: state.to_come,
                due_at,
            });
        }
        told
    }

    /// Everybody goes one step on, when it is time and nobody has to say yes first. Answers what `emails.send` is asked.
    pub(super) fn go(&mut self, world: &World, now: OffsetDateTime) -> Vec<RunStep> {
        let mails = self.asked.mails.iter().enumerate();
        let stands: Vec<StepStands> = mails
            .map(|(number, mail)| self.stands(number, mail, world))
            .collect();
        let mut people = self
            .run
            .as_mut()
            .map_or_default(|run| std::mem::take(&mut run.people));
        let mut asked = Vec::new();
        for person in &mut people {
            asked.extend(self.one_goes(person, &stands, world, now));
        }
        let Some(run) = &mut self.run else {
            return asked;
        };
        run.people = people;
        let is_over = run.people.iter().all(|one| !one.is_inside());
        if is_over && self.state != SeriesState::Stopped {
            self.state = SeriesState::Finished;
            self.paused = None;
        }
        asked
    }

    fn one_goes(
        &self,
        person: &mut Person,
        stands: &[StepStands],
        world: &World,
        now: OffsetDateTime,
    ) -> Option<RunStep> {
        let runs = self.state == SeriesState::Running;
        if let Some(line) = person.line {
            if line.until <= now && (runs || line.is_handed_over) {
                self.gets_it(person, now);
            }
            return None;
        }
        if !person.is_inside() || !runs || person.due > now {
            return None;
        }
        let mail = self.asked.mails.get(person.at)?;
        match stands.get(person.at)? {
            StepStands::Asks => None,
            StepStands::LeftOut => {
                let left_out = self.left_out_for(&mail.id)?;
                person.missed.insert(person.at, left_out.reason.code());
                self.moves_on(person, now);
                None
            }
            StepStands::Goes => {
                let step = self.asks_to_send(person, mail, world);
                if let Some(hours) = world.lines.get(&person.contact) {
                    person.line = Some(Line {
                        until: now + Duration::hours((*hours).into()),
                        is_handed_over: false,
                    });
                } else {
                    self.gets_it(person, now);
                }
                step
            }
        }
    }

    /// The mail left.
    fn gets_it(&self, person: &mut Person, now: OffsetDateTime) {
        person.line = None;
        person.got.insert(person.at);
        person.last_sent = Some(now);
        self.moves_on(person, now);
    }

    fn moves_on(&self, person: &mut Person, now: OffsetDateTime) {
        if !person.is_inside() {
            return;
        }
        person.at += 1;
        while person.has(person.at) {
            person.at += 1;
        }
        person.due = self.due(person.at, now, person.last_sent);
        if person.at == self.asked.mails.len() {
            person.out = Some(PersonStands::Finished { at: now });
        }
    }

    fn asks_to_send(&self, person: &Person, mail: &SeriesMail, world: &World) -> Option<RunStep> {
        let run = self.run.as_ref()?;
        let approval = match self.decided.get(&mail.id) {
            Some(Decided::Yes(yes)) => yes,
            _ => &run.approval,
        };
        let of = |kind, id| RecordRef::new(ModuleId::from_static("automation"), kind, id);
        let automation = of(RecordKind::from_static("automation"), self.automation.0);
        Some(RunStep {
            key: format!("{}:{}", person.stay, mail.id),
            project: self.place.1,
            contact: Some(person.contact),
            what_for: of(RecordKind::from_static("enrolment"), person.stay),
            owner: Some(self.asked.record.clone()),
            group: Some(mail.group),
            settings: mail.with.clone(),
            given: Settings::new(),
            approval: Some(approval.clone()),
            sends: world.sends(self.place, mail),
            highest_cost: Cost::Free,
            leaves: Vec::new(),
            prepared: None,
            actor: run.actor.clone(),
            cause: Cause::by(automation, None),
        })
    }

    /// The mail service takes the mail to this person that waits in the line.
    pub(super) fn hand_over(&mut self, contact: ContactId) {
        let theirs = self.everybody_mut().filter(|one| one.contact == contact);
        for line in theirs.filter_map(|one| one.line.as_mut()) {
            line.is_handed_over = true;
        }
    }

    /// Nobody will ever know what became of the mail to this person that the mail service has.
    pub(super) fn loses_the_answer(&mut self, contact: ContactId, now: OffsetDateTime) {
        let mut people = self
            .run
            .as_mut()
            .map_or_default(|run| std::mem::take(&mut run.people));
        let theirs = people.iter_mut().filter(|one| one.contact == contact);
        for person in theirs.filter(|one| one.is_handed_over()) {
            person.line = None;
            person.not_known.insert(person.at);
            person.last_sent = Some(now);
            self.moves_on(person, now);
        }
        if let Some(run) = &mut self.run {
            run.people = people;
        }
    }

    /// Two people are one. One stay goes on under the id that stays, and the other one leaves. When one of them is over for
    /// good, both are.
    pub(super) fn merge(&mut self, goes: ContactId, stays: ContactId, now: OffsetDateTime) {
        let theirs = self.everybody_mut().filter(|one| one.is_a_stay());
        let mut both: Vec<&mut Person> = theirs
            .filter(|one| one.contact == goes || one.contact == stays)
            .collect();
        both.sort_by_key(|one| {
            let is_open = one.is_inside();
            Reverse((
                one.is_over_for_good(),
                is_open,
                one.is_handed_over(),
                one.at,
            ))
        });
        let mut both = both.into_iter();
        let Some(first) = both.next() else {
            return;
        };
        first.contact = stays;
        for other in both {
            other.contact = goes;
            first.goes_on_for(other, PAUSE);
            other.leaves(MERGED, now);
        }
    }

    /// The mails that the mail service has.
    pub(super) fn handed_over(&self) -> u32 {
        count(self.everybody().filter(|one| one.is_handed_over()))
    }
}
