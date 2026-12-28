// SPDX-License-Identifier: Apache-2.0
//! The tables of the agency reports.
//!
//! The report and the sources a link shows belong to the agency. An approval belongs to two workspaces at once, and a
//! code or a token is asked before anyone knows the workspace, so those two tables have no row policy: every question
//! to them names the workspace it is asked for.

use ever_pinler_core::name::TableName;
use ever_pinler_db::{DbErr, NoPolicy, TableDecl, create_workspace_table, reference_to_workspace};
use sea_orm::sea_query::{Check, ConditionalStatement as _, Expr, ExprTrait as _, Index, Table};
use sea_orm_migration::schema::{
    text, timestamp_with_time_zone, timestamp_with_time_zone_null, uuid,
};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};

pub(crate) const REPORTS: TableName = TableName::from_static("reports_agency_reports");
pub(crate) const LINKS: TableName = TableName::from_static("reports_agency_links");
pub(crate) const APPROVALS: TableName = TableName::from_static("reports_agency_approvals");
pub(crate) const CHOSEN: TableName = TableName::from_static("reports_agency_chosen_sources");

/// A report of an agency, kept in one of its projects.
pub(crate) mod report {
    use sea_orm::entity::prelude::*;
    use time::OffsetDateTime;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "reports_agency_reports")]
    pub(crate) struct Model {
        /// The agency.
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) workspace_id: Uuid,
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) title: String,
        pub(crate) created_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// The invitation code and the link of a report. A new one takes the place of the old one of its kind.
pub(crate) mod link {
    use sea_orm::entity::prelude::*;
    use time::OffsetDateTime;

    /// What a code or a token opens.
    #[derive(
        Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, EnumIter, DeriveActiveEnum,
    )]
    #[sea_orm(rs_type = "String", db_type = "Text", rename_all = "kebab-case")]
    pub(crate) enum Kind {
        /// A project may approve sharing with the report.
        Invite,
        /// A reader without an account may read the report.
        Share,
    }

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "reports_agency_links")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) report_id: Uuid,
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) kind: Kind,
        /// The agency.
        pub(crate) workspace_id: Uuid,
        /// The digest of the code or the token, which is shown once.
        pub(crate) digest: String,
        pub(crate) ends_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// The yes of a project to share its counts with a report. A withdrawn one stays as the record of what was given, and
/// a new yes is a new row, so a link made for the old one never shows it.
pub(crate) mod approval {
    use sea_orm::entity::prelude::*;
    use serde::{Deserialize, Serialize};
    use time::OffsetDateTime;
    use utoipa::ToSchema;

    /// What an approval shares.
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
    #[schema(as = AgencyDataset)]
    pub(crate) enum Dataset {
        /// How many answers of the project fall in each bucket of cited sources.
        AnswerCitationEvidence,
    }

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize)]
    #[sea_orm(table_name = "reports_agency_approvals")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) report_id: Uuid,
        /// The agency.
        pub(crate) report_workspace_id: Uuid,
        /// The title the report had when the project approved it.
        pub(crate) report_title: String,
        /// The project that shares.
        pub(crate) project_id: Uuid,
        /// The workspace that approved it.
        pub(crate) workspace_id: Uuid,
        pub(crate) dataset: Dataset,
        /// What the agency and its readers call the project.
        pub(crate) label: String,
        #[serde(with = "ever_pinler_core::moment")]
        pub(crate) approved_at: OffsetDateTime,
        #[serde(with = "ever_pinler_core::moment::option")]
        pub(crate) withdrawn_at: Option<OffsetDateTime>,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// The approvals the link of a report shows.
pub(crate) mod chosen {
    #![allow(
        clippy::struct_field_names,
        reason = "each column is the id of another record"
    )]

    use sea_orm::entity::prelude::*;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "reports_agency_chosen_sources")]
    pub(crate) struct Model {
        /// The agency.
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) workspace_id: Uuid,
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) report_id: Uuid,
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) approval_id: Uuid,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

pub(crate) fn declared() -> Vec<TableDecl> {
    vec![
        TableDecl::workspace(REPORTS).entity(report::Entity),
        TableDecl::listed(
            LINKS,
            NoPolicy::BeforeWorkspace,
            "A code or a token is all its holder has, and it names the report and the agency.",
        )
        .entity(link::Entity),
        TableDecl::listed(
            APPROVALS,
            NoPolicy::BeforeWorkspace,
            "An approval belongs to two workspaces: the client gives and withdraws it, and the agency reads it.",
        )
        .entity(approval::Entity),
        TableDecl::workspace(CHOSEN).entity(chosen::Entity),
    ]
}

pub(crate) struct CreateAgencyReports;

impl MigrationName for CreateAgencyReports {
    fn name(&self) -> &'static str {
        "m0002_agency_reports"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateAgencyReports {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        reports(manager).await?;
        links(manager).await?;
        approvals(manager).await?;
        chosen_sources(manager).await
    }
}

async fn reports(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use report::Column as R;
    let reports = Table::create()
        .table(report::Entity)
        .col(uuid(R::Id))
        .col(uuid(R::ProjectId))
        .col(text(R::Title))
        .col(timestamp_with_time_zone(R::CreatedAt))
        .primary_key(Index::create().col(R::WorkspaceId).col(R::Id))
        .to_owned();
    create_workspace_table(manager, reports).await?;
    let newest = Index::create()
        .name("reports_agency_reports_newest")
        .table(report::Entity)
        .col(R::WorkspaceId)
        .col(R::ProjectId)
        .col(R::CreatedAt)
        .col(R::Id)
        .to_owned();
    manager.create_index(newest).await
}

