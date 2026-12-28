// SPDX-License-Identifier: Apache-2.0
//! What is known about one person or company, each value with where and when it was seen.
//!
//! Of each field about each thing one value stands: the one that was seen last. The ones before it stay for a while, so
//! that somebody can see what it was. Whoever writes holds the row of the person or the company, so two never write about
//! the same one at once.

use std::collections::BTreeSet;

use ever_pinler_core::actor::Actor;
use ever_pinler_core::name::DeclName;
use ever_pinler_db::DbErr;
use ever_pinler_people_api::{Fact, FactId, FactValue, NewFact};
use sea_orm::entity::prelude::*;
use sea_orm::{Condition, IntoActiveModel as _, QueryOrder as _};

use crate::people::{People, kept};
use crate::tables::fact::{self, SeenAt};
use crate::tables::kinds::{FactState, Subject, ValueKind};
use crate::tables::source::By;

/// How many values of one field stay to be read after another one took their place.
const EARLIER: usize = 10;

/// The part whose fields describe the people themselves. They have limits of their own.
const OWN_PART: &str = "people";

/// How far a line is from its row in the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Line {
    Kept,
    /// The same value was seen again.
    SeenAgain,
    New,
}

/// What was written about somebody.
#[derive(Debug, Default)]
pub(crate) struct Written {
    /// The facts that are new.
    pub(crate) new: Vec<Uuid>,
    /// Those whose place they took.
    pub(crate) ended: Vec<Uuid>,
    /// What says that a field was emptied, taken over from somebody else.
    pub(crate) emptied: Vec<Uuid>,
    /// Those that were seen again, as they were before.
    pub(crate) again: Vec<fact::Model>,
}

/// Which of two values stands when one person or company is made of two.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Prefer {
    /// The one that was seen later.
    Newer,
    /// The one of whoever stays, when they have one.
    Own,
    /// The one of whoever goes, when they have one.
    Theirs,
}

/// What stands about one person or company, and what a call changes of it. Nothing is written before [`Self::write`].
pub(crate) struct Notebook<'a> {
    people: People<'a>,
    subject: Subject,
    id: Uuid,
    lines: Vec<(fact::Model, Line)>,
    /// Rows whose place another value took, or nobody.
    ended: Vec<fact::Model>,
    /// The value that was taken away last, of each field in which none stands.
    cleared: Vec<fact::Model>,
    /// What was taken away from somebody who is this one now.
    given: Vec<fact::Model>,
    /// Rows that were seen again, as they were before.
    again: Vec<fact::Model>,
}

impl<'a> People<'a> {
    /// What stands about somebody whose row this transaction holds.
    pub(crate) async fn notebook(&self, subject: Subject, id: Uuid) -> Result<Notebook<'a>, DbErr> {
        let of_them = fact::Column::SubjectId.eq(id);
        let rows = self.standing(subject, of_them.clone().into()).await?;
        let cleared = fact::Entity::find()
            .filter(self.facts(subject, FactState::Earlier))
            .filter(of_them)
            .filter(fact::Column::ClearedAt.is_not_null())
            .order_by_desc(fact::Column::ClearedAt)
            .order_by_desc(fact::Column::Id)
            .all(self.txn.conn())
            .await?;
        let lines = rows.into_iter().map(|row| (row, Line::Kept));
        Ok(Notebook {
            people: *self,
            subject,
            id,
            lines: lines.collect(),
            ended: Vec::new(),
            cleared,
            given: Vec::new(),
            again: Vec::new(),
        })
    }

    pub(crate) fn facts(&self, subject: Subject, state: FactState) -> Condition {
        Condition::all()
            .add(fact::Column::WorkspaceId.eq(self.workspace()))
            .add(fact::Column::ProjectId.eq(self.project.uuid()))
            .add(fact::Column::Subject.eq(subject))
            .add(fact::Column::State.eq(state))
    }

    /// The facts that stand, also those that ended, by field and by what they are about.
    pub(crate) async fn standing(
        &self,
        subject: Subject,
        which: Condition,
    ) -> Result<Vec<fact::Model>, DbErr> {
        fact::Entity::find()
            .filter(self.facts(subject, FactState::Current).add(which))
            .order_by_asc(fact::Column::Name)
            .order_by_asc(fact::Column::About)
            .all(self.txn.conn())
            .await
    }

    /// What still counts about these people or companies, of these fields or of all.
    pub(crate) async fn known_facts(
        &self,
        subject: Subject,
        ids: &BTreeSet<Uuid>,
        names: Option<&[DeclName]>,
    ) -> Result<Vec<fact::Model>, DbErr> {
        use fact::Column as C;
        let counts = Condition::any()
            .add(C::EndsAt.is_null())
            .add(C::EndsAt.gt(self.now()));
        let mut which = Condition::all()
            .add(C::SubjectId.is_in(ids.iter().copied()))
            .add(counts);
        if let Some(names) = names {
            which = which.add(C::Name.is_in(names.iter().map(DeclName::as_str)));
        }
        self.standing(subject, which).await
    }

    /// The values somebody had before, the latest first.
    pub(crate) async fn earlier_facts(
        &self,
        subject: Subject,
        id: Uuid,
    ) -> Result<Vec<fact::Model>, DbErr> {
        fact::Entity::find()
            .filter(self.facts(subject, FactState::Earlier))
            .filter(fact::Column::SubjectId.eq(id))
            .order_by_desc(fact::Column::ObservedAt)
            .order_by_desc(fact::Column::Id)
            .all(self.txn.conn())
            .await
    }
}

