// SPDX-License-Identifier: Apache-2.0
//! What modules hold about single people. It goes when a person is erased, and it is given out when they ask for it.
//!
//! An event would not reach a module that is switched off, and nobody sends it again. So the module that keeps the people
//! orders an erase, and the host runs the plan of every module of the build, on or off, until each of them is done. What
//! nobody can look for is named beside it, in the order and in what is given out: a list that leaves a module out looks
//! whole.

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::id::{ContactId, WorkspaceId};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::{DbErr, TableOwners, TenantTxn, Txn};
use ever_pinler_projects_api::ProjectId;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::context::ModuleContext;
use crate::data::{ExportSink, PlanError};
use crate::directory::Unavailable;
use crate::module::Module;
use crate::others::Neighbour;

/// What the data plan of a module says about people.
#[derive(Clone)]
pub enum Personal {
    /// It says nothing. No module starts like this: its rows would stay when somebody is erased, and nobody would notice.
    Unsaid,
    /// None of its rows is about a person of a project, and this is why, in one line for whoever reads the code.
    Nothing(&'static str),
    /// Some may be, and the ids alone do not find them. The sentence tells whoever erased the person where to look. The
    /// order and what is given out name the module with it.
    NotAsked(&'static str),
    /// Some are, and this plan finds them.
    Held(Arc<dyn PersonPlan>),
}

impl std::fmt::Debug for Personal {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = match self {
            Self::Unsaid => "Unsaid",
            Self::Nothing(_) => "Nothing",
            Self::NotAsked(_) => "NotAsked",
            Self::Held(_) => "Held",
        };
        formatter.write_str(name)
    }
}

/// A person of one workspace, as every module knows them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OnePerson {
    /// The ids they have and had. After two people became one, a row may still name the older id.
    pub ids: Vec<ContactId>,
    /// Only what this project holds. None: what every project holds, and the workspace.
    pub project: Option<ProjectId>,
    /// Only what was written before this moment. The host sets it for an erase in one project, because the person may be
    /// there again, and what is written about them from then on is meant to stay. None: everything.
    pub before: Option<OffsetDateTime>,
}

/// What happens to the rows about one person.
///
/// The transaction is limited to their workspace. A plan works with the ids alone: another module may have erased the
/// person already, so it finds nothing about them there.
#[async_trait]
pub trait PersonPlan: Send + Sync {
    /// Writes what the module holds about the person into the sink. Sealed values and digests are left out.
    async fn export_person(
        &self,
        cx: &ModuleContext,
        txn: &TenantTxn,
        person: &OnePerson,
        sink: &mut dyn ExportSink,
    ) -> Result<(), PlanError>;

    /// Erases what the module keeps about the person outside of the database: files, and what a service holds. The host
    /// asks for it before [`PersonPlan::erase_person`], outside of a transaction, while the rows that name it still
    /// stand, and again while there is more. No row goes before this says that nothing is left.
    ///
    /// A step may run twice, so something that is gone already is no failure. Neither is a service that the workspace
    /// disconnected: nobody can ask it any more, and the rows would stay for ever. A module that keeps all of it in its
    /// tables leaves this out.
    async fn erase_outside(
        &self,
        cx: &ModuleContext,
        scope: &TenantScope,
        person: &OnePerson,
    ) -> Result<Erasing, PlanError> {
        let _ = (cx, scope, person);
        Ok(Erasing::Done)
    }

    /// Erases the rows, or as many as fit into one transaction. The host keeps each step and asks again while there is
    /// more. It asks once more a day after everything is gone, so a plan that finds nothing is done.
    async fn erase_person(
        &self,
        cx: &ModuleContext,
        txn: &TenantTxn,
        person: &OnePerson,
    ) -> Result<Erasing, PlanError>;

    /// Whether somebody who was erased in one project is there again. Only the module that keeps the people knows it and
    /// says it. The host asks before each step for one project: from then on only what is older than the order goes.
    async fn is_back(
        &self,
        cx: &ModuleContext,
        txn: &TenantTxn,
        person: &OnePerson,
    ) -> Result<bool, PlanError> {
        let _ = (cx, txn, person);
        Ok(false)
    }

    /// Where a person has to look as well, when the module also holds something about people that the ids do not find,
    /// such as texts somebody typed. The order and what is given out name the module with this sentence.
    fn look_as_well(&self) -> Option<&'static str> {
        None
    }
}

