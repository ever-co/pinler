// SPDX-License-Identifier: Apache-2.0
//! How often the tools that spend the operator's money ran on a day, all servers of the installation together. Nothing
//! is known here of who ran them.

use ever_pinler_core::name::TableName;
use ever_pinler_db::{DbErr, NoPolicy, TableDecl, Txn};
use sea_orm::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Check, ExprTrait as _, OnConflict, Table};
use sea_orm_migration::schema::{date, integer, text};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};
use time::{Date, Duration, OffsetDateTime, UtcOffset};

const TABLE: &str = "public_tools_daily";

pub(crate) fn declared() -> Vec<TableDecl> {
    let why = "The total of a day is one number for the whole installation.";
    let table = TableName::from_static(TABLE);
    vec![TableDecl::listed(table, NoPolicy::Installation, why).entity(day::Entity)]
}

pub(crate) fn migrations() -> Vec<Box<dyn MigrationTrait>> {
    vec![Box::new(CreateDaily)]
}

/// What the money is spent on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum Spent {
    /// The writing model.
    #[sea_orm(string_value = "model")]
    Model,
    /// The keyword supplier.
    #[sea_orm(string_value = "keywords")]
    Keywords,
}

/// The calls of one day.
pub(crate) mod day {
    use sea_orm::entity::prelude::*;
    use time::Date;

    use super::Spent;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "public_tools_daily")]
    pub(crate) struct Model {
        /// The day in UTC.
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) day: Date,
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) kind: Spent,
        pub(crate) used: i32,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

struct CreateDaily;

impl MigrationName for CreateDaily {
    fn name(&self) -> &'static str {
        "m0001_daily"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateDaily {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let mut table = Table::create();
        table
            .table(TABLE)
            .col(date("day"))
            .col(text("kind"))
            .col(integer("used"))
            .check(Check::named(
                "public_tools_daily_kind",
                Expr::col("kind").is_in(["model", "keywords"]),
            ))
            .check(Check::named(
                "public_tools_daily_used",
                Expr::col("used").gt(0),
            ))
            .primary_key(sea_orm::sea_query::Index::create().col("day").col("kind"));
        manager.create_table(table).await
    }
}

/// Counts one call of the day, unless `most` of them were made. It is one statement, so two servers that count at the
/// same moment never let one call too many through.
pub(crate) async fn count(
    txn: &Txn,
    kind: Spent,
    most: i32,
    now: OffsetDateTime,
) -> Result<bool, DbErr> {
    if most < 1 {
        return Ok(false);
    }
    let first = day::ActiveModel {
        day: Set(day_of(now)),
        kind: Set(kind),
        used: Set(1),
    };
    let used = || Expr::col((day::Entity, day::Column::Used));
    let next = OnConflict::columns([day::Column::Day, day::Column::Kind])
        .value(day::Column::Used, used().add(1))
        .action_and_where(used().lt(most))
        .to_owned();
    let counted = day::Entity::insert(first)
        .on_conflict(next)
        .exec_without_returning(txn.conn())
        .await?;
    Ok(counted == 1)
}

fn day_of(now: OffsetDateTime) -> Date {
    now.to_offset(UtcOffset::UTC).date()
}

/// When the next day begins.
pub(crate) fn tomorrow(now: OffsetDateTime) -> OffsetDateTime {
    let midnight = day_of(now).midnight().assume_utc();
    midnight + Duration::DAY
}

#[cfg(test)]
pub(crate) mod tests {
    use std::pin::pin;

    use ever_pinler_db::Db;
    use ever_pinler_db::testing::TestDatabase;
    use ever_pinler_test_utils::TEST_NOW;
    use sea_orm::sea_query::{Func, Query};

    use super::*;

    /// Returns once a server of this database waits for a row that another one holds.
    pub(crate) async fn somebody_waits_for_a_row(db: &Db) {
        let waiting = Query::select()
            .expr(Expr::col("pid"))
            .from("pg_stat_activity")
            .and_where(Expr::col("datname").eq(Func::cust("current_database")))
            .and_where(Expr::col("wait_event_type").eq("Lock"))
            .to_owned();
        loop {
            // A transaction sees the sessions as they were when it first looked, so each look has its own.
            let txn = db.plain_txn().await.expect("a transaction");
            let found = txn.conn().query_one(&waiting).await;
            if found.expect("the sessions").is_some() {
                return;
            }
        }
    }

    async fn database() -> TestDatabase {
        use ever_pinler_module_api::Module as _;
        TestDatabase::migrated(crate::PublicToolsModule::default().migrations()).await
    }

    async fn counted(database: &TestDatabase, most: i32, now: OffsetDateTime) -> bool {
        let txn = database
            .app()
            .await
            .plain_txn()
            .await
            .expect("a transaction");
        let counted = count(&txn, Spent::Model, most, now).await.expect("a count");
        txn.commit().await.expect("a kept count");
        counted
    }

    #[tokio::test]
    async fn a_day_ends_at_its_number_and_the_next_one_begins_anew() {
        let database = database().await;
        for expected in [true, true, true, false, false] {
            assert_eq!(counted(&database, 3, TEST_NOW).await, expected);
        }
        assert!(
            counted(&database, 4, TEST_NOW).await,
            "the number was raised"
        );
        assert!(!counted(&database, 0, tomorrow(TEST_NOW)).await);
        assert!(counted(&database, 1, tomorrow(TEST_NOW)).await);
        assert!(!counted(&database, 1, tomorrow(TEST_NOW)).await);
    }

    #[tokio::test]
    async fn servers_that_count_at_once_never_pass_the_number() {
        let database = database().await;
        let calls = (0..12).map(|_| counted(&database, 5, TEST_NOW));
        let calls = futures_util::future::join_all(calls).await;
        assert_eq!(calls.into_iter().filter(|counted| *counted).count(), 5);
    }

    /// The first server has taken the last place and not yet stored it. The second has to wait for the row, and what it
    /// may do then depends on how the first one ended.
    #[tokio::test]
    async fn the_last_place_goes_to_one_of_two_servers() {
        for calls_before in [0, 1] {
            for is_stored in [true, false] {
                let database = database().await;
                let most = calls_before + 1;
                for _ in 0..calls_before {
                    assert!(counted(&database, most, TEST_NOW).await);
                }
                let first = database.app().await.plain_txn().await;
                let first = first.expect("a transaction");
                let is_last = count(&first, Spent::Model, most, TEST_NOW).await;
                assert!(is_last.expect("a count"));

                let mut second = pin!(counted(&database, most, TEST_NOW));
                let looking = database.app().await;
                tokio::select! {
                    _ = &mut second => panic!("the second server did not wait"),
                    () = somebody_waits_for_a_row(&looking) => {}
                }
                if is_stored {
                    first.commit().await.expect("a stored count");
                } else {
                    drop(first);
                }
                assert_eq!(second.await, !is_stored, "after {calls_before} calls");
            }
        }
    }

    #[test]
    fn a_day_begins_at_midnight_in_utc() {
        let late = time::macros::datetime!(2026-12-31 23:59:59.5 UTC);
        let next = time::macros::datetime!(2027-01-01 00:00 UTC);
        assert_eq!(tomorrow(late), next);
        assert_eq!(tomorrow(next), next + Duration::DAY);
        let elsewhere = time::macros::datetime!(2027-01-01 01:00 +02:00);
        assert_eq!(tomorrow(elsewhere), next);
    }
}
