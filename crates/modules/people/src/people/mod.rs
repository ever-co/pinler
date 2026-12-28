// SPDX-License-Identifier: Apache-2.0
//! The people of one project: found, added, changed, tagged, merged.
//!
//! A step that changes somebody takes their row by writing it, and works from what it holds then. It takes the people
//! first and what belongs to the project after them. Everything that can be refused is asked before the first row
//! changes, because whoever called may keep the transaction after a refusal.

mod add;
mod change;
pub(crate) mod details;
pub(crate) mod field_list;
pub(crate) mod fields;
mod known_by;
mod known_facts;
pub(crate) mod list;
pub(crate) mod merge;
pub(crate) mod notes;
pub(crate) mod positions;
pub(crate) mod relations;
pub(crate) mod sources;
mod tag_list;
mod tags;
mod whole;

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::problem::Problem;
use ever_pinler_db::{DbErr, TenantTxn, unanswered};
use ever_pinler_events_api::Event;
use ever_pinler_mail_api::Address;
use ever_pinler_module_api::ModuleContext;
use ever_pinler_people_api::{ContactId, Known};
use ever_pinler_projects_api::ProjectId;
use sea_orm::entity::prelude::*;
use sea_orm::{Condition, IntoActiveModel as _, QueryOrder as _, SqlErr};
use time::OffsetDateTime;

pub(crate) use self::known_facts::{AllFacts, typed_by};
pub(crate) use self::tags::form as tag_form;
pub(crate) use self::whole::Whole;
use crate::known::{NoMarks, Who};
use crate::tables::kinds::Subject;
use crate::tables::{self, person, source, tagged};

/// Why something was not done.
#[derive(Debug)]
pub(crate) enum Halt {
    /// It is refused, and nothing changed. The caller shows the reason.
    Refused(Problem),
    /// The database did not answer. Another try can work.
    Database(DbErr),
    /// Somebody else changed the same people or tags at the same moment, so what was read is no longer so. Another try
    /// reads it again.
    Overtaken,
    /// The key of the marks does not open. No try helps until whoever runs the installation repairs it.
    NoKey(NoMarks),
}

impl From<Problem> for Halt {
    fn from(problem: Problem) -> Self {
        Self::Refused(problem)
    }
}

impl From<DbErr> for Halt {
    fn from(error: DbErr) -> Self {
        match error.sql_err() {
            // What this refers to went, or what it adds came, after it was looked for.
            Some(
                SqlErr::ForeignKeyConstraintViolation(_) | SqlErr::UniqueConstraintViolation(_),
            ) => Self::Overtaken,
            _ => Self::Database(error),
        }
    }
}

impl From<NoMarks> for Halt {
    fn from(error: NoMarks) -> Self {
        match error {
            NoMarks::Database(error) => Self::Database(error),
            other => Self::NoKey(other),
        }
    }
}

impl Halt {
    /// What a service answers.
    pub(crate) fn answer<T>(result: Result<T, Self>) -> Answer<Result<T, Problem>> {
        match result {
            Ok(done) => Ok(Ok(done)),
            Err(Self::Refused(problem)) => Ok(Err(problem)),
            Err(Self::Database(error)) => Err(unanswered(error)),
            Err(Self::Overtaken) => {
                let log = "somebody else changed this person at the same moment";
                Err(unanswered(DbErr::Custom(log.to_owned())))
            }
            Err(Self::NoKey(error)) => Err(CallError::permanent("no_marks", error.to_string())),
        }
    }
}

/// Whom the workspace knows by this.
fn who(known: &Known) -> Who<'_> {
    match known {
        Known::Address(address) => Who::Address(address),
        Known::Elsewhere(person) => Who::Login {
            host: &person.host,
            login: &person.login,
        },
    }
}

/// A moment as the database keeps it, so that an answer and the next one say the same.
pub(crate) fn kept(at: OffsetDateTime) -> OffsetDateTime {
    let whole = at.nanosecond() / 1_000 * 1_000;
    at.replace_nanosecond(whole).unwrap_or(at)
}

fn site_of(address: &Address) -> Option<String> {
    let (_, site) = address.as_str().split_once('@')?;
    Some(site.to_owned())
}

/// The people of one project, in one transaction.
#[derive(Debug, Clone, Copy)]
pub(crate) struct People<'a> {
    pub(crate) cx: &'a ModuleContext,
    pub(crate) txn: &'a TenantTxn,
    pub(crate) project: ProjectId,
}

