// SPDX-License-Identifier: Apache-2.0
//! The markets and engines of a project.

use ever_pinler_core::id::IdGenerator;
use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::Expr;
use sea_orm::{QueryOrder, QuerySelect};
use time::OffsetDateTime;

use crate::domain::markets::Market;
use crate::tables::kinds::EngineKind;
use crate::tables::setup::{engine, market, prompt};

/// What a save needs beside its rows.
pub(crate) struct Writer<'a> {
    pub(crate) txn: &'a TenantTxn,
    pub(crate) ids: &'a dyn IdGenerator,
    pub(crate) now: OffsetDateTime,
    pub(crate) project: Uuid,
}

/// An engine as a person saves it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EngineWrite {
    pub(crate) key: String,
    pub(crate) plugin: String,
    pub(crate) kind: EngineKind,
    pub(crate) samples_per_day: i32,
    pub(crate) enabled: bool,
    /// What one scheduled sample costs with the judge's reading, as priced now.
    pub(crate) sample_micros: Option<i64>,
    /// Its route has a slow, cheaper mode.
    pub(crate) slow: bool,
}

impl Writer<'_> {
    fn workspace(&self) -> Uuid {
        self.txn.scope().workspace().uuid()
    }

    /// Puts these markets in place of the ones there were.
    pub(crate) async fn save_markets(&self, markets: Vec<Market>) -> Result<(), DbErr> {
        let conn = self.txn.conn();
        market::Entity::delete_many()
            .filter(market::Column::ProjectId.eq(self.project))
            .exec(conn)
            .await?;
        for one in markets {
            let row = market::ActiveModel {
                id: Set(self.ids.next()),
                workspace_id: Set(self.workspace()),
                project_id: Set(self.project),
                country: Set(one.country),
                language: Set(one.language),
                is_default: Set(one.is_default),
                created_at: Set(self.now),
                updated_at: Set(self.now),
            };
            row.insert(conn).await?;
        }
        Ok(())
    }

    /// Saves these engines by their key. An engine of the project that is not among them is turned off, never removed:
    /// its answers stay. An engine turned off is no longer late.
    pub(crate) async fn save_engines(&self, engines: Vec<EngineWrite>) -> Result<(), DbErr> {
        let conn = self.txn.conn();
        let keys: Vec<String> = engines.iter().map(|one| one.key.clone()).collect();
        engine::Entity::update_many()
            .col_expr(engine::Column::Enabled, Expr::value(false))
            .col_expr(
                engine::Column::LateSince,
                Expr::value(None::<OffsetDateTime>),
            )
            .col_expr(engine::Column::UpdatedAt, Expr::value(self.now))
            .filter(engine::Column::ProjectId.eq(self.project))
            .filter(engine::Column::EngineKey.is_not_in(keys))
            .exec(conn)
            .await?;
        for one in engines {
            let found = engine::Entity::find()
                .filter(engine::Column::ProjectId.eq(self.project))
                .filter(engine::Column::EngineKey.eq(one.key.clone()))
                .one(conn)
                .await?;
            let is_new = found.is_none();
            let mut row = found.map_or_else(
                || engine::ActiveModel {
                    id: Set(self.ids.next()),
                    workspace_id: Set(self.workspace()),
                    project_id: Set(self.project),
                    engine_key: Set(one.key.clone()),
                    connection_id: Set(None),
                    paused_until: Set(None),
                    created_at: Set(self.now),
                    ..Default::default()
                },
                engine::ActiveModel::from,
            );
            row.plugin_id = Set(one.plugin);
            row.kind = Set(one.kind);
            row.samples_per_day = Set(one.samples_per_day);
            if !one.enabled {
                row.late_since = Set(None);
            }
            row.enabled = Set(one.enabled);
            row.imported = Set(false);
            row.sample_micros = Set(one.sample_micros);
            row.slow = Set(one.slow);
            row.updated_at = Set(self.now);
            if is_new {
                row.insert(conn).await?;
            } else {
                row.update(conn).await?;
            }
        }
        Ok(())
    }
}

/// The markets of a project, the default first.
pub(crate) async fn markets_of(
    txn: &TenantTxn,
    project: Uuid,
) -> Result<Vec<market::Model>, DbErr> {
    market::Entity::find()
        .filter(market::Column::ProjectId.eq(project))
        .order_by_desc(market::Column::IsDefault)
        .order_by_asc(market::Column::CreatedAt)
        .order_by_asc(market::Column::Id)
        .all(txn.conn())
        .await
}

/// The engines of a project in the order they were added.
pub(crate) async fn engines_of(
    txn: &TenantTxn,
    project: Uuid,
) -> Result<Vec<engine::Model>, DbErr> {
    engine::Entity::find()
        .filter(engine::Column::ProjectId.eq(project))
        .order_by_asc(engine::Column::CreatedAt)
        .order_by_asc(engine::Column::Id)
        .all(txn.conn())
        .await
}

/// Sets since when an engine is late, or none when it is on time.
pub(crate) async fn set_late(
    txn: &TenantTxn,
    engine: Uuid,
    since: Option<OffsetDateTime>,
) -> Result<(), DbErr> {
    engine::Entity::update_many()
        .col_expr(engine::Column::LateSince, Expr::value(since))
        .filter(engine::Column::Id.eq(engine))
        .exec(txn.conn())
        .await?;
    Ok(())
}

/// Notes that this ceiling paused the checks of the project in this month. True: the project was not told of it yet,
/// in this month, at this ceiling or a higher one.
pub(crate) async fn tell_ceiling(
    txn: &TenantTxn,
    project: Uuid,
    month: &str,
    ceiling: u64,
) -> Result<bool, DbErr> {
    let ceiling = i64::try_from(ceiling).unwrap_or(i64::MAX);
    let told = ceiling_told(txn, project, month).await?;
    if told.is_some_and(|told| told >= ceiling) {
        return Ok(false);
    }
    engine::Entity::update_many()
        .col_expr(engine::Column::CeilingTold, Expr::value(month))
        .col_expr(engine::Column::CeilingToldMicros, Expr::value(ceiling))
        .filter(engine::Column::ProjectId.eq(project))
        .exec(txn.conn())
        .await?;
    Ok(true)
}

/// The ceiling that paused the checks of the project in this month, when one did.
pub(crate) async fn ceiling_told(
    txn: &TenantTxn,
    project: Uuid,
    month: &str,
) -> Result<Option<i64>, DbErr> {
    let told: Option<Option<i64>> = engine::Entity::find()
        .select_only()
        .column_as(engine::Column::CeilingToldMicros.max(), "told")
        .filter(engine::Column::ProjectId.eq(project))
        .filter(engine::Column::CeilingTold.eq(month))
        .into_tuple()
        .one(txn.conn())
        .await?;
    Ok(told.flatten())
}

/// How many prompts of a project are asked.
pub(crate) async fn prompts_asked(txn: &TenantTxn, project: Uuid) -> Result<u64, DbErr> {
    prompt::Entity::find()
        .filter(prompt::Column::ProjectId.eq(project))
        .filter(prompt::Column::Enabled.eq(true))
        .count(txn.conn())
        .await
}