/// How far a step of an erase came.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Erasing {
    /// Nothing about the person is left in this module.
    Done,
    /// Something is, for the next step.
    More,
}

/// How far the erase of a person is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EraseProgress {
    /// When it was ordered.
    pub ordered_at: OffsetDateTime,
    /// The modules that hold something about people, in the order in which they are asked, and behind them what nobody in
    /// this build can ask.
    pub modules: Vec<ModuleErase>,
}

impl EraseProgress {
    /// Whether nothing is left to do here: every module that can be asked was asked for the last time. A page shows where
    /// a person has to look all the same.
    #[must_use]
    pub fn is_done(&self) -> bool {
        let is_over = |module: &ModuleErase| {
            matches!(module.state, EraseState::Gone(_) | EraseState::NotAsked(_))
        };
        self.modules.iter().all(is_over)
    }
}

/// How far it is in one module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleErase {
    /// The id of the module.
    pub module: String,
    /// Its name on pages.
    pub title: String,
    /// How far it is.
    pub state: EraseState,
    /// Where a person has to look beside what the module erases by itself.
    pub look: Option<String>,
}

/// How far the erase of a person is in one module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EraseState {
    /// It has not been asked yet.
    Waits,
    /// It failed, and is asked again at this time. The log says why.
    TriedAgain(OffsetDateTime),
    /// Everything was gone at `at`, and it is asked once more at `again_at`: a request that knew the person before the
    /// order may have written something since.
    GoneOnce {
        /// When everything was gone.
        at: OffsetDateTime,
        /// When it is asked for the last time.
        again_at: OffsetDateTime,
    },
    /// Everything was gone at this time, and it is not asked again.
    Gone(OffsetDateTime),
    /// It may hold something and cannot be asked for it. The sentence says where a person has to look.
    NotAsked(String),
    /// This database has tables of it, and it is not in this build. The order waits for a build that has it.
    NotInBuild,
}

/// The erases of the host. A module asks through [`ModuleContext::person_data`].
#[async_trait]
pub trait PersonErases: Send + Sync {
    /// Writes an order for a workspace down in the transaction of whoever orders. When the workspace moves, that
    /// transaction is limited to none.
    async fn place(
        &self,
        txn: &Txn,
        workspace: WorkspaceId,
        order: PersonErase,
    ) -> Result<(), DbErr>;

    /// How far an order of this workspace is. None: there is no such order.
    async fn progress(&self, txn: &TenantTxn, id: Uuid) -> Result<Option<EraseProgress>, DbErr>;
}

/// The order to erase a person in every module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonErase {
    /// Its id.
    pub id: Uuid,
    /// Who is erased.
    pub person: OnePerson,
    /// When it was ordered.
    pub ordered_at: OffsetDateTime,
}

/// What every module of the build holds about single people. For the module that keeps the people, and for nobody else:
/// it says who may ask, and a check of the repository keeps every other module away from here.
#[derive(Debug, Clone, Copy)]
pub struct PersonData<'a> {
    cx: &'a ModuleContext,
}

impl ModuleContext {
    /// What every module of the build holds about single people.
    #[must_use]
    pub const fn person_data(&self) -> PersonData<'_> {
        PersonData { cx: self }
    }
}

