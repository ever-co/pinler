// SPDX-License-Identifier: Apache-2.0
//! The counts of whole weeks for one pair, added up from its days whenever one of them is counted. A year of a large
//! project is more than a million rows of days, so what looks back that far reads these.

/// The samples of a pair in a week.
pub(crate) mod week_pair {
    use sea_orm::entity::prelude::*;
    use time::{Date, OffsetDateTime};

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_week_pairs")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        pub(crate) project_id: Uuid,
        /// The Monday it begins on.
        pub(crate) week: Date,
        pub(crate) prompt_id: Uuid,
        pub(crate) engine_id: Uuid,
        pub(crate) country: String,
        pub(crate) planned: i32,
        pub(crate) answered: i32,
        pub(crate) read: i32,
        /// Its last day with an answer that was read, and how many were read of that day.
        pub(crate) last_day: Option<Date>,
        pub(crate) last_read: i32,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// How many answers of a pair in a week were read for these companies. A company may stand in more than one row of a pair
/// and week, when its days were read for different ones.
pub(crate) mod week_read {
    use sea_orm::entity::prelude::*;
    use time::{Date, OffsetDateTime};

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_week_reads")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) week: Date,
        pub(crate) prompt_id: Uuid,
        pub(crate) engine_id: Uuid,
        pub(crate) country: String,
        pub(crate) answers: i32,
        pub(crate) companies: Vec<Uuid>,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// What the answers of a pair in a week did with one company.
pub(crate) mod week_company {
    use sea_orm::entity::prelude::*;
    use time::{Date, OffsetDateTime};

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_week_companies")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) week: Date,
        pub(crate) prompt_id: Uuid,
        pub(crate) engine_id: Uuid,
        pub(crate) country: String,
        pub(crate) company_id: Uuid,
        pub(crate) named: i32,
        pub(crate) recommended: i32,
        pub(crate) knows_nothing: i32,
        pub(crate) placed: i32,
        pub(crate) position_sum: i64,
        pub(crate) position_squares: i64,
        pub(crate) first_places: i32,
        pub(crate) positive: i32,
        pub(crate) neutral: i32,
        pub(crate) mixed: i32,
        pub(crate) negative: i32,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}
