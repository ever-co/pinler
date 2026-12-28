// SPDX-License-Identifier: Apache-2.0
//! The migrations of this module, the oldest first, each in a file of its own.

mod m0001_senders;
mod m0002_do_not_write;

use sea_orm::sea_query::{Check, Expr};
use sea_orm_migration::MigrationTrait;

pub(crate) fn all() -> Vec<Box<dyn MigrationTrait>> {
    vec![
        Box::new(m0001_senders::CreateSenders),
        Box::new(m0002_do_not_write::CreateDoNotWrite),
    ]
}

fn limit(name: &'static str, rule: &'static str) -> Check {
    Check::named(name, Expr::cust(rule))
}
