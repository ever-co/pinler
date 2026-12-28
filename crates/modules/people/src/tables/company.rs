// SPDX-License-Identifier: Apache-2.0
//! A company one project knows. Another project of the same workspace has a row of its own, and nothing here says so.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "people_companies")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) name: Option<String>,
    /// The name as it is compared and sorted.
    pub(crate) form: Option<String>,
    /// In the one form in which sites are kept, so there is no second column to compare with.
    pub(crate) site: Option<String>,
    /// A copy of the fact, as two capital letters.
    pub(crate) country: Option<String>,
    /// A copy of the fact: how many people work there at least.
    pub(crate) size_from: Option<i32>,
    /// And at most. Nothing means that nobody knows an upper end.
    pub(crate) size_to: Option<i32>,
    /// The company of the project this one belongs to.
    pub(crate) belongs_to: Option<Uuid>,
    /// It is made up.
    pub(crate) example: bool,
    /// Somebody added it, or another part asked for it. One without a name for which nobody did is here only because of the
    /// people who work there, and goes with the last of them who is erased.
    pub(crate) stands_alone: bool,
    /// Everything a search looks through, as it is compared.
    pub(crate) search_form: String,
    pub(crate) created_at: OffsetDateTime,
    pub(crate) updated_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
