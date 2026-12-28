// SPDX-License-Identifier: Apache-2.0
//! What one unit of a currency is worth in US dollars, by the reference rates of the last working day.

use sea_orm::entity::prelude::*;
use time::{Date, OffsetDateTime};

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "toolbox_rates")]
pub(crate) struct Model {
    /// The code of the currency, such as `EUR`.
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) currency: String,
    /// US dollars for one unit of it.
    pub(crate) usd: f64,
    /// The day the rate is of.
    pub(crate) day: Date,
    pub(crate) read_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
