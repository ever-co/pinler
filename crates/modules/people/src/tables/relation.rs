// SPDX-License-Identifier: Apache-2.0
//! What somebody wrote down about a person and others: what they look after, and who introduced them. Nothing here is ever a
//! guess.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::kinds::RelationKind;
use super::source::By;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "people_relations")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) project_id: Uuid,
    /// The person it was written down about.
    pub(crate) contact_id: Uuid,
    pub(crate) kind: RelationKind,
    /// The other person, when the project knows them.
    pub(crate) other_id: Option<Uuid>,
    /// Or what it is called: a project, a product, somebody the project does not know.
    pub(crate) name: Option<String>,
    pub(crate) written_by: By,
    pub(crate) written_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
