// SPDX-License-Identifier: Apache-2.0
//! A pitch: one message that asks whoever runs the page of a prospect to name the product. A prospect has one open pitch
//! at a time, and an approval stands beside the hash of the very text a person approved.

use sea_orm::FromJsonQueryResult;
use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::domain::pitches::checks::Check;
use crate::domain::pitches::kinds::{ConsentRegion, PitchKind, PitchOrigin, PitchState, SendRoute};
use crate::domain::pitches::writing::Writing;
use crate::domain::threads::kinds::PitchPurpose;

/// What the last check of a pitch found.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, FromJsonQueryResult)]
pub(crate) struct Checks(pub(crate) Vec<Check>);

/// The last write a model was asked for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, FromJsonQueryResult)]
pub(crate) struct LastWrite(pub(crate) Writing);

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "mentions_pitches")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) workspace_id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) prospect_id: Uuid,
    /// The thread the message is part of. A first pitch opens its thread when it is recorded as sent.
    pub(crate) thread_id: Option<Uuid>,
    pub(crate) kind: PitchKind,
    pub(crate) purpose: PitchPurpose,
    pub(crate) state: PitchState,
    pub(crate) recipient: Option<String>,
    pub(crate) recipient_name: Option<String>,
    pub(crate) target_url: String,
    pub(crate) subject: String,
    pub(crate) body: String,
    /// Built from the sender of the project, and rewritten when that changes.
    pub(crate) footer: String,
    /// The visible text of the page when the pitch was prepared, or none when it could not be read.
    pub(crate) page_text: Option<String>,
    pub(crate) consent_region: Option<ConsentRegion>,
    #[sea_orm(column_type = "JsonBinary")]
    pub(crate) checks: Checks,
    /// The hash of everything an approval covers.
    pub(crate) content_hash: String,
    /// The hash a person approved. An approved or sent pitch has the hash of its own content here.
    pub(crate) approved_hash: Option<String>,
    pub(crate) approved_at: Option<OffsetDateTime>,
    pub(crate) revision: i32,
    pub(crate) origin: PitchOrigin,
    /// None until a model was asked for a text.
    #[sea_orm(column_type = "JsonBinary", nullable)]
    pub(crate) writing: Option<LastWrite>,
    pub(crate) sent_at: Option<OffsetDateTime>,
    pub(crate) sent_via: Option<SendRoute>,
    pub(crate) sent_note: Option<String>,
    pub(crate) skip_reason: Option<String>,
    pub(crate) created_at: OffsetDateTime,
    pub(crate) updated_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