impl Notebook<'_> {
    fn place(&self, name: &str, about: Option<Uuid>) -> Option<usize> {
        let mut lines = self.lines.iter();
        lines.position(|(row, _)| row.name == name && row.about == about)
    }

    /// Whether something stands there that is about nothing else.
    pub(crate) fn has(&self, name: &DeclName) -> bool {
        self.place(name.as_str(), None).is_some()
    }

    /// The value that stands there.
    pub(crate) fn value(&self, name: &DeclName, about: Option<Uuid>) -> Option<FactValue> {
        let place = self.place(name.as_str(), about)?;
        self.lines[place].0.value()
    }

    /// Whether a value stands there that did not end.
    pub(crate) fn counts(&self, name: &DeclName, about: Option<Uuid>) -> bool {
        let place = self.place(name.as_str(), about);
        let ends = place.map(|place| self.lines[place].0.ends_at);
        ends.is_some_and(|ends| ends.is_none_or(|end| end > self.people.now()))
    }

    /// How many facts stand.
    pub(crate) fn how_many(&self) -> usize {
        self.lines.len()
    }

    /// The fact that stands in a field, or the one that was taken away last when none does.
    pub(crate) fn last_id(&self, name: &DeclName, about: Option<Uuid>) -> Option<FactId> {
        let standing = self.place(name.as_str(), about);
        let standing = standing.map(|place| &self.lines[place].0);
        let last = standing.or_else(|| self.cleared_in(name.as_str(), about));
        last.map(|row| FactId(row.id))
    }

    fn cleared_in(&self, name: &str, about: Option<Uuid>) -> Option<&fact::Model> {
        let mut cleared = self.cleared.iter();
        cleared.find(|row| row.name == name && row.about == about)
    }

    /// How many facts stand that other parts wrote.
    pub(crate) fn of_other_parts(&self) -> usize {
        let lines = self.lines.iter();
        let others = lines.filter(|(row, _)| !is_of_the_people(&row.name));
        others.count()
    }

    /// Writes a fact down, unless what stands there was seen later or somebody took a later one away. It says whether what
    /// is known changed.
    pub(crate) fn put(&mut self, new: &NewFact, by: &Actor) -> bool {
        self.note(new, by, false)
    }

    fn note(&mut self, new: &NewFact, by: &Actor, is_said: bool) -> bool {
        let fresh = self.row(new, by);
        let Some(place) = self.place(&fresh.name, fresh.about) else {
            let cleared = self.cleared_in(&fresh.name, fresh.about);
            let cleared_at = cleared.and_then(|row| row.cleared_at);
            // What somebody says at the moment they clear a field is meant for the empty one.
            let seen_before =
                |cleared| fresh.observed_at < cleared || (!is_said && fresh.observed_at == cleared);
            if cleared_at.is_some_and(seen_before) {
                return false;
            }
            self.lines.push((fresh, Line::New));
            return true;
        };
        let (row, line) = &mut self.lines[place];
        if fresh.observed_at < row.observed_at || says_the_same(&fresh, row) {
            return false;
        }
        if fresh.value() == row.value() {
            let ends_elsewhen = fresh.ends_at != row.ends_at;
            let id = row.id;
            let before = std::mem::replace(row, fresh);
            row.id = id;
            if *line == Line::Kept {
                *line = Line::SeenAgain;
                self.again.push(before);
            }
            return ends_elsewhen;
        }
        let before = std::mem::replace(row, fresh);
        if std::mem::replace(line, Line::New) != Line::New {
            self.ended.push(before);
        }
        true
    }

    /// Writes what somebody says now over whatever stands there.
    pub(crate) fn say(&mut self, new: &NewFact, by: &Actor) -> bool {
        let known = self.place(new.name.as_str(), new.about);
        let known = known.map(|place| self.lines[place].0.observed_at);
        let now = NewFact {
            observed_at: known.map_or(new.observed_at, |known| known.max(new.observed_at)),
            ..new.clone()
        };
        self.note(&now, by, true)
    }

    /// Takes away what stands there, and says whether something did.
    pub(crate) fn clear(&mut self, name: &DeclName, about: Option<Uuid>) -> bool {
        let Some(place) = self.place(name.as_str(), about) else {
            return false;
        };
        let (mut row, line) = self.lines.remove(place);
        if line != Line::New {
            row.state = FactState::Earlier;
            row.cleared_at = Some(self.people.now());
            self.ended.push(row.clone());
            self.cleared.insert(0, row);
        }
        true
    }

    /// Takes over what another one has. A field that was emptied there stays empty here too, when nothing is known about it.
    /// It gives what was taken.
    pub(crate) fn take_over(
        &mut self,
        other: &Self,
        prefer: impl Fn(&DeclName) -> Prefer,
    ) -> Vec<NewFact> {
        let mut taken = Vec::new();
        for (row, _) in &other.lines {
            let Some(Fact { fact, .. }) = row.fact() else {
                continue;
            };
            let is_taken = match prefer(&fact.name) {
                Prefer::Own if self.has(&fact.name) => false,
                Prefer::Own | Prefer::Newer => self.put(&fact, &row.set_by.0),
                Prefer::Theirs => self.say(&self.after_it_was_emptied(&fact), &row.set_by.0),
            };
            if is_taken {
                taken.push(fact);
            }
        }
        for row in &other.cleared {
            let known = self.cleared_in(&row.name, row.about);
            let is_later = known.is_none_or(|known| known.cleared_at < row.cleared_at);
            if is_later && self.place(&row.name, row.about).is_none() {
                let row = fact::Model {
                    id: self.people.cx.ids().next(),
                    subject_id: self.id,
                    ..row.clone()
                };
                self.given.push(row.clone());
                self.cleared.insert(0, row);
            }
        }
        taken
    }

    /// The same fact, seen no earlier than somebody emptied its field: whoever chooses it now wants it there.
    fn after_it_was_emptied(&self, fact: &NewFact) -> NewFact {
        let cleared = self.cleared_in(fact.name.as_str(), fact.about);
        let cleared_at = cleared.and_then(|row| row.cleared_at);
        NewFact {
            observed_at: cleared_at.map_or(fact.observed_at, |at| at.max(fact.observed_at)),
            ..fact.clone()
        }
    }

    fn row(&self, new: &NewFact, by: &Actor) -> fact::Model {
        let People { cx, project, .. } = self.people;
        let mut row = fact::Model {
            workspace_id: self.people.workspace(),
            id: cx.ids().next(),
            project_id: project.uuid(),
            subject: self.subject,
            subject_id: self.id,
            name: new.name.to_string(),
            about: new.about,
            kind: ValueKind::Text,
            text: None,
            form: None,
            number: None,
            day: None,
            flag: None,
            state: FactState::Current,
            source: SeenAt(new.source.clone()),
            set_by: By(by.clone()),
            // A part whose clock is ahead would keep everybody else from writing until then.
            observed_at: kept(new.observed_at).min(self.people.now()),
            ends_at: new.ends_at.map(kept),
            written_at: self.people.now(),
            cleared_at: None,
        };
        row.hold(&new.value);
        row
    }

    /// Writes everything that changed.
    pub(crate) async fn write(&self) -> Result<(), DbErr> {
        self.save().await?;
        if self.ended.is_empty() {
            return Ok(());
        }
        self.drop_oldest().await
    }

    /// The same without forgetting the oldest values, for whoever may take it back. It says what it wrote.
    pub(crate) async fn save(&self) -> Result<Written, DbErr> {
        let conn = self.people.txn.conn();
        let mut written = Written::default();
        // The place of a value has to be free before another one takes it.
        if !self.ended.is_empty() {
            written.ended = self.ended.iter().map(|row| row.id).collect();
            let (cleared, replaced): (Vec<_>, Vec<_>) =
                self.ended.iter().partition(|row| row.cleared_at.is_some());
            for (rows, cleared_at) in [(cleared, Some(self.people.now())), (replaced, None)] {
                let ids = rows.iter().map(|row| row.id);
                fact::Entity::update_many()
                    .col_expr(fact::Column::State, Expr::value(FactState::Earlier))
                    .col_expr(fact::Column::ClearedAt, Expr::value(cleared_at))
                    .filter(self.people.facts(self.subject, FactState::Current))
                    .filter(fact::Column::Id.is_in(ids))
                    .exec(conn)
                    .await?;
            }
        }
        written.emptied = self.given.iter().map(|row| row.id).collect();
        let given = self.given.iter().cloned();
        let mut new: Vec<_> = given
            .map(|row| row.into_active_model().reset_all())
            .collect();
        for (row, line) in &self.lines {
            let fresh = row.clone().into_active_model().reset_all();
            match line {
                Line::Kept => {}
                Line::SeenAgain => drop(fresh.update(conn).await?),
                Line::New => {
                    written.new.push(row.id);
                    new.push(fresh);
                }
            }
        }
        for before in &self.again {
            // It can have ended or been cleared after it was seen again.
            let mut lines = self.lines.iter();
            if lines.any(|(row, line)| row.id == before.id && *line == Line::SeenAgain) {
                written.again.push(before.clone());
            }
        }
        if !new.is_empty() {
            fact::Entity::insert_many(new)
                .exec_without_returning(conn)
                .await?;
        }
        Ok(written)
    }

    /// Of too many earlier values of a field the oldest go.
    async fn drop_oldest(&self) -> Result<(), DbErr> {
        let earlier = self.people.earlier_facts(self.subject, self.id).await?;
        let mut gone = Vec::new();
        let fields = self.ended.iter().map(|row| (&row.name, row.about));
        for field in fields.collect::<BTreeSet<_>>() {
            let theirs = earlier.iter().filter(|row| (&row.name, row.about) == field);
            gone.extend(theirs.skip(EARLIER).map(|row| row.id));
        }
        if gone.is_empty() {
            return Ok(());
        }
        fact::Entity::delete_many()
            .filter(self.people.facts(self.subject, FactState::Earlier))
            .filter(fact::Column::Id.is_in(gone))
            .exec(self.people.txn.conn())
            .await
            .map(drop)
    }
}

/// Whether it is a field of the people themselves, and not of another part.
pub(crate) fn is_of_the_people(name: &str) -> bool {
    name.split_once('.')
        .is_some_and(|(part, _)| part == OWN_PART)
}

/// Whether both rows hold the same, seen at the same place and time.
fn says_the_same(one: &fact::Model, other: &fact::Model) -> bool {
    let told = |row: &fact::Model| {
        (
            row.value(),
            row.source.clone(),
            row.observed_at,
            row.ends_at,
        )
    };
    told(one) == told(other)
}
