// SPDX-License-Identifier: Apache-2.0
//! The people who are erased in every module, as the module that keeps the people works with them.

use std::collections::BTreeMap;
use std::sync::{Arc, Weak};

use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::TableName;
use ever_pinler_db::{DbErr, HostPlan, MigrationSet, TableOwners, TenantTxn, Txn};
use ever_pinler_jobs::{HOST, make_due};
use ever_pinler_module_api::{
    AboutPeople, EraseProgress, EraseState, ModuleErase, PersonErase, PersonErases, about_people,
    not_in_build,
};
use serde_json::Value;
use uuid::Uuid;

use crate::host::Core;
use crate::tables::erase_modules::{self, ModuleState};
use crate::tables::erases::{self, ERASES_TASK};

/// The erases as a module holds them. It does not keep the host alive.
pub(crate) struct ErasesLink(pub(crate) Weak<Core>);

impl ErasesLink {
    fn core(&self) -> Result<Arc<Core>, DbErr> {
        let core = self.0.upgrade();
        core.ok_or_else(|| DbErr::Custom("the server stops".to_owned()))
    }
}

#[async_trait]
impl PersonErases for ErasesLink {
    async fn place(
        &self,
        txn: &Txn,
        workspace: WorkspaceId,
        order: PersonErase,
    ) -> Result<(), DbErr> {
        let now = order.ordered_at;
        erases::place(txn, workspace, order).await?;
        make_due(txn, &HOST, &ERASES_TASK, now).await
    }

    async fn progress(&self, txn: &TenantTxn, id: Uuid) -> Result<Option<EraseProgress>, DbErr> {
        let Some(order) = erases::one(txn, id).await? else {
            return Ok(None);
        };
        let states = erase_modules::of(txn, txn.scope().workspace(), id).await?;
        let modules = if order.done_at.is_some() {
            self.core()?.asked(states)
        } else {
            let owners = TableOwners::read(txn).await?;
            self.core()?.asked_or_waiting(states, &owners)
        };
        Ok(Some(EraseProgress {
            ordered_at: order.ordered_at,
            modules,
        }))
    }
}

impl Core {
    /// The modules that erased somebody, in the order in which they were asked, and those that could not be asked then.
    fn asked(&self, mut states: BTreeMap<String, ModuleState>) -> Vec<ModuleErase> {
        states.retain(|_, state| state.gone_at.is_some() || state.was_not_asked());
        self.in_order(states)
    }

    /// Those that were asked with those that will be, and what is not in this build and has tables here.
    fn asked_or_waiting(
        &self,
        mut states: BTreeMap<String, ModuleState>,
        owners: &TableOwners,
    ) -> Vec<ModuleErase> {
        for module in self.installation.every_module() {
            let state = match about_people(module.module.as_ref(), owners) {
                Some(AboutPeople::Plan(plan)) => ModuleState {
                    look: plan.look_as_well().map(str::to_owned),
                    ..ModuleState::default()
                },
                Some(AboutPeople::NotAsked(look)) => ModuleState::not_asked(look),
                None => continue,
            };
            states.entry(module.id.to_string()).or_insert(state);
        }
        let mut modules = self.in_order(states);
        let sets = self.installation.every_module();
        let sets: Vec<MigrationSet> = sets.filter_map(|one| one.module.migrations()).collect();
        let strangers = owners.modules_apart_from(&sets);
        modules.extend(strangers.into_iter().map(not_in_build));
        modules
    }

    /// Each before the ones it requires. What was asked and is not in this build any more comes last.
    fn in_order(&self, mut states: BTreeMap<String, ModuleState>) -> Vec<ModuleErase> {
        let known = self.installation.every_module().rev();
        let known = known.filter_map(|module| {
            let state = states.remove(module.id.as_str())?;
            Some(state.of(module.id.to_string(), module.manifest.title.clone()))
        });
        let mut modules: Vec<_> = known.collect();
        let unknown = states.into_iter();
        modules.extend(unknown.map(|(module, state)| state.of(module.clone(), module)));
        modules
    }
}

impl ModuleState {
    /// As a page shows it for this module. Why it failed is for the log.
    fn of(mut self, module: String, title: String) -> ModuleErase {
        let state = if self.was_not_asked() {
            EraseState::NotAsked(self.look.take().unwrap_or_default())
        } else {
            self.shown()
        };
        ModuleErase {
            module,
            title,
            state,
            look: self.look,
        }
    }

    const fn shown(&self) -> EraseState {
        match (self.gone_at, self.next_at) {
            (Some(at), Some(again_at)) => EraseState::GoneOnce { at, again_at },
            (Some(at), None) => EraseState::Gone(at),
            (None, Some(next_at)) => EraseState::TriedAgain(next_at),
            (None, None) => EraseState::Waits,
        }
    }
}

/// The plan for the orders to erase people. They go with their workspace, and an export leaves them out: they only say
/// what the host still has to do.
#[derive(Debug, Clone, Copy, Default)]
pub struct ErasesPlan;

#[async_trait]
impl HostPlan for ErasesPlan {
    fn tables(&self) -> Vec<TableName> {
        [erases::TABLE, erase_modules::TABLE]
            .map(TableName::from_static)
            .into()
    }

    async fn export(
        &self,
        _: &Txn,
        _: &TableName,
        _: WorkspaceId,
        _: u64,
    ) -> Result<Vec<Value>, DbErr> {
        Ok(Vec::new())
    }
}
