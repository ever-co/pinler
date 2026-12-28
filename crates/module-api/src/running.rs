// SPDX-License-Identifier: Apache-2.0
//! What works by itself in a project: a repeated search, a sender with mail in its queue, an automation.
//!
//! A module declares each sort of such work once, and answers for a project what runs, what comes next, what it did last
//! and what it cost this month. One list shows the work of all modules, one calendar its dates, and a person can pause a
//! line and let it go on. Whoever shows them asks with [`ModuleContext::running`].

use std::ops::Range;
use std::sync::Arc;

use ever_pinler_auth::Permits;
use ever_pinler_core::access::AccessRule;
use ever_pinler_core::async_trait;
use ever_pinler_core::name::{AreaId, DeclName, ModuleId};
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::record::RecordRef;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_http::ApiResult;
use ever_pinler_projects_api::ProjectId;
use futures_util::future::join_all;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::context::ModuleContext;
use crate::directory::Unavailable;
use crate::others::{Lines, Neighbour, in_time};

/// How many lines of one sort of work are shown for a project.
pub const MAX_RUNNING: usize = 100;

/// How many dates of one sort of work are shown at once.
pub const MAX_DATES: usize = 200;

/// Whether something works now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunState {
    /// It goes on by itself.
    Works,
    /// A person paused it.
    Paused,
    /// It stopped and waits for a person. The sentence says why.
    Stopped(String),
}

/// Whether a person can pause it from the list of what runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Switch {
    /// They can.
    Here,
    /// They cannot. The sentence says why, and what ends it: "Disconnect the account to stop it."
    Nowhere(String),
}

/// What it cost since the first of this month.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MonthCost {
    /// It never costs anything.
    Free,
    /// This many millionths of a US dollar.
    Micros(u64),
    /// Nobody measures it, or not all of it.
    NotMeasured,
}

/// Something that happens or happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    /// What, in a few words, such as "Sends 40 letters".
    pub what: String,
    /// When. Without a time it is not known yet.
    pub at: Option<OffsetDateTime>,
}

/// One thing that works by itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Running {
    /// Its id in the module.
    pub id: Uuid,
    /// What a person calls it.
    pub name: String,
    /// Its page, below the address of the project.
    pub address: String,
    /// Whether it works now.
    pub state: RunState,
    /// Whether it can be paused from the list.
    pub switch: Switch,
    /// What comes next.
    pub next: Option<Step>,
    /// What it did last.
    pub last: Option<Step>,
    /// What it cost this month.
    pub cost: MonthCost,
    /// The record it works for, such as the campaign an e-mail goes out in. A page can show the work of that one alone, and
    /// reads its name from its card.
    pub part_of: Option<RecordRef>,
}

/// How sure a date is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Certainty {
    /// It happened then.
    Happened,
    /// A plan says so.
    Planned,
    /// An estimate, shown with "about".
    About,
}

/// One line of the calendar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dated {
    /// When.
    pub at: OffsetDateTime,
    /// What, in a few words. Many of one sort on a day are one line, for each record they work for: "14 e-mails".
    pub what: String,
    /// Its page, below the address of the project.
    pub address: String,
    /// How sure it is.
    pub certainty: Certainty,
    /// The record it works for, as in [`Running::part_of`].
    pub part_of: Option<RecordRef>,
}

/// Reads and pauses one sort of work. It runs in the context of its own module.
#[async_trait]
pub trait RunsAlone: Send + Sync + 'static {
    /// What works in a project and this caller may see, up to [`MAX_RUNNING`]: what comes next first.
    async fn list(
        &self,
        cx: &ModuleContext,
        caller: &Principal,
        project: ProjectId,
    ) -> ApiResult<Vec<Running>>;

    /// What happened, is planned or expected in this span of time, up to [`MAX_DATES`], the earliest first. Work without
    /// dates gives none.
    async fn dates(
        &self,
        cx: &ModuleContext,
        caller: &Principal,
        project: ProjectId,
        between: Range<OffsetDateTime>,
    ) -> ApiResult<Vec<Dated>> {
        let _ = (cx, caller, project, between);
        Ok(Vec::new())
    }

    /// Pauses one, in the transaction of whoever asks. One that is paused already stays so. Work whose lines have no
    /// switch refuses.
    async fn pause(
        &self,
        cx: &ModuleContext,
        txn: &TenantTxn,
        caller: &Principal,
        id: Uuid,
    ) -> ApiResult<()> {
        let _ = (cx, txn, caller, id);
        Err(no_switch().into())
    }

    /// Lets one go on, in the transaction of whoever asks. A refusal says what is missing.
    async fn go_on(
        &self,
        cx: &ModuleContext,
        txn: &TenantTxn,
        caller: &Principal,
        id: Uuid,
    ) -> ApiResult<()> {
        let _ = (cx, txn, caller, id);
        Err(no_switch().into())
    }
}

fn no_switch() -> Problem {
    Problem::conflict("no_switch_here", "This cannot be paused here.")
}

