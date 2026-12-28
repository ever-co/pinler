// SPDX-License-Identifier: Apache-2.0
//! A page or a whole site worth asking for a mention: one row per address, with every reason it was found for.

use ever_pinler_page_text::ContactPoint;
use sea_orm::FromJsonQueryResult;
use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use super::kinds::{PageState, ProspectState};
use crate::domain::reasons::{Reading, Reason};

/// The reasons of a prospect in their order.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, FromJsonQueryResult)]
pub(crate) struct Reasons(pub(crate) Vec<Reason>);

/// The latest reading of a prospect.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, FromJsonQueryResult)]
pub(crate) struct LatestReading(pub(crate) Reading);

/// The ways to reach whoever runs a page, as the page showed them.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, FromJsonQueryResult)]
pub(crate) struct Contacts(pub(crate) Vec<ContactPoint>);

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "mentions_prospects")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) workspace_id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) address: String,
    /// The hash of the address, because an address can be too long for an index.
    pub(crate) address_key: String,
    pub(crate) host: String,
    pub(crate) title: Option<String>,
    pub(crate) state: ProspectState,
    /// Why somebody skipped it. Only a skipped prospect has one.
    pub(crate) skip_reason: Option<String>,
    #[sea_orm(column_type = "JsonBinary")]
    pub(crate) reasons: Reasons,
    /// The kinds of the reasons in the same order, for the list that shows one kind.
    pub(crate) reason_kinds: Vec<String>,
    /// How many reasons there are, for the order of the list.
    pub(crate) reason_count: i32,
    #[sea_orm(column_type = "JsonBinary", nullable)]
    pub(crate) reading: Option<LatestReading>,
    /// None until somebody looked for the ways to reach whoever runs the page.
    #[sea_orm(column_type = "JsonBinary", nullable)]
    pub(crate) contacts: Option<Contacts>,
    pub(crate) contacts_state: Option<PageState>,
    pub(crate) contacts_checked_at: Option<OffsetDateTime>,
    pub(crate) created_at: OffsetDateTime,
    pub(crate) updated_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
