// SPDX-License-Identifier: Apache-2.0
//! Erasing one person in every module.
//!
//! Each module works on its own: what one of them erased stays erased when the next one fails, and one that fails is asked
//! again later while the others go on. The same holds for one that panics, does not come back or never says that it is
//! done. A module that is switched off is asked like every other.

use std::collections::BTreeSet;
use std::fmt;
use std::panic::AssertUnwindSafe;
use std::sync::Arc;
use std::time::Duration;

use ever_pinler_core::async_trait;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::{DbErr, TableOwners, TenantTxn};
use ever_pinler_jobs::{IntervalTask, JobError, TaskHandler};
use ever_pinler_module_api::{
    AboutPeople, Erasing, ModuleContext, OnePerson, PersonPlan, PlanError, about_people,
};
use ever_pinler_plugin_host::{
    ERASES_TASK, ModuleState, OpenErase, finish_erase, note_module, open_erases,
};
use futures_util::FutureExt as _;
use time::OffsetDateTime;

use crate::LifeCycle;
use crate::orders::wait_after;

/// How long an order waits at most. A new one makes the task due at once.
const EVERY: Duration = Duration::from_mins(1);

/// The longest all open orders together may take. What is not done by then goes on in the next turn.
const LIMIT: Duration = Duration::from_hours(2);

/// When a module is asked once more. A request or a job that knew the person before the order may write a row after the
/// first time, and by then every one of them has ended. Somebody who is back in the project meanwhile is left alone.
const ONCE_MORE_AFTER: Duration = Duration::from_hours(24);

/// The task of the host that erases people in every module.
#[must_use]
pub fn erases_task(life: Arc<LifeCycle>) -> IntervalTask<()> {
    IntervalTask::new(ERASES_TASK, EVERY, FinishErases(life)).limit(LIMIT)
}

struct FinishErases(Arc<LifeCycle>);

#[async_trait]
impl TaskHandler<()> for FinishErases {
    async fn run(&self, (): &()) -> Result<(), JobError> {
        Ok(self.0.finish_person_erases().await?)
    }
}

/// How much of the time of a turn one module gets for one order. What it did until then is kept, and it goes on later.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EraseLimits {
    /// The longest it may take. A module that does not come back is left alone for the rest of the turn.
    pub time: Duration,
    /// How many steps it gets. One that always says that there is more would never end.
    pub steps: u32,
}

impl Default for EraseLimits {
    fn default() -> Self {
        Self {
            time: Duration::from_mins(10),
            steps: 1000,
        }
    }
}

/// One module that may hold something about people.
struct Holder<'a> {
    id: &'a str,
    context: &'a ModuleContext,
    about: AboutPeople,
}

impl LifeCycle {
    /// Goes on with every order to erase a person, the oldest first, in the modules that are due.
    pub async fn finish_person_erases(&self) -> Result<(), DbErr> {
        let txn = self.parts.owner.txn().await?;
        let open = open_erases(&txn).await?;
        let owners = TableOwners::read(&txn).await?;
        txn.commit().await?;
        // Nobody in this build knows what these hold about somebody, so an order stays open for a build that does.
        let strangers = owners.modules_apart_from(&self.parts.sets);
        let holders = self.holders(&owners);
        let mut stuck = BTreeSet::new();
        for erase in open {
            let mut is_over = strangers.is_empty();
            for holder in &holders {
                is_over &= self.erase_in(&erase, holder, &holders, &mut stuck).await?;
            }
            if is_over {
                self.finish_erase_of(&erase).await?;
            }
        }
        Ok(())
    }

    /// Those that may hold something about people, each before the ones it requires, as when a workspace is erased.
    fn holders(&self, owners: &TableOwners) -> Vec<Holder<'_>> {
        let modules = self.parts.host.every_module();
        let holders = modules.filter_map(|(module, context)| {
            let about = about_people(module.module.as_ref(), owners)?;
            let id = module.id.as_str();
            Some(Holder { id, context, about })
        });
        let mut holders: Vec<_> = holders.collect();
        holders.reverse();
        holders
    }

    /// Whether nothing is left to do in this module.
    async fn erase_in<'a>(
        &self,
        erase: &OpenErase,
        holder: &Holder<'a>,
        everyone: &[Holder<'a>],
        stuck: &mut BTreeSet<&'a str>,
    ) -> Result<bool, DbErr> {
        let before = erase.modules.get(holder.id);
        let plan = match &holder.about {
            AboutPeople::Plan(plan) => plan,
            AboutPeople::NotAsked(look) => {
                if before.is_none_or(|before| !before.is_over) {
                    let state = ModuleState::not_asked(look);
                    self.note(erase, holder.id, state).await?;
                }
                return Ok(true);
            }
        };
        // A build before this one could not ask it. This one can.
        let before = before.filter(|before| !before.was_not_asked());
        let before = ModuleState {
            look: plan.look_as_well().map(str::to_owned),
            ..before.cloned().unwrap_or_default()
        };
        let now = self.parts.clock.now();
        if before.is_over {
            return Ok(true);
        }
        let is_due = before.next_at.is_none_or(|next_at| next_at <= now);
        if !is_due || stuck.contains(holder.id) {
            return Ok(false);
        }
        let work = Work {
            erase,
            holder,
            plan: plan.as_ref(),
            everyone,
            before: &before,
            now,
        };
        let failure = match work.finish(self.limits).await {
            Ok(is_over) => return Ok(is_over),
            Err(failure) => failure,
        };
        if failure == Failure::Stuck {
            stuck.insert(holder.id);
        }
        let (order, module) = (erase.id, holder.id);
        tracing::error!(%order, module, error = %failure, "a person could not be erased in this module");
        let next_at = self.parts.clock.now() + wait_after(before.failed);
        let failed = ModuleState {
            failed: before.failed.saturating_add(1),
            problem: Some(failure.to_string()),
            next_at: Some(next_at),
            ..before
        };
        self.note(erase, holder.id, failed).await?;
        Ok(false)
    }

    async fn note(&self, erase: &OpenErase, module: &str, state: ModuleState) -> Result<(), DbErr> {
        let txn = self.parts.owner.txn().await?;
        note_module(&txn, erase, module, state).await?;
        txn.commit().await
    }

    async fn finish_erase_of(&self, erase: &OpenErase) -> Result<(), DbErr> {
        let txn = self.parts.owner.txn().await?;
        finish_erase(&txn, erase, self.parts.clock.now()).await?;
        txn.commit().await
    }
}