/// A sort of work that goes on by itself.
#[derive(Clone)]
pub struct RunningDecl {
    /// Its name, which starts with the id of its module.
    pub name: DeclName,
    /// What a person reads above its lines.
    pub title: String,
    /// The area of the menu it belongs to.
    pub area: AreaId,
    /// Who may pause it and let it go on: the rule of the operation that does it on its own page.
    pub access: AccessRule,
    /// Reads and pauses it.
    pub work: Arc<dyn RunsAlone>,
}

impl std::fmt::Debug for RunningDecl {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "RunningDecl({})", self.name)
    }
}

/// What one sort of work answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkAnswer<T> {
    /// The module it belongs to.
    pub module: ModuleId,
    /// Its name.
    pub name: DeclName,
    /// What a person reads above its lines.
    pub title: String,
    /// The area of the menu it belongs to.
    pub area: AreaId,
    /// Who may pause a line and let it go on.
    pub access: AccessRule,
    /// Its lines, or why it could not be read. The reason goes to the log, and the page shows that this part is missing.
    pub answer: Result<Lines<T>, Unavailable>,
}

/// What works by itself in every module, from [`ModuleContext::running`].
#[derive(Debug, Clone, Copy)]
pub struct RunningWork<'a>(&'a ModuleContext);

impl ModuleContext {
    /// What works by itself in the modules of this installation.
    #[must_use]
    pub const fn running(&self) -> RunningWork<'_> {
        RunningWork(self)
    }
}

impl RunningWork<'_> {
    /// What works in a project, each sort by itself. All are asked at once, each has two seconds, and one that fails or is
    /// off stops no other.
    pub async fn list(
        self,
        caller: &Principal,
        project: ProjectId,
    ) -> Result<Vec<WorkAnswer<Running>>, Unavailable> {
        let neighbours = self.0.neighbours(&TenantScope::of(caller)).await?;
        let declared = declared(&neighbours);
        let mut asked = Vec::new();
        for (neighbour, decl) in &declared {
            let list = decl.work.list(&neighbour.cx, caller, project);
            asked.push(neighbour.read(list));
        }
        let answers = join_all(asked).await;
        Ok(answered(&declared, answers, MAX_RUNNING))
    }

    /// What stands in the calendar of a project in this span of time, asked in the same way.
    pub async fn dates(
        self,
        caller: &Principal,
        project: ProjectId,
        between: Range<OffsetDateTime>,
    ) -> Result<Vec<WorkAnswer<Dated>>, Unavailable> {
        let neighbours = self.0.neighbours(&TenantScope::of(caller)).await?;
        let declared = declared(&neighbours);
        let mut asked = Vec::new();
        for (neighbour, decl) in &declared {
            let work = &decl.work;
            let dates = work.dates(&neighbour.cx, caller, project, between.clone());
            asked.push(neighbour.read(dates));
        }
        let answers = join_all(asked).await;
        Ok(answered(&declared, answers, MAX_DATES))
    }

    /// Pauses one line, when its own page would let this caller do it.
    pub async fn pause(
        self,
        txn: &TenantTxn,
        permits: &Permits,
        caller: &Principal,
        work: &DeclName,
        id: Uuid,
    ) -> ApiResult<()> {
        let (neighbour, decl) = self.one(txn, work).await?;
        permits.may_call(&decl.access, true, Some(caller))?;
        in_time(decl.work.pause(&neighbour.cx, txn, caller, id)).await
    }

    /// Lets one line go on, when its own page would let this caller do it.
    pub async fn go_on(
        self,
        txn: &TenantTxn,
        permits: &Permits,
        caller: &Principal,
        work: &DeclName,
        id: Uuid,
    ) -> ApiResult<()> {
        let (neighbour, decl) = self.one(txn, work).await?;
        permits.may_call(&decl.access, true, Some(caller))?;
        in_time(decl.work.go_on(&neighbour.cx, txn, caller, id)).await
    }

    async fn one(
        self,
        txn: &TenantTxn,
        work: &DeclName,
    ) -> Result<(Neighbour, RunningDecl), Unavailable> {
        let neighbour = self.0.neighbour(txn.scope(), work.module()).await?;
        let mut declared = neighbour.module.running().into_iter();
        let decl = declared.find(|one| one.name == *work);
        let decl = decl.ok_or(Unavailable::NotInstalled)?;
        Ok((neighbour, decl))
    }
}

fn declared(neighbours: &[Neighbour]) -> Vec<(&Neighbour, RunningDecl)> {
    let mut declared = Vec::new();
    for neighbour in neighbours {
        let sorts = neighbour.module.running().into_iter();
        declared.extend(sorts.map(|decl| (neighbour, decl)));
    }
    declared
}

fn answered<T>(
    declared: &[(&Neighbour, RunningDecl)],
    answers: Vec<Result<Vec<T>, Unavailable>>,
    most: usize,
) -> Vec<WorkAnswer<T>> {
    let answers = declared.iter().zip(answers);
    let answers = answers.map(|((neighbour, decl), lines)| WorkAnswer {
        module: neighbour.module.id(),
        name: decl.name.clone(),
        title: decl.title.clone(),
        area: decl.area.clone(),
        access: decl.access.clone(),
        answer: lines.map(|lines| Lines::up_to(most, lines)),
    });
    answers.collect()
}
