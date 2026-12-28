// SPDX-License-Identifier: Apache-2.0
//! The counts of one day for one pair: a prompt on an engine in a country. The figures and the pages read only these, so
//! they stay when the answers are removed. A day is counted again whenever one of its answers changes.

/// The samples of a pair on a day. Answered counts every answer that came back, refused ones among them; not checked
/// counts every sample that failed, was skipped or came too late.
pub(crate) mod day_pair {
    use sea_orm::entity::prelude::*;
    use time::{Date, OffsetDateTime};

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_day_pairs")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) day: Date,
        pub(crate) prompt_id: Uuid,
        pub(crate) engine_id: Uuid,
        pub(crate) country: String,
        pub(crate) planned: i32,
        pub(crate) answered: i32,
        pub(crate) refused: i32,
        pub(crate) empty: i32,
        pub(crate) not_checked: i32,
        /// The answers that were read, for the company that has most of them.
        pub(crate) read: i32,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// What the answers of a pair on a day did with one company.
pub(crate) mod day_company {
    use sea_orm::entity::prelude::*;
    use time::{Date, OffsetDateTime};

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_day_companies")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) day: Date,
        pub(crate) prompt_id: Uuid,
        pub(crate) engine_id: Uuid,
        pub(crate) country: String,
        pub(crate) company_id: Uuid,
        pub(crate) named: i32,
        pub(crate) recommended: i32,
        pub(crate) knows_nothing: i32,
        /// The sum of its places in the answers that name it.
        /// The answers that give it a place. One the judge left out is named without a place.
        pub(crate) placed: i32,
        pub(crate) position_sum: i64,
        /// The sum of the squares of its places, for how far they spread.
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

/// How many answers of a pair on a day were read for these companies. An answer counts for a company only then: before,
/// nobody knows whether it names it. Most pairs have one row a day, as their answers are read for every company at once.
pub(crate) mod day_read {
    use sea_orm::entity::prelude::*;
    use time::{Date, OffsetDateTime};

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_day_reads")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) day: Date,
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

/// How the answers of a pair on a day cited one domain.
pub(crate) mod day_domain {
    use sea_orm::entity::prelude::*;
    use time::{Date, OffsetDateTime};

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_day_domains")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) day: Date,
        pub(crate) prompt_id: Uuid,
        pub(crate) engine_id: Uuid,
        pub(crate) country: String,
        pub(crate) domain: String,
        pub(crate) kind: Option<String>,
        pub(crate) citations: i32,
        pub(crate) answers: i32,
        /// The sum of its places among the links of the answers that cite it.
        pub(crate) place_sum: i64,
        pub(crate) answers_naming_brand: i32,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// How often a search ran behind the answers of a pair on a day.
pub(crate) mod day_search {
    use sea_orm::entity::prelude::*;
    use time::{Date, OffsetDateTime};

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_day_searches")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) day: Date,
        pub(crate) prompt_id: Uuid,
        pub(crate) engine_id: Uuid,
        pub(crate) country: String,
        pub(crate) query_key: String,
        pub(crate) answers: i32,
        /// Those of them that were read for the brand.
        pub(crate) answers_read: i32,
        pub(crate) answers_naming_brand: i32,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// A day of a project to count again: one of its samples ended, or one of its answers was read, since it was counted.
pub(crate) mod stale_day {
    use sea_orm::entity::prelude::*;
    use time::{Date, OffsetDateTime};

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_stale_days")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) day: Date,
        /// New each time the day is marked, so a count clears only the mark it saw.
        pub(crate) mark: Uuid,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// A day on which a person changed how the answers of a project are read. The figures of the days before are of the answers
/// that were still kept then.
pub(crate) mod setting_day {
    use sea_orm::entity::prelude::*;
    use time::{Date, OffsetDateTime};

    use crate::tables::kinds::SettingKind;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_setting_days")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) day: Date,
        pub(crate) kind: SettingKind,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}
