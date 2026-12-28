// SPDX-License-Identifier: Apache-2.0
//! The migrations of this module, the oldest first, each in a file of its own.

mod m0001_conversations;
mod m0002_keys;
mod m0003_elsewhere;
mod m0004_mailboxes;
mod m0005_who_wrote;

use sea_orm::sea_query::{Check, Expr};
use sea_orm_migration::MigrationTrait;

pub(crate) fn all() -> Vec<Box<dyn MigrationTrait>> {
    vec![
        Box::new(m0001_conversations::CreateConversations),
        Box::new(m0002_keys::CreateKeys),
        Box::new(m0003_elsewhere::CreateElsewhere),
        Box::new(m0004_mailboxes::CreateMailboxes),
        Box::new(m0005_who_wrote::AddWhoWrote),
    ]
}

fn limit(name: &'static str, rule: &'static str) -> Check {
    Check::named(name, Expr::cust(rule))
}
