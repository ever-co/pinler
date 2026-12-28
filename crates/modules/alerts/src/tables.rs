// SPDX-License-Identifier: Apache-2.0
//! The tables of this module, as its code asks for them. Only this module reads them.

use ever_pinler_core::name::TableName;
use ever_pinler_db::{NoPolicy, TableDecl};

pub(crate) const RULES: &str = "alerts_rules";
pub(crate) const ENTRIES: &str = "alerts_entries";
pub(crate) const ENABLED: &str = "alerts_enabled";

/// The tables in the order they are made: a table comes after every table it refers to.
pub(crate) fn declared() -> Vec<TableDecl> {
    let table = |name: &'static str| TableDecl::workspace(TableName::from_static(name));
    let across = "It names, for a task of the server that works for every workspace, the projects with an enabled rule of a kind.";
    vec![
        table(RULES).entity(rule::Entity),
        table(ENTRIES).entity(entry::Entity),
        TableDecl::listed(
            TableName::from_static(ENABLED),
            NoPolicy::Installation,
            across,
        )
        .entity(enabled::Entity),
    ]
}

/// Where a delivery stands.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    sea_orm::EnumIter,
    sea_orm::DeriveActiveEnum,
    serde::Serialize,
    utoipa::ToSchema,
)]
#[sea_orm(rs_type = "String", db_type = "Text")]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Delivery {
    /// Waits for its turn.
    #[sea_orm(string_value = "queued")]
    Queued,
    /// A server is handing it to its channel.
    #[sea_orm(string_value = "delivering")]
    Delivering,
    /// In the inbox, or taken by its channel.
    #[sea_orm(string_value = "delivered")]
    Delivered,
    /// Taken by its channel for some recipients, and refused for others.
    #[sea_orm(string_value = "partly-delivered")]
    PartlyDelivered,
    /// Three attempts failed, or its channel refused it.
    #[sea_orm(string_value = "failed")]
    Failed,
    /// Not sent: the rule was paused, or the channel is gone or no longer granted.
    #[sea_orm(string_value = "suppressed")]
    Suppressed,
}

impl Delivery {
    /// Whether its channel took it, for all recipients or for some.
    pub(crate) const fn is_taken(self) -> bool {
        matches!(self, Self::Delivered | Self::PartlyDelivered)
    }

    /// Whether "try again" queues it once more.
    pub(crate) const fn may_retry(self) -> bool {
        matches!(self, Self::Failed | Self::Suppressed)
    }
}

/// What a project hears about, and where.
pub(crate) mod rule {
    use sea_orm::entity::prelude::*;
    use time::OffsetDateTime;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "alerts_rules")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) project_id: Uuid,
        /// The kind of alert, as a module of the build declares it.
        pub(crate) kind: String,
        /// The inbox, or the id of a channel the operator loaded.
        pub(crate) channel: String,
        pub(crate) enabled: bool,
        pub(crate) workspace_id: Uuid,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// One alert of one rule: in the inbox, or on its way to a channel.
pub(crate) mod entry {
    use sea_orm::entity::prelude::*;
    use time::OffsetDateTime;

    use super::Delivery;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "alerts_entries")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) rule_id: Uuid,
        /// The event that raised it: a repeat of the event finds it here.
        pub(crate) event_id: Uuid,
        /// The run that raised it, when a run did.
        pub(crate) run_id: Option<Uuid>,
        /// The run a rank change is compared with.
        pub(crate) earlier_run_id: Option<Uuid>,
        pub(crate) kind: String,
        pub(crate) channel: String,
        pub(crate) previous_position: Option<i32>,
        pub(crate) current_position: Option<i32>,
        pub(crate) observed_at: OffsetDateTime,
        pub(crate) read_at: Option<OffsetDateTime>,
        pub(crate) delivery: Delivery,
        pub(crate) attempts: i32,
        pub(crate) delivered_at: Option<OffsetDateTime>,
        /// The one person it is for; everybody of the project without one.
        pub(crate) person_id: Option<Uuid>,
        /// What it says beyond its headline, a line each.
        pub(crate) details: Option<Vec<String>>,
        pub(crate) workspace_id: Uuid,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// An enabled rule, seen from every workspace: the projects that want a kind.
pub(crate) mod enabled {
    use sea_orm::entity::prelude::*;
    use time::OffsetDateTime;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "alerts_enabled")]
    pub(crate) struct Model {
        /// The rule.
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) kind: String,
        pub(crate) project_id: Uuid,
        pub(crate) workspace_id: Uuid,
        pub(crate) created_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

#[cfg(test)]
pub(crate) mod tests;
