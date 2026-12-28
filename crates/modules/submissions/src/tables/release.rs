// SPDX-License-Identifier: Apache-2.0
//! The press releases of a project, one row per announcement. The approval covers the exact text through its hash, and
//! a change drops it.

use sea_orm::entity::prelude::*;
use time::{Date, OffsetDateTime};

use super::kinds::ReleaseState;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "submissions_press_releases")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) workspace_id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) state: ReleaseState,
    /// What it announces: launch, version, milestone, partnership, funding, event or other.
    pub(crate) kind: String,
    pub(crate) headline: String,
    pub(crate) subheading: Option<String>,
    pub(crate) city: String,
    /// The day on the date line.
    pub(crate) release_date: Option<Date>,
    pub(crate) body: String,
    /// The quotes, each with its text, speaker, role and whether the speaker agreed.
    pub(crate) quotes: Json,
    /// The pages that back the announcement, as a list of addresses.
    pub(crate) evidence: Json,
    pub(crate) about: String,
    pub(crate) contact_name: String,
    pub(crate) contact_email: Option<String>,
    /// The hash of everything the release says.
    pub(crate) content_hash: String,
    /// The hash the person approved, which holds only while it is still the content hash.
    pub(crate) approved_hash: Option<String>,
    pub(crate) approved_at: Option<OffsetDateTime>,
    /// Raised by every save, so a change made from an older read is refused.
    pub(crate) revision: i32,
    pub(crate) created_at: OffsetDateTime,
    pub(crate) updated_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
