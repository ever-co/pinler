// SPDX-License-Identifier: Apache-2.0
//! The weeks, added up from their days in the transaction that changed a day, so the two never differ. A week row is
//! never the only place of a count: it can be made again from the days at any time.
//!
//! Two counts of one week at the same time cannot both be kept: the second meets the pairs of the first in a unique
//! index, and its job counts again.

use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::extension::postgres::PgFunc;
use sea_orm::sea_query::{Alias, Expr, ExprTrait as _, Func, Query, SelectStatement, SimpleExpr};
use time::{Date, Duration, OffsetDateTime};

use crate::domain::trend::Step;
use crate::store::counted::{PAIR, Table, monday};

/// The weeks to add up, and the project they are of.
pub(crate) struct Weeks<'a> {
    txn: &'a TenantTxn,
    project: Uuid,
    /// The Monday they begin with. Absent: with the first day there is.
    from: Option<Date>,
    /// The Sunday they end with.
    to: Date,
    now: OffsetDateTime,
}

fn sum(column: &'static str, kind: &'static str) -> SimpleExpr {
    Func::cast_as(Expr::col(column).sum(), Alias::new(kind)).into()
}

impl<'a> Weeks<'a> {
    /// The week of a day.
    pub(crate) fn of(txn: &'a TenantTxn, project: Uuid, day: Date, now: OffsetDateTime) -> Self {
        let monday = Step::Week.begin(day);
        Self {
            txn,
            project,
            from: Some(monday),
            to: monday.saturating_add(Duration::days(6)),
            now,
        }
    }

    /// Every week up to the one of a day.
    pub(crate) fn through(
        txn: &'a TenantTxn,
        project: Uuid,
        day: Date,
        now: OffsetDateTime,
    ) -> Self {
        Self {
            from: None,
            ..Self::of(txn, project, day, now)
        }
    }

    /// Puts the sums of the days in place of the ones there were.
    pub(crate) async fn add_up(&self) -> Result<(), DbErr> {
        for table in [Table::Pairs, Table::Reads, Table::Told] {
            let mut gone = Query::delete();
            gone.from_table(table.name(Step::Week))
                .cond_where(self.these("week"));
            self.txn.conn().execute(&gone).await?;
            self.fill(table).await?;
        }
        Ok(())
    }

    /// The rows of these weeks in a table, or of their days.
    fn these(&self, begin: &'static str) -> sea_orm::Condition {
        let workspace = self.txn.scope().workspace().uuid();
        sea_orm::Condition::all()
            .add(Expr::col("workspace_id").eq(workspace))
            .add(Expr::col("project_id").eq(self.project))
            .add(Expr::col(begin).lte(self.to))
            .add_option(self.from.map(|from| Expr::col(begin).gte(from)))
    }

    /// The sums of a table of days, a row a week of what the table counts by, under the names its table of weeks has.
    fn sums(&self, table: Table) -> SelectStatement {
        let mut sums = Query::select();
        sums.from(table.name(Step::Day))
            .cond_where(self.these("day"))
            .expr_as(monday(Expr::col("day")), "week")
            .columns(PAIR)
            .group_by_col("week")
            .group_by_columns(PAIR);
        if let Some(of) = table.of() {
            sums.column(of).group_by_col(of);
        }
        for (name, kind) in table.counts() {
            sums.expr_as(sum(name, kind), *name);
        }
        if matches!(table, Table::Pairs) {
            let has_read = || Expr::col("read").gt(0);
            let day = Expr::case(has_read(), Expr::col("day"));
            sums.expr_as(Func::max(day), "last_day");
        }
        sums
    }

    async fn fill(&self, table: Table) -> Result<(), DbErr> {
        let own = [
            "id",
            "workspace_id",
            "project_id",
            "created_at",
            "updated_at",
        ];
        let summed = ["week"].into_iter().chain(PAIR).chain(table.of());
        let summed = summed.chain(table.counts().iter().map(|(name, _)| *name));
        let summed: Vec<&str> = summed.collect();
        let mut rows = Query::select();
        rows.expr(PgFunc::gen_random_uuid())
            .expr(Expr::val(self.txn.scope().workspace().uuid()))
            .expr(Expr::val(self.project))
            .expr(Expr::val(self.now))
            .expr(Expr::val(self.now))
            .columns(summed.iter().map(|column| ("sums", *column)))
            .from_subquery(self.sums(table), "sums");
        let mut columns: Vec<&str> = own.into_iter().chain(summed).collect();
        if matches!(table, Table::Pairs) {
            columns.extend(["last_day", "last_read"]);
            rows.column(("sums", "last_day"))
                .expr(self.read_on_the_last_day());
        }
        let mut fill = Query::insert();
        fill.into_table(table.name(Step::Week))
            .columns(columns)
            .select_from(rows)
            .map_err(|wrong| DbErr::Custom(wrong.to_string()))?;
        self.txn.conn().execute(&fill).await?;
        Ok(())
    }

    /// How many answers of a pair were read on the last day of the week that has any: what a later point keeps of it.
    fn read_on_the_last_day(&self) -> SimpleExpr {
        let days = Table::Pairs.name(Step::Day);
        let mut read = Query::select();
        read.column((days, "read"))
            .from(days)
            .and_where(Expr::col((days, "workspace_id")).eq(self.txn.scope().workspace().uuid()))
            .and_where(Expr::col((days, "project_id")).eq(self.project))
            .and_where(Expr::col((days, "day")).equals(("sums", "last_day")));
        for column in PAIR {
            read.and_where(Expr::col((days, column)).equals(("sums", column)));
        }
        let read = SimpleExpr::SubQuery(None, Box::new(read.into()));
        Func::coalesce([read, Expr::val(0)]).into()
    }
}
