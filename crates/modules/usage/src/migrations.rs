// SPDX-License-Identifier: Apache-2.0
//! How the table of the module is made.

use ever_pinler_db::{DbErr, create_workspace_table};
use sea_orm::sea_query::{Check, Expr, Index, Table};
use sea_orm_migration::schema::{big_integer, text};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};

use crate::months::{Column, Entity};

pub(crate) fn all() -> Vec<Box<dyn MigrationTrait>> {
    vec![Box::new(CreateMonths)]
}

struct CreateMonths;

impl MigrationName for CreateMonths {
    fn name(&self) -> &'static str {
        "m0001_usage"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateMonths {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let months = Table::create()
            .table(Entity)
            .col(text(Column::Month))
            .col(big_integer(Column::MeteredRuns))
            .col(big_integer(Column::AdditionalUnits))
            .primary_key(Index::create().col(Column::WorkspaceId).col(Column::Month))
            .check(Check::named(
                "usage_months_month",
                Expr::cust("month ~ '^[0-9]{4}-(0[1-9]|1[0-2])$'"),
            ))
            .check(Check::named(
                "usage_months_counts",
                Expr::cust("metered_runs >= 0 AND additional_units >= 0"),
            ))
            .to_owned();
        create_workspace_table(manager, months).await
    }
}
