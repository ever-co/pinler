// SPDX-License-Identifier: Apache-2.0
//! What a project connected, and the words of its brand.

/// One property of one source, read for one project.
pub(crate) mod connection {
    use sea_orm::entity::prelude::*;
    use time::OffsetDateTime;

    use crate::tables::kinds::ConnectionState;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "site_data_connections")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) project_id: Uuid,
        /// The host of the project's site when it was connected; rows of other hosts are dropped.
        pub(crate) site_host: String,
        pub(crate) plugin_id: String,
        /// The account of the plugin host, where the workspace has more than one.
        pub(crate) account_id: Option<Uuid>,
        pub(crate) property: String,
        pub(crate) property_label: String,
        pub(crate) scope_kind: String,
        pub(crate) scope_value: String,
        pub(crate) gives_search: bool,
        pub(crate) gives_visits: bool,
        pub(crate) gives_index: bool,
        pub(crate) engine: Option<String>,
        pub(crate) state: ConnectionState,
        pub(crate) state_reason: Option<String>,
        pub(crate) revision: i64,
        pub(crate) workspace_id: Uuid,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// A word of the brand of a project, which makes a query a brand query.
pub(crate) mod brand_term {
    use sea_orm::entity::prelude::*;
    use time::OffsetDateTime;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "site_data_brand_terms")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) term: String,
        /// The term without its spaces: two terms with the same key are one.
        pub(crate) term_key: String,
        pub(crate) workspace_id: Uuid,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}
