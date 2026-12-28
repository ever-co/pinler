// SPDX-License-Identifier: Apache-2.0
//! `people.own-fields@1` in memory: a module that answers for fields of its own.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::id::{ContactId, WorkspaceId};
use ever_pinler_people_api::{
    AskOwnFields, OwnAnswers, OwnField, OwnFields, OwnPeople, OwnQuestion, OwnTest, PersonField,
};
use ever_pinler_projects_api::ProjectId;

use crate::checked::Asked;
use crate::memory::{KnownValue, OnePerson};
use crate::{Backend, Fields};

/// Every test that one value can pass.
const EVERY_TEST: [OwnTest; 13] = [
    OwnTest::Known,
    OwnTest::Is,
    OwnTest::IsOneOf,
    OwnTest::Contains,
    OwnTest::StartsWith,
    OwnTest::AnyOf,
    OwnTest::Equals,
    OwnTest::MoreThan,
    OwnTest::LessThan,
    OwnTest::Before,
    OwnTest::After,
    OwnTest::InLastDays,
    OwnTest::IsYes,
];

/// A field of a module with every test its kind knows, which can be asked about everybody.
#[must_use]
pub fn own_field(field: PersonField) -> OwnField {
    let fitting = EVERY_TEST.into_iter().filter(|test| test.fits(&field.kind));
    OwnField {
        tests: fitting.collect(),
        counts: true,
        field,
    }
}

/// One row of the module: a value of somebody in a project.
#[derive(Debug, Clone)]
struct Row {
    place: (WorkspaceId, ProjectId),
    contact: ContactId,
    value: KnownValue,
}

#[derive(Debug, Default)]
struct State {
    rows: Vec<Row>,
    is_silent: bool,
}

/// A module with fields of its own. A copy shares the same rows. It keeps the id a row was written with, also when that
/// person was merged, taken out of the project or erased by `people` alone.
#[derive(Debug, Clone)]
pub struct FakeOwnFields {
    says: OwnFields,
    state: Arc<Mutex<State>>,
}

impl FakeOwnFields {
    /// With these fields, and nobody yet.
    #[must_use]
    pub fn new(says: OwnFields) -> Self {
        Self {
            says,
            state: Arc::default(),
        }
    }

    /// What the module declares.
    #[must_use]
    pub const fn says(&self) -> &OwnFields {
        &self.says
    }

    /// Everything about somebody in a project from now on. What it knew before is gone.
    pub fn put(
        &self,
        workspace: WorkspaceId,
        project: ProjectId,
        contact: ContactId,
        known: impl IntoIterator<Item = KnownValue>,
    ) {
        let place = (workspace, project);
        let mut state = self.state();
        let is_other = |row: &Row| (row.place, row.contact) != (place, contact);
        state.rows.retain(is_other);
        let known = known.into_iter();
        let own = known.filter(|one| self.says.named(&one.field).is_some());
        state.rows.extend(own.map(|value| Row {
            place,
            contact,
            value,
        }));
    }

    /// Adds one value of somebody to what it knows.
    pub fn add(
        &self,
        workspace: WorkspaceId,
        project: ProjectId,
        contact: ContactId,
        value: KnownValue,
    ) {
        self.state().rows.push(Row {
            place: (workspace, project),
            contact,
            value,
        });
    }

    /// Erases somebody by one id, in one project or in the whole workspace, as the plan of the module does it.
    pub fn erase(&self, workspace: WorkspaceId, contact: ContactId, project: Option<ProjectId>) {
        let is_there = |(of, at): (WorkspaceId, ProjectId)| {
            of == workspace && project.is_none_or(|one| one == at)
        };
        let stays = |row: &Row| row.contact != contact || !is_there(row.place);
        self.state().rows.retain(stays);
    }

    /// From now on it does not answer in time, or it answers again.
    pub fn keep_silent(&self, is_silent: bool) {
        self.state().is_silent = is_silent;
    }

    /// Whom each question holds for.
    pub fn answer(&self, workspace: WorkspaceId, asked: &AskOwnFields) -> Answer<OwnAnswers> {
        self.says.check(asked)?;
        let state = self.state();
        if state.is_silent {
            return Err(CallError::retry(
                "too_slow",
                "a module that does not answer",
            ));
        }
        let place = (workspace, asked.project);
        let here: Vec<&Row> = state.rows.iter().filter(|row| row.place == place).collect();
        let fields = Fields::default().and_own(&self.says, true);
        let holding_each = asked.asked.iter().map(|question| {
            let rows = here.iter().filter(|row| is_asked(&asked.whom, row.contact));
            let holding = rows.filter(|row| holds(row, question, &fields, asked));
            holding.map(|row| row.contact).collect::<BTreeSet<_>>()
        });
        let everybody: Vec<_> = holding_each.collect();
        Ok(paged(&everybody, &asked.whom))
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn is_asked(whom: &OwnPeople, contact: ContactId) -> bool {
    match whom {
        OwnPeople::These(ids) => ids.contains(&contact),
        OwnPeople::Everybody { after, .. } => after.is_none_or(|after| contact > after),
    }
}

/// Whether one row passes a test. One of several is enough, so each is asked alone.
fn holds(row: &Row, question: &OwnQuestion, fields: &Fields, asked: &AskOwnFields) -> bool {
    let Some(field) = fields.named(&question.field) else {
        return false;
    };
    let one = OnePerson {
        ids: &[],
        known: std::slice::from_ref(&row.value),
        now: asked.now,
    };
    one.ask(&Asked {
        field,
        about: question.about,
        test: &question.test,
    })
}

/// The page that was asked for. It ends where the first question has more people than fit.
fn paged(everybody: &[BTreeSet<ContactId>], whom: &OwnPeople) -> OwnAnswers {
    let limit = match whom {
        OwnPeople::These(_) => usize::MAX,
        OwnPeople::Everybody { limit, .. } => usize::try_from(*limit).unwrap_or(usize::MAX),
    };
    let longer = everybody.iter().filter(|people| people.len() > limit);
    let next = longer
        .filter_map(|people| people.iter().nth(limit - 1))
        .min()
        .copied();
    let is_on_it = |id: &ContactId| next.is_none_or(|next| *id <= next);
    let held = everybody.iter().map(|people| {
        let on_it = people.iter().copied().filter(is_on_it);
        on_it.collect()
    });
    OwnAnswers {
        held: held.collect(),
        next,
    }
}