/// Why a module did not finish. It is asked again later, and the others go on.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Failure {
    Plan(String),
    Panicked,
    Stuck,
    Endless,
}

impl fmt::Display for Failure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Plan(problem) => problem,
            Self::Panicked => "it panicked",
            Self::Stuck => "it did not end in its time",
            Self::Endless => "it is not done after all of its steps",
        })
    }
}

/// One order in one module.
struct Work<'a> {
    erase: &'a OpenErase,
    holder: &'a Holder<'a>,
    plan: &'a dyn PersonPlan,
    /// Every module that may hold something about people. One of them keeps the people.
    everyone: &'a [Holder<'a>],
    before: &'a ModuleState,
    now: OffsetDateTime,
}

impl Work<'_> {
    /// Asks the module until it is done, first for what it keeps outside of the database. The answer says whether that was
    /// the last time.
    async fn finish(&self, limits: EraseLimits) -> Result<bool, Failure> {
        let steps = AssertUnwindSafe(self.steps(limits.steps)).catch_unwind();
        let steps = tokio::time::timeout(limits.time, steps).await;
        let steps = steps.map_err(|_| Failure::Stuck)?;
        steps.map_err(|_| Failure::Panicked)?
    }

    async fn steps(&self, limit: u32) -> Result<bool, Failure> {
        let failed = |error: PlanError| Failure::Plan(error.to_string());
        let mut outside = Erasing::More;
        for _ in 0..limit {
            if outside == Erasing::More {
                outside = self.outside().await.map_err(failed)?;
            } else if let Some(is_over) = self.rows().await.map_err(failed)? {
                return Ok(is_over);
            }
        }
        Err(Failure::Endless)
    }

    /// One step outside of the database. No transaction is open meanwhile.
    async fn outside(&self) -> Result<Erasing, PlanError> {
        let context = self.holder.context;
        let scope = TenantScope::for_workspace(self.erase.workspace);
        let txn = context.txn(&scope).await?;
        let (person, _) = self.person(&txn).await?;
        txn.commit().await?;
        self.plan.erase_outside(context, &scope, &person).await
    }

    /// One step in the database. It is kept, and with the last one that it was the last.
    async fn rows(&self) -> Result<Option<bool>, PlanError> {
        let Holder { id, context, .. } = self.holder;
        let scope = TenantScope::for_workspace(self.erase.workspace);
        let txn = context.txn(&scope).await?;
        let (person, is_back) = self.person(&txn).await?;
        let step = self.plan.erase_person(context, &txn, &person).await?;
        if step == Erasing::More {
            txn.commit().await?;
            return Ok(None);
        }
        let after = self.after(is_back);
        let is_over = after.is_over;
        note_module(&txn, self.erase, id, after).await?;
        txn.commit().await?;
        Ok(Some(is_over))
    }

    /// Who is erased, and whether they are back in the project of the order. When they are, only what is older than the
    /// order goes. When they are not, they can come back while this step works, so what is newer than the step stays.
    async fn person(&self, txn: &TenantTxn) -> Result<(OnePerson, bool), PlanError> {
        let person = &self.erase.person;
        if person.project.is_none() {
            return Ok((person.clone(), false));
        }
        let began = self.holder.context.now();
        let mut is_back = false;
        for one in self.everyone {
            if let AboutPeople::Plan(plan) = &one.about {
                is_back |= plan.is_back(one.context, txn, person).await?;
            }
        }
        let before = if is_back {
            self.erase.ordered_at
        } else {
            began
        };
        let person = OnePerson {
            before: Some(before),
            ..person.clone()
        };
        Ok((person, is_back))
    }

    /// How far a module is after it erased everything. It is asked once more, unless the person is back: whatever is
    /// written about them from then on is meant to stay.
    fn after(&self, is_back: bool) -> ModuleState {
        let is_over = self.before.gone_at.is_some() || is_back;
        ModuleState {
            gone_at: self.before.gone_at.or(Some(self.now)),
            is_over,
            next_at: (!is_over).then(|| self.now + ONCE_MORE_AFTER),
            look: self.before.look.clone(),
            ..ModuleState::default()
        }
    }
}
