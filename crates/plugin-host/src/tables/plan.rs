// SPDX-License-Identifier: Apache-2.0
//! What happens to the choices and accounts of a workspace, and to what it chose for its projects, when it is exported,
//! erased or moved. None of it is about a person: who changed something stands in the audit entries.

use std::collections::BTreeMap;
use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::TableName;
use ever_pinler_db::{DbErr, HostPlan, Txn, page_by, page_of};
use ever_pinler_vault::{Sealed, Vault};
use sea_orm::IntoActiveModel;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::OnConflict;
use serde_json::Value;

use super::accounts;
use super::parts::{self, Column, Entity, Model};
use super::projects;
use crate::account;

/// The plan for what workspaces saved about modules and plugins.
#[expect(
    missing_debug_implementations,
    reason = "it holds a service, not a value"
)]
pub struct PartsPlan(Arc<dyn Vault>);

impl PartsPlan {
    /// With the vault that sealed the accounts.
    #[must_use]
    pub fn new(vault: Arc<dyn Vault>) -> Self {
        Self(vault)
    }

    /// The account of a row as it opens in another workspace.
    fn sealed_for(&self, row: &Model, to: WorkspaceId) -> Option<Vec<u8>> {
        let sealed = row.sealed_account.clone()?;
        Some(self.resealed(sealed, WorkspaceId(row.workspace_id), to))
    }

    /// An account sealed in one workspace as it opens in another. One that does not open any more, because the sealing
    /// key was changed, stays as it is: there as here it is shown without its fields until somebody enters it again.
    fn resealed(&self, sealed: Vec<u8>, from: WorkspaceId, to: WorkspaceId) -> Vec<u8> {
        let (from, to) = (account::sealed_for(from), account::sealed_for(to));
        let again = self.0.reseal(&Sealed(sealed.clone()), &from, &to);
        again.map_or(sealed, |again| again.0)
    }

    /// The accounts beside the first one go along with their ids, which connections of the target may name. Where the
    /// target has an account with the same id, it keeps its own.
    async fn relocate_accounts(
        &self,
        txn: &Txn,
        from: WorkspaceId,
        to: WorkspaceId,
    ) -> Result<(), DbErr> {
        let of = |workspace: WorkspaceId| accounts::Column::WorkspaceId.eq(workspace.uuid());
        let moving = accounts::Entity::find()
            .filter(of(from))
            .all(txn.conn())
            .await?;
        accounts::Entity::delete_many()
            .filter(of(from))
            .exec(txn.conn())
            .await?;
        let key = [
            accounts::Column::WorkspaceId,
            accounts::Column::Part,
            accounts::Column::AccountId,
        ];
        for mut row in moving {
            row.sealed = self.resealed(row.sealed, from, to);
            row.workspace_id = to.uuid();
            let row = row.into_active_model().reset_all();
            let theirs = OnConflict::columns(key).do_nothing().to_owned();
            accounts::Entity::insert(row)
                .on_conflict(theirs)
                .exec_without_returning(txn.conn())
                .await?;
        }
        Ok(())
    }
}

#[async_trait]
impl HostPlan for PartsPlan {
    fn tables(&self) -> Vec<TableName> {
        let of_workspace = [parts::TABLE, accounts::TABLE].map(TableName::from_static);
        of_workspace.into_iter().chain(projects::tables()).collect()
    }

    /// Which parts are on and their settings, the names of the accounts beside the first one, and what was chosen for each
    /// project. An account leaves only its name and the day it was saved.
    async fn export(
        &self,
        txn: &Txn,
        table: &TableName,
        workspace: WorkspaceId,
        page: u64,
    ) -> Result<Vec<Value>, DbErr> {
        if let Some(key) = projects::key_of(table) {
            return page_by(txn, table, workspace, key, page).await;
        }
        let is_accounts = table.as_str() == accounts::TABLE;
        let (order, sealed) = if is_accounts {
            ("account_id", "sealed")
        } else {
            ("part", "sealed_account")
        };
        let mut rows = page_of(txn, table, workspace, order, page).await?;
        for row in rows.iter_mut().filter_map(Value::as_object_mut) {
            row.remove(sealed);
        }
        Ok(rows)
    }

    /// Where both workspaces chose something about a part, the target keeps its own choice, its own settings and its own
    /// account, and gets only what it does not have. What was chosen for a project goes along with it in the same way.
    async fn relocate(&self, txn: &Txn, from: WorkspaceId, to: WorkspaceId) -> Result<(), DbErr> {
        let of = |workspace: WorkspaceId| Column::WorkspaceId.eq(workspace.uuid());
        let there = Entity::find().filter(of(to)).all(txn.conn()).await?;
        let there = there.into_iter().map(|row| (row.part.clone(), row));
        let mut there: BTreeMap<String, Model> = there.collect();
        let moving = Entity::find().filter(of(from)).all(txn.conn()).await?;
        Entity::delete_many()
            .filter(of(from))
            .exec(txn.conn())
            .await?;
        for mut row in moving {
            row.sealed_account = self.sealed_for(&row, to);
            row.workspace_id = to.uuid();
            let Some(own) = there.remove(&row.part) else {
                let row = row.into_active_model().reset_all();
                Entity::insert(row)
                    .exec_without_returning(txn.conn())
                    .await?;
                continue;
            };
            let both = completed(own, row).into_active_model().reset_all();
            Entity::update(both).exec(txn.conn()).await?;
        }
        self.relocate_accounts(txn, from, to).await?;
        projects::relocate(txn, from, to).await
    }
}

/// The row of the target with what it lacks.
fn completed(own: Model, other: Model) -> Model {
    let has_account = own.sealed_account.is_some();
    let (sealed_account, account_saved_at) = if has_account {
        (own.sealed_account, own.account_saved_at)
    } else {
        (other.sealed_account, other.account_saved_at)
    };
    let settings = if own.settings.0.is_empty() {
        other.settings
    } else {
        own.settings
    };
    Model {
        is_on: own.is_on.or(other.is_on),
        settings,
        sealed_account,
        account_saved_at,
        ..own
    }
}
