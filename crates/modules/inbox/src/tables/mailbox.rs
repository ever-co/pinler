// SPDX-License-Identifier: Apache-2.0
//! Where answers are read: a mailbox somebody connected, or a mail service that hands over what comes in.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::kinds::{By, MailboxState, MailboxWay, SignedAddresses};

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "inbox_mailboxes")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) way: MailboxWay,
    /// The plugin that reads it. A service hands over its mails by itself.
    pub(crate) plugin: Option<String>,
    /// The account of `connections` that opens it.
    pub(crate) account_id: Uuid,
    /// The address of the mailbox, as its server says it. A service has none of its own, and nothing is left of one that was
    /// removed.
    pub(crate) address: Option<String>,
    pub(crate) state: MailboxState,
    /// Why it does not work, as a stable word.
    pub(crate) reason: Option<String>,
    /// Since when it is in this state.
    pub(crate) state_since: OffsetDateTime,
    /// Whether a mail to an address with a sign of ours in it arrives here.
    pub(crate) signed: SignedAddresses,
    /// Until when everything that came in was seen.
    pub(crate) read_until: Option<OffsetDateTime>,
    pub(crate) connected_by: By,
    pub(crate) connected_at: OffsetDateTime,
    /// Counts the changes. Whoever changes the row says which count it read.
    pub(crate) turn: i32,
}

impl ActiveModelBehavior for ActiveModel {}
