// SPDX-License-Identifier: Apache-2.0
//! What somebody agreed to, and what they took back. The database refuses the server every change of it, so the row does
//! not say who they are: it holds a mark, and nobody gets a person out of a mark. What is about them stands in
//! [`super::consent_detail`] and goes when they are erased.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::kinds::{ConsentKind, Method, StoredOutcome, StoredState};

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "subscribers_consent_events")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) project_id: Uuid,
    /// Nothing for what holds for every audience of the project.
    pub(crate) audience_id: Option<Uuid>,
    /// Nothing for a sign-up of somebody nobody writes to: they have no membership.
    pub(crate) membership_id: Option<Uuid>,
    /// The mark of the person, made of their id. Whoever knows an id finds its rows.
    pub(crate) person: Uuid,
    pub(crate) kind: ConsentKind,
    /// When they said it.
    pub(crate) at: OffsetDateTime,
    /// When it was written down here.
    pub(crate) noted_at: OffsetDateTime,
    /// Where they stand after it.
    pub(crate) state: Option<StoredState>,
    /// What came of a sign-up.
    pub(crate) outcome: Option<StoredOutcome>,
    pub(crate) method: Option<Method>,
    /// The text they agreed to.
    pub(crate) text_id: Option<Uuid>,
    /// Whether the tick beside it was there when the page came.
    pub(crate) set_at_start: Option<bool>,
    /// The record they said it at, such as a form, as its module and kind, and its version.
    pub(crate) record_kind: Option<String>,
    pub(crate) record_id: Option<Uuid>,
    pub(crate) record_version: Option<i32>,
    /// The key a site sent it with.
    pub(crate) key_id: Option<Uuid>,
    /// On a confirmation, the sign-up it answers. That one knows where they came from.
    pub(crate) signup_event_id: Option<Uuid>,
    pub(crate) actor: Json,
}

impl ActiveModelBehavior for ActiveModel {}