impl People<'_> {
    pub(crate) fn workspace(&self) -> Uuid {
        self.txn.scope().workspace().uuid()
    }

    pub(crate) fn now(&self) -> OffsetDateTime {
        kept(self.cx.now())
    }

    pub(crate) fn persons(&self) -> Condition {
        Condition::all()
            .add(person::Column::WorkspaceId.eq(self.workspace()))
            .add(person::Column::ProjectId.eq(self.project.uuid()))
    }

    pub(crate) fn sources(&self) -> Condition {
        Condition::all()
            .add(source::Column::WorkspaceId.eq(self.workspace()))
            .add(source::Column::ProjectId.eq(self.project.uuid()))
            .add(source::Column::Subject.eq(Subject::Person))
    }

    pub(crate) fn tagged(&self, subject: Subject) -> Condition {
        Condition::all()
            .add(tagged::Column::WorkspaceId.eq(self.workspace()))
            .add(tagged::Column::ProjectId.eq(self.project.uuid()))
            .add(tagged::Column::Subject.eq(subject))
    }

    pub(crate) async fn emit<E: Event>(&self, event: &E) -> Result<(), DbErr> {
        self.cx.events().emit(self.txn, event).await.map(drop)
    }

    async fn row(&self, contact: Uuid) -> Result<Option<person::Model>, DbErr> {
        person::Entity::find()
            .filter(self.persons().add(person::Column::ContactId.eq(contact)))
            .one(self.txn.conn())
            .await
    }

    /// Takes the row an id leads to for the rest of the transaction and gives it as it is now, one that was removed too.
    async fn hold(&self, contact: ContactId) -> Result<Option<person::Model>, DbErr> {
        let workspace = self.txn.scope().workspace();
        tables::hold(self.txn, workspace, self.project, contact.uuid()).await
    }

    /// Takes these rows for the rest of the transaction and gives them as they are now.
    pub(crate) async fn hold_all(
        &self,
        ids: impl IntoIterator<Item = Uuid>,
    ) -> Result<Vec<person::Model>, DbErr> {
        use person::Column as C;
        person::Entity::update_many()
            .col_expr(C::UpdatedAt, Expr::col(C::UpdatedAt))
            .filter(self.persons().add(C::ContactId.is_in(ids)))
            .exec_with_returning(self.txn.conn())
            .await
    }

    async fn write(&self, person: person::Model) -> Result<(), DbErr> {
        let row = person.into_active_model().reset_all();
        row.update(self.txn.conn()).await.map(drop)
    }

    /// Whom these ids lead to, whole. An id the project does not know, or of somebody it removed, is left out.
    pub(crate) async fn read(&self, asked: &[ContactId]) -> Result<Vec<(ContactId, Whole)>, DbErr> {
        let ids = asked.iter().map(|id| id.uuid());
        let rows = person::Entity::find()
            .filter(self.persons().add(person::Column::ContactId.is_in(ids)))
            .all(self.txn.conn())
            .await?;
        let leads = rows.iter().map(|row| {
            let main = row.merged_into.unwrap_or(row.contact_id);
            (row.contact_id, main)
        });
        let leads: BTreeMap<Uuid, Uuid> = leads.collect();
        let mains: BTreeSet<Uuid> = leads.values().copied().collect();
        let wholes = self.wholes(&mains).await?;
        let found = asked.iter().filter_map(|id| {
            let whole = wholes.get(leads.get(&id.uuid())?)?;
            Some((*id, whole.clone()))
        });
        Ok(found.collect())
    }

    /// These people with everything about them, each by the id they have.
    pub(crate) async fn wholes(
        &self,
        ids: &BTreeSet<Uuid>,
    ) -> Result<BTreeMap<Uuid, Whole>, DbErr> {
        use person::Column as C;
        let is_theirs = Condition::any()
            .add(C::ContactId.is_in(ids.iter().copied()))
            .add(C::MergedInto.is_in(ids.iter().copied()));
        let rows = person::Entity::find()
            .filter(self.persons().add(is_theirs))
            .order_by_asc(C::CreatedAt)
            .order_by_asc(C::ContactId)
            .all(self.txn.conn())
            .await?;
        let every_id: Vec<Uuid> = rows.iter().map(|row| row.contact_id).collect();
        let sources = source::Entity::find()
            .filter(
                self.sources()
                    .add(source::Column::SubjectId.is_in(every_id))
                    .add(source::Column::StruckAt.is_null()),
            )
            .order_by_asc(source::Column::ReadAt)
            .order_by_asc(source::Column::Id)
            .all(self.txn.conn())
            .await?;
        let tags = self.tags_given(Subject::Person, ids).await?;
        let companies = rows.iter().filter_map(|row| row.company_id);
        let companies = self.companies_by_id(companies.collect()).await?;
        let hidden = self.hidden_fields(&rows).await?;
        Ok(whole::put_together(
            rows, &sources, &tags, &companies, &hidden,
        ))
    }

    /// The own fields the project removed, when somebody of these can have a value in one.
    async fn hidden_fields(&self, rows: &[person::Model]) -> Result<Vec<String>, DbErr> {
        if rows.iter().all(|row| row.own_fields.0.is_empty()) {
            return Ok(Vec::new());
        }
        let fields = self.fields().await?.into_iter();
        let gone = fields.filter(|field| !field.is_there());
        Ok(gone.map(|field| field.key).collect())
    }

    /// Somebody whose row this transaction holds, with everything about them.
    pub(crate) async fn whole(&self, held: &person::Model) -> Result<Whole, Halt> {
        let id = held.contact_id;
        let mut wholes = self.wholes(&BTreeSet::from([id])).await?;
        wholes.remove(&id).ok_or(Halt::Overtaken)
    }
}

#[cfg(test)]
mod tests;
