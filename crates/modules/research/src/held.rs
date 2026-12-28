// SPDX-License-Identifier: Apache-2.0
//! What a supplier answered, while the recommendation rules are asked about it.

use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_research_provider_api::RunResult;
use sea_orm::{ActiveValue, ColumnTrait as _, EntityTrait as _, QueryFilter as _};
use uuid::Uuid;

use crate::tables::held::{ActiveModel, Column, Entity};

fn no_json(error: &serde_json::Error) -> DbErr {
    DbErr::Custom(format!("a held result that is no JSON: {error}"))
}

/// Holds the answer for a run. A run is asked once, so it has no other one.
pub(crate) async fn keep(txn: &TenantTxn, run: Uuid, result: &RunResult) -> Result<(), DbErr> {
    let row = ActiveModel {
        workspace_id: ActiveValue::Set(txn.scope().workspace().uuid()),
        id: ActiveValue::Set(run),
        result: ActiveValue::Set(serde_json::to_value(result).map_err(|error| no_json(&error))?),
    };
    Entity::insert(row)
        .exec_without_returning(txn.conn())
        .await?;
    Ok(())
}

/// The answer that is held for a run.
pub(crate) async fn find(txn: &TenantTxn, run: Uuid) -> Result<Option<RunResult>, DbErr> {
    let row = Entity::find()
        .filter(Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(Column::Id.eq(run))
        .one(txn.conn())
        .await?;
    row.map(|row| serde_json::from_value(row.result).map_err(|error| no_json(&error)))
        .transpose()
}

/// Lets go of it, in the transaction that ends the run.
pub(crate) async fn forget(txn: &TenantTxn, run: Uuid) -> Result<(), DbErr> {
    Entity::delete_many()
        .filter(Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(Column::Id.eq(run))
        .exec(txn.conn())
        .await?;
    Ok(())
}
