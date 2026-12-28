// SPDX-License-Identifier: Apache-2.0
//! The migrations of this module, the oldest first: one file for each group of tables.

mod links;
mod room;
mod texts;

use sea_orm::sea_query::{Check, Expr};
use sea_orm_migration::MigrationTrait;

pub(crate) fn all() -> Vec<Box<dyn MigrationTrait>> {
    vec![
        Box::new(texts::CreateTexts),
        Box::new(links::CreateLinks),
        Box::new(room::AddRoom),
    ]
}

/// A rule every row of a table keeps.
fn limit(name: &'static str, rule: &'static str) -> Check {
    Check::named(name, Expr::cust(rule))
}
