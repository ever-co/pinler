// SPDX-License-Identifier: Apache-2.0
//! The table of request keys with the answers they got.

use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::TableName;
use ever_pinler_db::{
    DbErr, HostPlan, MigrationSet, TableDecl, TenantTxn, Txn, create_workspace_table, move_rows,
};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{ExprTrait as _, Index, OnConflict, Query, Table};
use sea_orm::{ActiveValue, TryInsertResult};
use sea_orm_migration::schema::{
    small_integer_null, text, text_null, timestamp_with_time_zone, var_binary,
};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};
use time::OffsetDateTime;

use crate::once::KeyedCall;

const TABLE: &str = "host_request_keys";

#[expect(
    unreachable_pub,
    reason = "the macro of the entity writes public types beside these"
)]
mod row {
    use sea_orm::entity::prelude::*;
    use time::OffsetDateTime;

    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "host_request_keys")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub workspace_id: Uuid,
        #[sea_orm(primary_key, auto_increment = false)]
        pub operation: String,
        #[sea_orm(primary_key, auto_increment = false)]
        pub key: String,
        pub digest: Vec<u8>,
        pub status: Option<i16>,
        pub answer: Option<String>,
        pub created_at: OffsetDateTime,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

/// What was kept of the first request with a key.
#[derive(Debug)]
pub(crate) struct Kept {
    pub digest: Vec<u8>,
    pub answer: Option<(u16, String)>,
}

/// Claims a key for the running transaction. False: it was used before. Where another transaction has just claimed it,
/// this waits until that one ends.
pub(crate) async fn claim(
    txn: &TenantTxn,
    call: &KeyedCall,
    now: OffsetDateTime,
) -> Result<bool, DbErr> {
    let claimed = row::ActiveModel {
        workspace_id: ActiveValue::Set(txn.scope().workspace().uuid()),
        operation: ActiveValue::Set(call.operation.clone()),
        key: ActiveValue::Set(call.key.clone()),
        digest: ActiveValue::Set(call.digest.clone()),
        status: ActiveValue::Set(None),
        answer: ActiveValue::Set(None),
        created_at: ActiveValue::Set(now),
    };
    let inserted = row::Entity::insert(claimed)
        .on_conflict(OnConflict::new().do_nothing().to_owned())
        .try_insert()
        .exec_without_returning(txn.conn())
        .await?;
    Ok(matches!(inserted, TryInsertResult::Inserted(1)))
}

/// What the first request with this key asked for and got.
pub(crate) async fn find(txn: &TenantTxn, call: &KeyedCall) -> Result<Option<Kept>, DbErr> {
    let found = row::Entity::find_by_id(id_of(txn, call))
        .one(txn.conn())
        .await?;
    Ok(found.map(|row| Kept {
        digest: row.digest,
        answer: row
            .status
            .and_then(|status| u16::try_from(status).ok())
            .zip(row.answer),
    }))
}

/// Writes the answer beside the key.
pub(crate) async fn keep(
    txn: &TenantTxn,
    call: &KeyedCall,
    status: u16,
    answer: String,
) -> Result<(), DbErr> {
    let (workspace_id, operation, key) = id_of(txn, call);
    let kept = row::ActiveModel {
        workspace_id: ActiveValue::Unchanged(workspace_id),
        operation: ActiveValue::Unchanged(operation),
        key: ActiveValue::Unchanged(key),
        status: ActiveValue::Set(i16::try_from(status).ok()),
        answer: ActiveValue::Set(Some(answer)),
        ..Default::default()
    };
    row::Entity::update(kept).exec(txn.conn()).await.map(drop)
}

fn id_of(txn: &TenantTxn, call: &KeyedCall) -> (Uuid, String, String) {
    let workspace = txn.scope().workspace().uuid();
    (workspace, call.operation.clone(), call.key.clone())
}

/// Forgets the keys that came before a moment, of every workspace, and says how many. A request that is sent again after
/// that counts as a new one, so a month is a good time to keep them.
pub async fn forget_request_keys(txn: &Txn, before: OffsetDateTime) -> Result<u64, DbErr> {
    let forgotten = row::Entity::delete_many()
        .filter(row::Column::CreatedAt.lt(before))
        .exec(txn.conn())
        .await?;
    Ok(forgotten.rows_affected)
}

/// The migrations of the table.
#[must_use]
pub fn request_key_migrations() -> MigrationSet {
    let table = TableDecl::workspace(TableName::from_static(TABLE)).entity(row::Entity);
    MigrationSet::of_host(
        "request_keys",
        || vec![Box::new(CreateRequestKeys)],
        vec![table],
    )
}

/// What happens to the keys when their workspace is exported, erased or moved.
#[derive(Debug, Clone, Copy, Default)]
pub struct RequestKeysPlan;

#[async_trait::async_trait]
impl HostPlan for RequestKeysPlan {
    fn tables(&self) -> Vec<TableName> {
        vec![TableName::from_static(TABLE)]
    }

    /// Nothing: a row repeats an answer somebody got already.
    async fn export(
        &self,
        _: &Txn,
        _: &TableName,
        _: WorkspaceId,
        _: u64,
    ) -> Result<Vec<Json>, DbErr> {
        Ok(Vec::new())
    }

    /// A request that is sent again after the move still gets its answer. Where both workspaces have a key, the target
    /// keeps its own.
    async fn relocate(&self, txn: &Txn, from: WorkspaceId, to: WorkspaceId) -> Result<(), DbErr> {
        let of_target = Query::select()
            .columns([row::Column::Operation, row::Column::Key])
            .from(row::Entity)
            .and_where(row::Column::WorkspaceId.eq(to.uuid()))
            .to_owned();
        let call = Expr::tuple([
            Expr::col(row::Column::Operation),
            Expr::col(row::Column::Key),
        ]);
        row::Entity::delete_many()
            .filter(row::Column::WorkspaceId.eq(from.uuid()))
            .filter(call.in_subquery(of_target))
            .exec(txn.conn())
            .await?;
        move_rows(txn, &TableName::from_static(TABLE), from, to).await
    }
}

struct CreateRequestKeys;

impl MigrationName for CreateRequestKeys {
    fn name(&self) -> &'static str {
        "m0001_request_keys"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateRequestKeys {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let keys = Table::create()
            .table(row::Entity)
            .col(text(row::Column::Operation))
            .col(text(row::Column::Key))
            .col(var_binary(row::Column::Digest, 32))
            .col(small_integer_null(row::Column::Status))
            .col(text_null(row::Column::Answer))
            .col(timestamp_with_time_zone(row::Column::CreatedAt))
            .primary_key(
                Index::create()
                    .col(row::Column::WorkspaceId)
                    .col(row::Column::Operation)
                    .col(row::Column::Key),
            )
            .to_owned();
        create_workspace_table(manager, keys).await?;
        let by_age = Index::create()
            .name("host_request_keys_by_age")
            .table(row::Entity)
            .col(row::Column::CreatedAt)
            .to_owned();
        manager.create_index(by_age).await
    }
}
