// SPDX-License-Identifier: Apache-2.0
//! What the owner says about a series, and what it tells about itself.

use std::collections::BTreeMap;

use ever_pinler_approvals_api::Fingerprint;
use ever_pinler_core::id::ContactId;
use ever_pinler_core::problem::Problem;
use time::OffsetDateTime;

use super::count;
use super::person::Person;
use super::run::{Decided, Series};
use super::world::World;
use crate::{
    LeaveOut, LeftOutFor, LetGo, MailLeftOut, MailNow, PageOfSeries, PausedFor, PersonStands,
    SeriesChanged, SeriesMail, SeriesNow, SeriesPeople, SeriesPerson, SeriesState, StepId,
    StepStands, missing_in, not_running, step_not_found,
};

impl Series {
    fn changed(&self, taken_back: u32) -> SeriesChanged {
        SeriesChanged {
            state: self.state,
            taken_back,
            handed_over: self.handed_over(),
        }
    }

    /// Holds it. A mail in the line stays there, and nothing leaves the line in a pause.
    pub(super) fn pause(&mut self, paused: PausedFor) -> SeriesChanged {
        if self.state != SeriesState::Running {
            return self.changed(0);
        }
        self.state = SeriesState::Paused;
        self.paused = Some(paused);
        self.changed(count(self.everybody().filter(|one| one.is_in_line())))
    }

    pub(super) fn go_on(&mut self) -> SeriesChanged {
        if self.state == SeriesState::Paused {
            self.state = SeriesState::Running;
            self.paused = None;
        }
        self.changed(0)
    }

    pub(super) fn stop(&mut self, now: OffsetDateTime) -> SeriesChanged {
        if self.state == SeriesState::Draft {
            self.stops += 1;
        }
        if self.state != SeriesState::Finished {
            self.state = SeriesState::Stopped;
            self.paused = None;
        }
        let taken_back = self.all_leave(None, "stopped", now);
        self.changed(taken_back)
    }

    /// Ends the stay of this person, or of everybody, and says how many mails were taken back.
    pub(super) fn all_leave(
        &mut self,
        contact: Option<ContactId>,
        code: &str,
        now: OffsetDateTime,
    ) -> u32 {
        let is_meant = |one: &Person| contact.is_none_or(|contact| one.contact == contact);
        let mut taken_back = 0;
        for person in self.everybody_mut().filter(|one| is_meant(one)) {
            taken_back += u32::from(person.leaves(code, now));
        }
        taken_back
    }

    fn step(&self, step: &StepId) -> Result<(usize, &SeriesMail), Problem> {
        if self.run.is_none() || self.state == SeriesState::Stopped {
            return Err(not_running());
        }
        let mut mails = self.asked.mails.iter().enumerate();
        let found = mails.find(|(_, mail)| mail.id == *step);
        found.ok_or_else(step_not_found)
    }

    /// Takes the yes to a mail, as long as somebody can still come to it. It changes nothing for one that was left out.
    pub(super) fn let_go(&mut self, asked: LetGo, world: &World) -> Result<StepStands, Problem> {
        let (number, mail) = self.step(&asked.step)?;
        let stands = self.stands(number, mail, world);
        if stands == StepStands::LeftOut || self.is_past(number) {
            return Ok(stands);
        }
        let run = self.run.as_ref().ok_or_else(not_running)?;
        let now = world.as_it_is(self.place, &self.asked.record, mail);
        asked.check_yes(&now.ok_or_else(step_not_found)?, run.snapshot)?;
        self.decided
            .insert(asked.step, Decided::Yes(Box::new(asked.approval)));
        Ok(StepStands::Goes)
    }

