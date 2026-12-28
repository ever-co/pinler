// SPDX-License-Identifier: Apache-2.0
//! The product profile of a project: what a destination shows, and what GitHub said about its repository.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "submissions_profiles")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) project_id: Uuid,
    pub(crate) workspace_id: Uuid,
    /// Rises with every change of what a destination shows.
    pub(crate) revision: i32,
    pub(crate) name: String,
    pub(crate) kind: String,
    pub(crate) summary: String,
    pub(crate) description: String,
    pub(crate) website_url: Option<String>,
    pub(crate) repository_url: Option<String>,
    pub(crate) license: Option<String>,
    pub(crate) pricing: String,
    pub(crate) open_source: bool,
    pub(crate) categories: Vec<String>,
    /// The facts of the repository. They are there when `facts_read_at` is.
    pub(crate) stars: Option<i64>,
    pub(crate) forks: Option<i64>,
    pub(crate) fact_license: Option<String>,
    /// The times as GitHub wrote them.
    pub(crate) repository_created_at: Option<String>,
    pub(crate) archived: Option<bool>,
    pub(crate) releases: Option<i64>,
    pub(crate) first_release_at: Option<String>,
    pub(crate) last_push_at: Option<String>,
    pub(crate) facts_read_at: Option<OffsetDateTime>,
    pub(crate) created_at: OffsetDateTime,
    pub(crate) updated_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
