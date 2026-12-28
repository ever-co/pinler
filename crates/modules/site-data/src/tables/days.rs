// SPDX-License-Identifier: Apache-2.0
//! The rows of a day as a source gave them, and what became of reading each day.
//!
//! A day is replaced as a whole: its rows go and the new ones come in one transaction, so a reader sees the old day or
//! the new one. Positions are kept as their sum over the impressions, so every average is weighted and sums stay exact.

/// Whether a day of one connection was read, and how.
pub(crate) mod day_state {
    use sea_orm::entity::prelude::*;
    use time::{Date, OffsetDateTime};

    use crate::tables::kinds::{Data, DayState};

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "site_data_day_states")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) connection_id: Uuid,
        pub(crate) data: Data,
        pub(crate) day: Date,
        pub(crate) state: DayState,
        /// The source will not change the day again.
        pub(crate) settled: bool,
        pub(crate) row_count: i32,
        pub(crate) attempts: i32,
        pub(crate) read_at: Option<OffsetDateTime>,
        pub(crate) reason: Option<String>,
        pub(crate) workspace_id: Uuid,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// Clicks, impressions and positions of one query and page on one day.
pub(crate) mod search_day {
    use sea_orm::entity::prelude::*;
    use time::{Date, OffsetDateTime};

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "site_data_search_days")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) connection_id: Uuid,
        pub(crate) day: Date,
        pub(crate) search_type: String,
        pub(crate) query: String,
        pub(crate) page: String,
        pub(crate) country: String,
        pub(crate) device: String,
        pub(crate) clicks: i64,
        pub(crate) impressions: i64,
        pub(crate) position_sum: f64,
        pub(crate) workspace_id: Uuid,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// The totals of one day, country and device, with the queries the source hides.
pub(crate) mod search_total {
    use sea_orm::entity::prelude::*;
    use time::{Date, OffsetDateTime};

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "site_data_search_totals")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) connection_id: Uuid,
        pub(crate) day: Date,
        pub(crate) search_type: String,
        pub(crate) country: String,
        pub(crate) device: String,
        pub(crate) clicks: i64,
        pub(crate) impressions: i64,
        pub(crate) position_sum: f64,
        pub(crate) workspace_id: Uuid,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// Visits that started on one page from one channel and source on one day.
pub(crate) mod visit_day {
    use sea_orm::entity::prelude::*;
    use time::{Date, OffsetDateTime};

    use crate::tables::kinds::Channel;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "site_data_visit_days")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) connection_id: Uuid,
        pub(crate) day: Date,
        pub(crate) page: String,
        pub(crate) channel: Channel,
        /// The channel in the source's own words.
        pub(crate) source_channel: Option<String>,
        pub(crate) source: Option<String>,
        pub(crate) sessions: Option<i64>,
        pub(crate) users: Option<i64>,
        pub(crate) key_events: Option<i64>,
        pub(crate) revenue_micros: Option<i64>,
        pub(crate) currency: Option<String>,
        pub(crate) workspace_id: Uuid,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}
