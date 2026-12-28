// SPDX-License-Identifier: Apache-2.0
//! The list "do not write": one row for each cause. Two rows with the same level, reason and address are one entry with
//! two causes, and it holds for as long as one of them is not lifted.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::kinds::{BlockLevel, By, EntryReason, LiftedAs};

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "delivery_blocks")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    /// The project it came to. No other project hears of it.
    pub(crate) project_id: Uuid,
    pub(crate) level: BlockLevel,
    /// The audience they left, on the level of an audience.
    pub(crate) audience_id: Option<Uuid>,
    pub(crate) reason: EntryReason,
    /// It came while the projects of the workspace were separate clients, so it holds for its project alone for as long as
    /// they are.
    pub(crate) only_here: bool,
    /// Whether it is about everybody at a domain and below it.
    pub(crate) company: bool,
    /// What the address or the domain is found by. It stays when the person is erased.
    pub(crate) mark: Vec<u8>,
    /// The address or the domain. Nothing once the person was erased, and for somebody without an address.
    pub(crate) shown: Option<String>,
    /// The other addresses the person had when it was noted. It holds for each of them.
    pub(crate) others: Vec<String>,
    /// Who it is about, as the project knew them.
    pub(crate) contact_id: Option<Uuid>,
    /// When it happened. Nothing when a list from elsewhere did not say.
    pub(crate) happened_at: Option<OffsetDateTime>,
    /// When the same was said the last time. Whoever confirms that they want mail takes back only what they said before.
    pub(crate) last_said_at: OffsetDateTime,
    /// The record that caused it.
    pub(crate) because: Option<String>,
    /// The piece of an import that brought it.
    pub(crate) piece: Option<String>,
    /// Where the list with it came from, in the words of whoever brought it.
    pub(crate) origin: Option<String>,
    /// What somebody wrote beside it.
    pub(crate) note: Option<String>,
    pub(crate) noted_by: By,
    pub(crate) noted_at: OffsetDateTime,
    pub(crate) lifted_at: Option<OffsetDateTime>,
    pub(crate) lifted_as: Option<LiftedAs>,
    pub(crate) lifted_by: Option<By>,
    /// Why an owner lifted it, in their words.
    pub(crate) lifted_why: Option<String>,
    /// The event of the consent that lifted it.
    pub(crate) consent_id: Option<Uuid>,
}

impl ActiveModelBehavior for ActiveModel {}