async fn links(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use link::Column as L;
    let mut agency = reference_to_workspace(LINKS.as_str());
    let links = Table::create()
        .table(link::Entity)
        .col(uuid(L::ReportId))
        .col(text(L::Kind))
        .col(uuid(L::WorkspaceId))
        .col(text(L::Digest))
        .col(timestamp_with_time_zone(L::EndsAt))
        .primary_key(Index::create().col(L::ReportId).col(L::Kind))
        .foreign_key(&mut agency)
        .check(Check::named(
            "reports_agency_links_kind",
            Expr::col(L::Kind).is_in(["invite", "share"]),
        ))
        .to_owned();
    manager.create_table(links).await?;
    let digest = Index::create()
        .name("reports_agency_links_digest")
        .table(link::Entity)
        .col(L::Digest)
        .unique()
        .to_owned();
    let agency = Index::create()
        .name("reports_agency_links_workspace")
        .table(link::Entity)
        .col(L::WorkspaceId)
        .to_owned();
    manager.create_index(digest).await?;
    manager.create_index(agency).await
}

async fn approvals(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use approval::Column as A;
    let mut client = reference_to_workspace(APPROVALS.as_str());
    let approvals = Table::create()
        .table(approval::Entity)
        .col(uuid(A::Id).primary_key())
        .col(uuid(A::ReportId))
        .col(uuid(A::ReportWorkspaceId))
        .col(text(A::ReportTitle))
        .col(uuid(A::ProjectId))
        .col(uuid(A::WorkspaceId))
        .col(text(A::Dataset))
        .col(text(A::Label))
        .col(timestamp_with_time_zone(A::ApprovedAt))
        .col(timestamp_with_time_zone_null(A::WithdrawnAt))
        .foreign_key(&mut client)
        .check(Check::named(
            "reports_agency_approvals_dataset",
            Expr::col(A::Dataset).is_in(["answer-citation-evidence"]),
        ))
        .to_owned();
    manager.create_table(approvals).await?;
    let live = Index::create()
        .name("reports_agency_approvals_live")
        .table(approval::Entity)
        .col(A::ReportId)
        .col(A::ProjectId)
        .unique()
        .and_where(Expr::col(A::WithdrawnAt).is_null())
        .to_owned();
    let given = Index::create()
        .name("reports_agency_approvals_given")
        .table(approval::Entity)
        .col(A::WorkspaceId)
        .col(A::ProjectId)
        .col(A::ApprovedAt)
        .col(A::Id)
        .to_owned();
    let received = Index::create()
        .name("reports_agency_approvals_received")
        .table(approval::Entity)
        .col(A::ReportWorkspaceId)
        .to_owned();
    for index in [live, given, received] {
        manager.create_index(index).await?;
    }
    Ok(())
}

async fn chosen_sources(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use chosen::Column as C;
    let chosen = Table::create()
        .table(chosen::Entity)
        .col(uuid(C::ReportId))
        .col(uuid(C::ApprovalId))
        .primary_key(
            Index::create()
                .col(C::WorkspaceId)
                .col(C::ReportId)
                .col(C::ApprovalId),
        )
        .to_owned();
    create_workspace_table(manager, chosen).await
}

#[cfg(test)]
mod tests {
    use ever_pinler_test_utils::misplaced_columns;

    use super::*;

    #[test]
    fn every_old_column_has_its_place() {
        let places = [
            ("agency_reports.id", "reports_agency_reports.id"),
            (
                "agency_reports.owner_tenant",
                "reports_agency_reports.workspace_id",
            ),
            (
                "agency_reports.owner_project_id",
                "reports_agency_reports.project_id",
            ),
            ("agency_reports.title", "reports_agency_reports.title"),
            (
                "agency_reports.created_at",
                "reports_agency_reports.created_at",
            ),
            ("agency_reports.invite_hash", "reports_agency_links.digest"),
            (
                "agency_reports.invite_expires_at",
                "reports_agency_links.ends_at",
            ),
            ("agency_reports.share_hash", "reports_agency_links.digest"),
            (
                "agency_reports.share_expires_at",
                "reports_agency_links.ends_at",
            ),
            (
                "agency_reports.share_sources",
                "reports_agency_chosen_sources.approval_id",
            ),
            (
                "agency_sources.report_id",
                "reports_agency_approvals.report_id",
            ),
            (
                "agency_sources.project_id",
                "reports_agency_approvals.project_id",
            ),
            (
                "agency_sources.approved_by_tenant",
                "reports_agency_approvals.workspace_id",
            ),
            ("agency_sources.approval_id", "reports_agency_approvals.id"),
            ("agency_sources.label", "reports_agency_approvals.label"),
            ("agency_sources.dataset", "reports_agency_approvals.dataset"),
            (
                "agency_sources.approved_at",
                "reports_agency_approvals.approved_at",
            ),
            (
                "agency_sources.revoked_at",
                "reports_agency_approvals.withdrawn_at",
            ),
        ];
        let declared = declared();
        let new: Vec<_> = declared.iter().flat_map(TableDecl::column_names).collect();
        let wrong = misplaced_columns(&["agency_reports", "agency_sources"], &places, &new);
        assert_eq!(wrong, Vec::<String>::new());
    }
}
