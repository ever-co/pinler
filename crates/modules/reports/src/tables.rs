// SPDX-License-Identifier: Apache-2.0
//! The tables of the module: the views of reports people saved, and those of the agency reports.

use ever_pinler_core::name::TableName;
use ever_pinler_db::{DbErr, TableDecl, create_workspace_table};
use sea_orm::sea_query::{Check, Expr, ExprTrait as _, Index, Table};
use sea_orm_migration::schema::{
    integer, json_binary, text, text_null, timestamp_with_time_zone, timestamp_with_time_zone_null,
    uuid,
};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};

use crate::agency::tables as agency;

pub(crate) const SAVED_VIEWS: TableName = TableName::from_static("reports_saved_views");

/// A report with its filters, kept under a name.
pub(crate) mod view {
    use sea_orm::entity::prelude::*;
    use serde::{Deserialize, Serialize};
    use time::OffsetDateTime;
    use utoipa::ToSchema;

    /// The report a view opens.
    #[derive(
        Debug,
        Clone,
        Copy,
        PartialEq,
        Eq,
        EnumIter,
        DeriveActiveEnum,
        Serialize,
        Deserialize,
        ToSchema,
    )]
    #[sea_orm(rs_type = "String", db_type = "Text", rename_all = "kebab-case")]
    #[serde(rename_all = "kebab-case")]
    #[schema(as = SavedViewReport)]
    pub(crate) enum Report {
        /// The answers of two windows of days, compared.
        AnswerCohorts,
        /// The audits of the project, two of them compared.
        AuditHistory,
    }

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize)]
    #[sea_orm(table_name = "reports_saved_views")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) workspace_id: Uuid,
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) name: String,
        pub(crate) report: Report,
        pub(crate) filters: Json,
        /// One more with each change, so a change made on an older reading is refused.
        pub(crate) revision: i32,
        /// The request that made it, so the same request sent again finds it.
        pub(crate) request_key: Option<String>,
        /// What that request asked for.
        pub(crate) request_hash: Option<String>,
        #[serde(with = "ever_pinler_core::moment::option")]
        pub(crate) archived_at: Option<OffsetDateTime>,
        #[serde(with = "ever_pinler_core::moment")]
        pub(crate) created_at: OffsetDateTime,
        #[serde(with = "ever_pinler_core::moment")]
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

pub(crate) fn declared() -> Vec<TableDecl> {
    let mut tables = vec![TableDecl::workspace(SAVED_VIEWS).entity(view::Entity)];
    tables.extend(agency::declared());
    tables
}

pub(crate) fn migrations() -> Vec<Box<dyn MigrationTrait>> {
    vec![
        Box::new(CreateSavedViews),
        Box::new(agency::CreateAgencyReports),
    ]
}

struct CreateSavedViews;

impl MigrationName for CreateSavedViews {
    fn name(&self) -> &'static str {
        "m0001_reports"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateSavedViews {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        use view::Column as V;
        let views = Table::create()
            .table(view::Entity)
            .col(uuid(V::Id))
            .col(uuid(V::ProjectId))
            .col(text(V::Name))
            .col(text(V::Report))
            .col(json_binary(V::Filters))
            .col(integer(V::Revision))
            .col(text_null(V::RequestKey))
            .col(text_null(V::RequestHash))
            .col(timestamp_with_time_zone_null(V::ArchivedAt))
            .col(timestamp_with_time_zone(V::CreatedAt))
            .col(timestamp_with_time_zone(V::UpdatedAt))
            .primary_key(Index::create().col(V::WorkspaceId).col(V::Id))
            .check(Check::named(
                "reports_saved_views_report",
                Expr::col(V::Report).is_in(["answer-cohorts", "audit-history"]),
            ))
            .to_owned();
        create_workspace_table(manager, views).await?;
        let indexes = [
            Index::create()
                .name("reports_saved_views_request_key")
                .table(view::Entity)
                .col(V::WorkspaceId)
                .col(V::ProjectId)
                .col(V::RequestKey)
                .unique()
                .to_owned(),
            Index::create()
                .name("reports_saved_views_newest")
                .table(view::Entity)
                .col(V::WorkspaceId)
                .col(V::ProjectId)
                .col(V::UpdatedAt)
                .col(V::Id)
                .to_owned(),
        ];
        for index in indexes {
            manager.create_index(index).await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_test_utils::misplaced_columns;

    use super::*;

    #[test]
    fn every_old_column_has_its_place() {
        let columns = [
            "id",
            "project_id",
            "name",
            "report",
            "filters",
            "revision",
            "request_key",
            "request_hash",
            "archived_at",
            "created_at",
            "updated_at",
        ];
        let places = columns.map(|column| {
            let old = format!("saved_views.{column}");
            (old, format!("reports_saved_views.{column}"))
        });
        let places: Vec<_> = places
            .iter()
            .map(|(old, new)| (old.as_str(), new.as_str()))
            .collect();
        let declared = declared();
        let new: Vec<_> = declared.iter().flat_map(TableDecl::column_names).collect();
        let wrong = misplaced_columns(&["saved_views"], &places, &new);
        assert_eq!(wrong, Vec::<String>::new());
    }
}