    pub(super) fn leave_out(
        &mut self,
        asked: LeaveOut,
        world: &World,
        at: OffsetDateTime,
    ) -> Result<MailLeftOut, Problem> {
        let (number, mail) = self.step(&asked.step)?;
        let mut stands = self.stands(number, mail, world);
        let of_it = self.everybody().filter(|one| one.at == number);
        let handed_over = count(of_it.filter(|one| one.is_handed_over()));
        let mut taken_back = 0;
        if stands != StepStands::LeftOut && !self.is_past(number) {
            let reason = asked.reason;
            let left_out = Decided::LeftOut(LeftOutFor { reason, at });
            self.decided.insert(asked.step, left_out);
            stands = StepStands::LeftOut;
            for person in self.everybody_mut().filter(|one| one.at == number) {
                taken_back += u32::from(person.take_back());
            }
        }
        Ok(MailLeftOut {
            stands,
            taken_back,
            handed_over,
        })
    }

    /// How it stands. `mark` is the one it has while it did not start.
    pub(super) fn now(&self, mark: Fingerprint, world: &World) -> SeriesNow {
        let mails = self.asked.mails.iter().enumerate();
        SeriesNow {
            automation: self.automation,
            mark: self.run.as_ref().map_or(mark, |run| run.mark.clone()),
            state: self.state,
            paused: self.paused.clone(),
            missing: missing_in(&self.asked.mails),
            people: self.people(),
            mails: mails
                .map(|(number, mail)| self.mail(number, mail, world))
                .collect(),
        }
    }

    fn people(&self) -> SeriesPeople {
        let mut people = SeriesPeople::default();
        for person in self.everybody() {
            people.came_in += u32::from(person.came_in());
            match &person.out {
                None => people.inside += 1,
                Some(PersonStands::NotIn { code }) => add_one(&mut people.not_in, code),
                Some(PersonStands::Left { code, .. }) => add_one(&mut people.left, code),
                Some(_) => people.finished += 1,
            }
        }
        people
    }

    pub(super) fn mail(&self, number: usize, mail: &SeriesMail, world: &World) -> MailNow {
        let inside = || self.everybody().filter(|one| one.is_inside());
        let waiting = || inside().filter(|one| one.at == number);
        let mut left_out = BTreeMap::new();
        for code in self.everybody().filter_map(|one| one.missed.get(&number)) {
            add_one(&mut left_out, code);
        }
        let due = waiting().map(|one| one.line.map_or(one.due, |line| line.until));
        MailNow {
            id: mail.id.clone(),
            stands: self.stands(number, mail, world),
            as_it_is: world.as_it_is(self.place, &self.asked.record, mail),
            to_come: count(inside().filter(|one| one.at < number)),
            waiting: count(waiting()),
            sent: count(self.everybody().filter(|one| one.got.contains(&number))),
            not_known: count(
                self.everybody()
                    .filter(|one| one.not_known.contains(&number)),
            ),
            left_out,
            left_out_for: self.left_out_for(&mail.id),
            next_at: due.min(),
        }
    }

    /// Some people of the snapshot in the order of their ids.
    pub(super) fn page(&self, asked: &PageOfSeries) -> Vec<SeriesPerson> {
        let is_next = |one: &&Person| asked.after.is_none_or(|after| one.contact > after);
        let mut people: Vec<SeriesPerson> = self
            .everybody()
            .filter(is_next)
            .map(|one| SeriesPerson {
                contact: one.contact,
                stands: self.place_of(one),
            })
            .collect();
        people.sort_by_key(|one| one.contact);
        people.truncate(usize::try_from(asked.limit).unwrap_or(usize::MAX));
        people
    }

    fn place_of(&self, person: &Person) -> PersonStands {
        if let Some(out) = &person.out {
            return out.clone();
        }
        let mail = self.asked.mails.get(person.at);
        let step = mail.expect("whoever is inside is at a mail").id.clone();
        if person.line.is_some() {
            return PersonStands::OnItsWay { step };
        }
        let at = person.due;
        PersonStands::WaitsFor { step, at }
    }
}

fn add_one(numbers: &mut BTreeMap<String, u32>, code: &str) {
    *numbers.entry(code.to_owned()).or_default() += 1;
}
