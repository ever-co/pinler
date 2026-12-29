// SPDX-License-Identifier: Apache-2.0
//! Public accounts, daily follower totals, the latest figures of a post and workspace spending.

/// Reusing an account in the same project resumes its history and its collection limits.
pub(crate) mod profile {
    use sea_orm::entity::prelude::*;
    use time::OffsetDateTime;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "site_data_social_profiles")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) network: String,
        pub(crate) handle: String,
        pub(crate) competitor: Option<String>,
        pub(crate) name: Option<String>,
        pub(crate) followers: Option<i64>,
        pub(crate) active: bool,
        pub(crate) paused: bool,
        pub(crate) last_attempt: Option<OffsetDateTime>,
        pub(crate) last_success: Option<OffsetDateTime>,
        pub(crate) error: Option<String>,
        pub(crate) progress: Json,
        pub(crate) workspace_id: Uuid,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// The last successful reading each UTC day. Missing figures stay missing.
pub(crate) mod reading {
    use sea_orm::entity::prelude::*;
    use time::{Date, OffsetDateTime};

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "site_data_social_readings")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) profile_id: Uuid,
        pub(crate) day: Date,
        pub(crate) followers: Option<i64>,
        pub(crate) workspace_id: Uuid,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// A published post or an external reply. Thread ids let us exclude conversations the account started.
pub(crate) mod post {
    use sea_orm::entity::prelude::*;
    use time::OffsetDateTime;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "site_data_social_posts")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) profile_id: Uuid,
        pub(crate) external_id: String,
        pub(crate) url: String,
        pub(crate) text: String,
        pub(crate) published: OffsetDateTime,
        pub(crate) views: Option<i64>,
        pub(crate) likes: Option<i64>,
        pub(crate) comments: Option<i64>,
        pub(crate) shares: Option<i64>,
        pub(crate) reply: bool,
        pub(crate) thread: Option<String>,
        pub(crate) workspace_id: Uuid,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// All projects of the workspace draw from this allowance, which starts at zero.
pub(crate) mod budget {
    use sea_orm::entity::prelude::*;
    use time::{Date, OffsetDateTime};

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "site_data_social_budgets")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) daily_cents: i64,
        pub(crate) day: Date,
        pub(crate) spent_micros: i64,
        pub(crate) halted: bool,
        pub(crate) workspace_id: Uuid,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}
