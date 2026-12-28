// SPDX-License-Identifier: Apache-2.0
//! One person in one audience. A person can have several ids after a merge: a row stays on the id it was made with, and
//! whoever asks about a person asks for all of them.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::kinds::StoredState;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "subscribers_memberships")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    /// The ids sort by the time people joined.
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) audience_id: Uuid,
    pub(crate) contact_id: Uuid,
    /// Their address as `people` has it, so that a list can be searched and written without asking for each. Gone when they
    /// were erased.
    pub(crate) list_address: Option<String>,
    /// Their name, for the same reason.
    pub(crate) list_name: Option<String>,
    /// Whether they only try things out: an address of the team, or one that is thrown away.
    pub(crate) test: bool,
    pub(crate) state: StoredState,
    /// Where they stood before, for whoever is taken out of the archive and for a return of somebody who left.
    pub(crate) state_before: Option<StoredState>,
    /// Since when they stand there.
    pub(crate) since: OffsetDateTime,
    /// The language they chose for this audience.
    pub(crate) language: Option<String>,
    pub(crate) tags: Vec<String>,
    /// What they said they want it for.
    pub(crate) intent: Option<String>,
    /// Which edition of the product they asked about.
    pub(crate) edition: Option<String>,
    /// The site and the form they came from first.
    pub(crate) source_site: Option<String>,
    pub(crate) source_form: Option<String>,
    pub(crate) first_subscribed_at: Option<OffsetDateTime>,
    pub(crate) confirmed_at: Option<OffsetDateTime>,
    pub(crate) unsubscribed_at: Option<OffsetDateTime>,
    /// Why they left, in their own words.
    pub(crate) unsubscribe_reason: Option<String>,
    /// When their one welcome was handed over.
    pub(crate) welcome_at: Option<OffsetDateTime>,
    /// What the place they were brought over from calls them.
    pub(crate) external_ref: Option<String>,
    pub(crate) created_at: OffsetDateTime,
    pub(crate) changed_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
