// SPDX-License-Identifier: Apache-2.0
//! The work of the module: imports, checks of the index and the quota they use.

/// What the index knows of one page, and when it is asked again.
pub(crate) mod index_state {
    use sea_orm::entity::prelude::*;
    use time::OffsetDateTime;

    use crate::tables::kinds::{AskedBy, IndexState};

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "site_data_index_states")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) connection_id: Uuid,
        pub(crate) page: String,
        pub(crate) state: IndexState,
        pub(crate) verdict: Option<String>,
        pub(crate) coverage: Option<String>,
        pub(crate) last_crawl_at: Option<OffsetDateTime>,
        pub(crate) report_link: Option<String>,
        pub(crate) checked_at: Option<OffsetDateTime>,
        pub(crate) next_check_at: Option<OffsetDateTime>,
        pub(crate) asked_by: AskedBy,
        pub(crate) reason: Option<String>,
        pub(crate) attempts: i32,
        pub(crate) workspace_id: Uuid,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// How much of a daily quota of a source one connection used.
pub(crate) mod quota_day {
    use sea_orm::entity::prelude::*;
    use time::{Date, OffsetDateTime};

    use crate::tables::kinds::QuotaKind;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "site_data_quota_days")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) connection_id: Uuid,
        pub(crate) day: Date,
        pub(crate) kind: QuotaKind,
        pub(crate) used: i32,
        pub(crate) used_by_people: i32,
        pub(crate) workspace_id: Uuid,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// One import of a range of days of one connection.
pub(crate) mod import {
    use sea_orm::entity::prelude::*;
    use time::{Date, OffsetDateTime};

    use crate::tables::kinds::{Data, ImportKind, ImportState};

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "site_data_imports")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) connection_id: Uuid,
        pub(crate) kind: ImportKind,
        pub(crate) data: Data,
        pub(crate) from_day: Date,
        pub(crate) to_day: Date,
        /// The day read next; nothing once every day was read.
        pub(crate) next_day: Option<Date>,
        pub(crate) state: ImportState,
        pub(crate) days_done: i32,
        pub(crate) days_total: i32,
        pub(crate) reason: Option<String>,
        pub(crate) started_at: Option<OffsetDateTime>,
        pub(crate) finished_at: Option<OffsetDateTime>,
        pub(crate) workspace_id: Uuid,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}
