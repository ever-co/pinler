// SPDX-License-Identifier: Apache-2.0
//! A domain a project writes from through one connection to a mail service, and the records that prove it.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::kinds::{By, DomainState};
use super::records::Records;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "delivery_domains")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) project_id: Uuid,
    /// In small letters and as DNS writes it.
    pub(crate) name: String,
    /// The plugin of the mail service.
    pub(crate) plugin: String,
    /// The connection to it.
    pub(crate) account_id: Uuid,
    pub(crate) state: DomainState,
    pub(crate) records: Records,
    /// Where the key of the signature stands, when the owner has to say it because the service does not.
    pub(crate) dkim_selector: Option<String>,
    /// Since when a record that was there is missing. A second look says whether it is gone.
    pub(crate) missed_since: Option<OffsetDateTime>,
    pub(crate) checked_at: Option<OffsetDateTime>,
    /// When it is looked at next without anybody asking.
    pub(crate) next_check_at: Option<OffsetDateTime>,
    /// When every record was there for the first time.
    pub(crate) proven_at: Option<OffsetDateTime>,
    /// How many times whoever added it was reminded of what is missing.
    pub(crate) reminded: i16,
    pub(crate) added_by: By,
    pub(crate) created_at: OffsetDateTime,
    /// Counts the changes, so that of two at once the second one sees that it was overtaken: somebody looks again while the
    /// look of the day runs.
    pub(crate) turn: i32,
}

impl ActiveModelBehavior for ActiveModel {}
