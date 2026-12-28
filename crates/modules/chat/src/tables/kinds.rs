// SPDX-License-Identifier: Apache-2.0
//! The closed lists of values the tables keep, each as its text in the database.

use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// Who wrote a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize, ToSchema)]
#[sea_orm(rs_type = "String", db_type = "Text")]
#[serde(rename_all = "snake_case")]
#[schema(as = ChatAuthor)]
pub(crate) enum Author {
    /// The person.
    #[sea_orm(string_value = "person")]
    Person,
    /// The model, with the steps it took.
    #[sea_orm(string_value = "assistant")]
    Assistant,
}

/// How far a message is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize, ToSchema)]
#[sea_orm(rs_type = "String", db_type = "Text")]
#[serde(rename_all = "snake_case")]
#[schema(as = ChatMessageState)]
pub(crate) enum MessageState {
    /// Said in full.
    #[sea_orm(string_value = "done")]
    Done,
    /// Being written now.
    #[sea_orm(string_value = "writing")]
    Writing,
    /// Waiting for the person to say yes or no to a step.
    #[sea_orm(string_value = "waiting")]
    Waiting,
    /// Stopped by the person; what was written stays.
    #[sea_orm(string_value = "stopped")]
    Stopped,
    /// It could not be written; `failure` says why.
    #[sea_orm(string_value = "failed")]
    Failed,
}

/// Where the chat stands on the screen.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize, Deserialize, ToSchema,
)]
#[sea_orm(rs_type = "String", db_type = "Text")]
#[serde(rename_all = "snake_case")]
#[schema(as = ChatPlace)]
pub(crate) enum Place {
    /// Out of the way: a button opens it.
    #[sea_orm(string_value = "closed")]
    Closed,
    /// Next to the sidebar.
    #[sea_orm(string_value = "left")]
    Left,
    /// On the right side of the page.
    #[sea_orm(string_value = "right")]
    Right,
    /// Over the whole page.
    #[sea_orm(string_value = "full")]
    Full,
}