impl PersonData<'_> {
    /// Orders that every module erases this person. The order comes with the transaction, which has to mark the person as
    /// erased as well: from then on nobody may write a new row about them. The answer is the number of the order.
    pub async fn erase(&self, txn: &TenantTxn, person: OnePerson) -> Result<Uuid, DbErr> {
        self.order(txn, txn.scope().workspace(), person).await
    }

    /// Orders it in the workspace that somebody moves into, in the transaction of the move. It may have erased them
    /// before, and what comes along with the move names them again.
    pub async fn erase_moved(
        &self,
        txn: &Txn,
        to: WorkspaceId,
        person: OnePerson,
    ) -> Result<Uuid, DbErr> {
        self.order(txn, to, person).await
    }

    async fn order(
        &self,
        txn: &Txn,
        workspace: WorkspaceId,
        person: OnePerson,
    ) -> Result<Uuid, DbErr> {
        let id = self.cx.ids().next();
        let order = PersonErase {
            id,
            person,
            ordered_at: self.cx.now(),
        };
        self.cx.erases().place(txn, workspace, order).await?;
        Ok(id)
    }

    /// How far an order is. None: this workspace has no such order.
    pub async fn progress(
        &self,
        txn: &TenantTxn,
        order: Uuid,
    ) -> Result<Option<EraseProgress>, DbErr> {
        self.cx.erases().progress(txn, order).await
    }

    /// Writes what each module holds about this person into the sink, also what a module holds that is off. It takes as
    /// long as they need, so it belongs into a job. Where one fails there is no answer: a part of it would look whole.
    /// The answer names what is not in it, and whoever gives the data out says so.
    pub async fn export(
        &self,
        scope: &TenantScope,
        person: &OnePerson,
        sink: &mut dyn ExportSink,
    ) -> Result<Vec<ModuleErase>, PlanError> {
        let everyone = self.cx.directory().everyone().await?;
        let txn = self.cx.txn(scope).await?;
        let owners = TableOwners::read(&txn).await?;
        txn.commit().await?;
        let mut left_out = Vec::new();
        for module in &everyone {
            match about_people(module.module.as_ref(), &owners) {
                Some(AboutPeople::Plan(plan)) => {
                    let exported = module.export_person(plan.as_ref(), scope, person, sink);
                    let failed = |error| PlanError(format!("{}: {error}", module.module.id()));
                    exported.await.map_err(failed)?;
                    let look = plan.look_as_well();
                    left_out.extend(look.map(|look| module.is_not_asked(look)));
                }
                Some(AboutPeople::NotAsked(look)) => left_out.push(module.is_not_asked(look)),
                None => {}
            }
        }
        let sets = everyone.iter().filter_map(|one| one.module.migrations());
        let sets: Vec<_> = sets.collect();
        left_out.extend(
            owners
                .modules_apart_from(&sets)
                .into_iter()
                .map(not_in_build),
        );
        Ok(left_out)
    }
}

/// A module that has tables in this database and is not in this build. Nobody here knows more of it than how the names of
/// its tables start.
#[must_use]
pub fn not_in_build(module: String) -> ModuleErase {
    ModuleErase {
        title: module.clone(),
        module,
        state: EraseState::NotInBuild,
        look: None,
    }
}

impl Neighbour {
    /// This module, with where to look for what it cannot give out.
    fn is_not_asked(&self, look: &str) -> ModuleErase {
        ModuleErase {
            module: self.module.id().to_string(),
            title: self.module.manifest().title,
            state: EraseState::NotAsked(look.to_owned()),
            look: None,
        }
    }

    async fn export_person(
        &self,
        plan: &dyn PersonPlan,
        scope: &TenantScope,
        person: &OnePerson,
        sink: &mut dyn ExportSink,
    ) -> Result<(), PlanError> {
        let txn = self.cx.txn(scope).await?;
        plan.export_person(&self.cx, &txn, person, sink).await?;
        txn.commit().await?;
        Ok(())
    }
}

/// What a module that may hold something about people can do for an order.
#[derive(Clone)]
pub enum AboutPeople {
    /// It finds it.
    Plan(Arc<dyn PersonPlan>),
    /// It does not, and the sentence tells a person where to look.
    NotAsked(&'static str),
}

/// What a module does when somebody is erased. None: it holds nothing about people, or it never had tables in this
/// database.
#[must_use]
pub fn about_people(module: &dyn Module, owners: &TableOwners) -> Option<AboutPeople> {
    let tables = module.migrations()?;
    if !owners.have(&tables) {
        return None;
    }
    match module.data_plan()?.personal() {
        Personal::Held(plan) => Some(AboutPeople::Plan(plan)),
        Personal::NotAsked(because) => Some(AboutPeople::NotAsked(because)),
        Personal::Unsaid | Personal::Nothing(_) => None,
    }
}

/// What is wrong with what a module says about people: nothing at all, or without the words that explain it. Which
/// contracts it names does not matter, because names and addresses come in by other ways as well.
pub(crate) fn unsaid(module: &dyn Module) -> Option<String> {
    let problem = match module.data_plan()?.personal() {
        Personal::Unsaid => "its data plan does not say what it holds about people",
        Personal::Nothing(because) if because.trim().is_empty() => {
            "its data plan says that nothing is about people and not why"
        }
        Personal::NotAsked(look) if look.trim().is_empty() => {
            "its data plan cannot be asked about people and does not say where to look"
        }
        Personal::Nothing(_) | Personal::NotAsked(_) | Personal::Held(_) => return None,
    };
    Some(problem.to_owned())
}

impl From<Unavailable> for PlanError {
    fn from(error: Unavailable) -> Self {
        Self::new(error)
    }
}
