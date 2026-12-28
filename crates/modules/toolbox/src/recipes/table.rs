// SPDX-License-Identifier: Apache-2.0
//! A run of a recipe: where it stands, what each step gave, and its result.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "toolbox_recipe_runs")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) workspace_id: Uuid,
    pub(crate) recipe: String,
    pub(crate) input: Json,
    /// Whether it runs over a few items of each list only.
    pub(crate) sample: bool,
    /// `working`, `done` or `failed`.
    pub(crate) state: String,
    /// The step it is at, and the item of that step.
    pub(crate) step: i32,
    pub(crate) item: i32,
    /// For each step by its id: the items it runs over and what each gave.
    pub(crate) steps: Json,
    /// The run of a tool it waits for.
    pub(crate) waiting: Option<Uuid>,
    /// The runs of tools it made, in order.
    pub(crate) runs: Json,
    pub(crate) calls: i32,
    pub(crate) cost_usd: f64,
    /// The highest price of its plan.
    pub(crate) most_usd: Option<f64>,
    pub(crate) result: Option<Json>,
    /// What a person should know: steps that found nothing, failed or were left out.
    pub(crate) notes: Json,
    pub(crate) error: Option<String>,
    pub(crate) started_by: String,
    pub(crate) started_at: OffsetDateTime,
    pub(crate) finished_at: Option<OffsetDateTime>,
    pub(crate) keep_until: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
