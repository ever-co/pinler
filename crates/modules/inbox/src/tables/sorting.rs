// SPDX-License-Identifier: Apache-2.0
//! How an answer was sorted, each time somebody or something did it. The last one stands on the message as well.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::kinds::{AnswerClass, By, SortedBy};

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "inbox_sortings")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) message_id: Uuid,
    pub(crate) sorted_by: SortedBy,
    pub(crate) class: AnswerClass,
    pub(crate) sure: bool,
    /// Who corrected it, when a person did.
    pub(crate) by_person: Option<By>,
    pub(crate) sorted_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
