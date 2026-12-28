// SPDX-License-Identifier: Apache-2.0
//! The people the module of a test wants to have erased in every module.

use std::sync::Mutex;

use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_db::{DbErr, TenantTxn, Txn};
use uuid::Uuid;

use super::locked;
use crate::personal::{EraseProgress, ModuleErase, PersonErase, PersonErases};

/// The orders in memory. Nobody carries them out: the test says how far they are.
#[derive(Default)]
pub(super) struct Erases {
    placed: Mutex<Vec<(WorkspaceId, PersonErase)>>,
    modules: Mutex<Vec<ModuleErase>>,
}

impl Erases {
    pub(super) fn orders(&self) -> Vec<PersonErase> {
        let placed = locked(&self.placed);
        placed.iter().map(|(_, order)| order.clone()).collect()
    }

    pub(super) fn are(&self, modules: Vec<ModuleErase>) {
        *locked(&self.modules) = modules;
    }
}

#[async_trait]
impl PersonErases for Erases {
    async fn place(
        &self,
        _: &Txn,
        workspace: WorkspaceId,
        order: PersonErase,
    ) -> Result<(), DbErr> {
        locked(&self.placed).push((workspace, order));
        Ok(())
    }

    async fn progress(&self, txn: &TenantTxn, id: Uuid) -> Result<Option<EraseProgress>, DbErr> {
        let workspace = txn.scope().workspace();
        let placed = locked(&self.placed);
        let mut placed = placed.iter();
        let order = placed.find(|(whose, order)| *whose == workspace && order.id == id);
        Ok(order.map(|(_, order)| EraseProgress {
            ordered_at: order.ordered_at,
            modules: locked(&self.modules).clone(),
        }))
    }
}
