// SPDX-License-Identifier: Apache-2.0
//! Who a project writes from. A sender that was deleted keeps its row, because its messages name it, and lets go of its
//! domain, so that the domain can be removed too.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::kinds::{Hours, SenderSetup, Uses};

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "delivery_senders")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) project_id: Uuid,
    /// The name people read.
    pub(crate) name: String,
    /// The address it writes from, in the one form in which addresses are kept.
    pub(crate) address: String,
    /// Where answers go, when that is another address.
    pub(crate) reply_to: Option<String>,
    /// The company that writes.
    pub(crate) company: Option<String>,
    pub(crate) postal_address: Option<String>,
    /// Its page about privacy.
    pub(crate) privacy_page: Option<String>,
    /// The plugin of the mail service that carries its mail.
    pub(crate) plugin: Option<String>,
    /// The connection to it.
    pub(crate) account_id: Option<Uuid>,
    /// The domain it writes from, one of its project and proven for its connection. Nothing for an address at a mailbox
    /// provider, whose domain nobody can prove.
    pub(crate) domain_id: Option<Uuid>,
    pub(crate) uses: Uses,
    pub(crate) hours: Hours,
    /// The zone its hours and its days are in. Nothing is the one of the project.
    pub(crate) time_zone: Option<String>,
    /// Fewer mails a day than the pace allows, when somebody wants that.
    pub(crate) most_a_day: Option<i32>,
    /// Whether the links of its newsletters are counted.
    pub(crate) count_clicks: bool,
    /// Whether everything is there. It is paused for as long as `delivery_sender_pauses` has a row for it.
    pub(crate) state: SenderSetup,
    /// The fingerprint of everything a reader sees of it. A yes names it.
    pub(crate) mark: String,
    /// The project writes from it when nobody chose one.
    pub(crate) is_default: bool,
    pub(crate) created_at: OffsetDateTime,
    pub(crate) updated_at: OffsetDateTime,
    pub(crate) deleted_at: Option<OffsetDateTime>,
    /// Counts the changes, so that of two at once the second one sees that it was overtaken.
    pub(crate) turn: i32,
}

impl ActiveModelBehavior for ActiveModel {}
