// SPDX-License-Identifier: Apache-2.0
//! "Do not write": whom nobody writes to, asked before every mail.

mod add;
mod ask;
mod by_hand;
mod clients;
mod companies;
mod forget;
mod import;
mod lift;
mod list;
pub(crate) mod marks;
mod shared;

pub(crate) use add::About;
pub(crate) use by_hand::ByHand;
pub(crate) use forget::PeopleOnTheList;
pub(crate) use list::{After, Entry, Filter, Page, Search, Source, Wanted};

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::problem::Problem;
use ever_pinler_db::{DbErr, TenantTxn, unanswered};
use ever_pinler_delivery_api::{Level, LiftedEntry};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_people_api::{KnownBy, WhoIs};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_subscribers_api::AudienceId;
use sea_orm::Condition;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::ExprTrait as _;

use crate::tables::block;
use crate::tables::kinds::BlockLevel;
use marks::NoMarks;

/// How many values one statement names at most. The database takes 65,535.
const AT_ONCE: usize = 10_000;

/// Why a question or a change stopped.
#[derive(Debug, thiserror::Error)]
pub(crate) enum Halt {
    /// It is refused, and nothing changed. The caller shows the reason.
    #[error("{0:?}")]
    Refused(Problem),
    /// The database did not answer. Another try can work.
    #[error(transparent)]
    Database(#[from] DbErr),
    /// The key of the list does not open. No try helps until whoever runs the installation repairs it, and until then
    /// nobody is written to.
    #[error(transparent)]
    NoMarks(#[from] NoMarks),
    /// The caller made a mistake.
    #[error("{0:?}")]
    Mistake(CallError),
}

impl From<Problem> for Halt {
    fn from(refused: Problem) -> Self {
        Self::Refused(refused)
    }
}

impl Halt {
    /// What a service answers.
    pub(crate) fn answer<T>(result: Result<T, Self>) -> Answer<Result<T, Problem>> {
        match result {
            Ok(done) => Ok(Ok(done)),
            Err(Self::Refused(problem)) => Ok(Err(problem)),
            Err(Self::Database(error) | Self::NoMarks(NoMarks::Database(error))) => {
                Err(unanswered(error))
            }
            Err(Self::NoMarks(error)) => {
                Err(CallError::permanent("list_unreadable", error.to_string()))
            }
            Err(Self::Mistake(error)) => Err(error),
        }
    }
}

/// The list of a workspace, in a transaction for it.
pub(crate) struct DoNotWrite<'a> {
    pub(crate) cx: &'a ModuleContext,
    pub(crate) txn: &'a TenantTxn,
}

/// Which audiences of a project count when somebody left one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Audiences {
    /// Nobody asks who left an audience.
    None,
    /// The one a newsletter goes to.
    One(AudienceId),
    /// Every one of them. A letter goes to no audience, so whoever left any of them gets none.
    Every,
}

impl From<Option<AudienceId>> for Audiences {
    fn from(audience: Option<AudienceId>) -> Self {
        audience.map_or(Self::None, Self::One)
    }
}

/// Where something is said or asked: a project, and audiences of it when they are meant.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Place {
    pub(crate) project: ProjectId,
    pub(crate) audiences: Audiences,
}

/// Somebody by what a caller has of them, with everything the project knows them by.
#[derive(Debug, Clone)]
pub(crate) struct Somebody {
    /// How they were asked for. Nothing for an address that is none.
    pub(crate) who: Option<WhoIs>,
    pub(crate) known: KnownBy,
}

impl DoNotWrite<'_> {
    fn of_this_workspace(&self) -> Condition {
        let workspace = self.txn.scope().workspace();
        Condition::all().add(block::Column::WorkspaceId.eq(workspace.uuid()))
    }

    /// Every entry that is not lifted.
    fn that_hold(&self) -> Condition {
        self.of_this_workspace()
            .add(block::Column::LiftedAt.is_null())
    }

    /// Every entry that holds in a place.
    async fn that_hold_in(&self, place: Place) -> Result<Condition, DbErr> {
        use block::Column as C;
        let own = || C::ProjectId.eq(place.project.uuid());
        let mut of_all = Condition::all().add(C::Level.eq(BlockLevel::Workspace));
        // Otherwise everything holds for all, also what came while they were separate.
        if self.are_separate().await? {
            of_all = of_all.add(C::OnlyHere.eq(false).or(own()));
        }
        let mut here = Condition::any()
            .add(of_all)
            .add(C::Level.eq(BlockLevel::Project).and(own()));
        let left = C::Level.eq(BlockLevel::Audience).and(own());
        here = match place.audiences {
            Audiences::None => here,
            Audiences::One(audience) => here.add(left.and(C::AudienceId.eq(audience.uuid()))),
            Audiences::Every => here.add(left),
        };
        Ok(self.that_hold().add(here))
    }
}

/// Whether a project hears of an entry that is not lifted, in the way [`DoNotWrite::that_hold_in`] asks for it. The
/// audience is not looked at.
fn is_heard(row: &block::Model, project: Uuid, separate: bool) -> bool {
    let is_for_all = row.level == BlockLevel::Workspace && !(separate && row.only_here);
    is_for_all || row.project_id == project
}

/// How far a row goes, in the words of the contract.
pub(crate) fn level_of(row: &block::Model) -> Level {
    match (row.level, row.audience_id) {
        (BlockLevel::Audience, Some(audience)) => Level::Audience(AudienceId(audience)),
        (BlockLevel::Project, _) => Level::Project,
        // The table refuses an audience without its id. If there were one, it would hold for all.
        (BlockLevel::Workspace | BlockLevel::Audience, _) => Level::Workspace,
    }
}

fn lifted(row: &block::Model) -> LiftedEntry {
    LiftedEntry {
        level: level_of(row),
        reason: row.reason.into(),
    }
}

#[cfg(test)]
pub(crate) mod tests;
