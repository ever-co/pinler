// SPDX-License-Identifier: Apache-2.0
//! Every query of this module on its projects.

pub(crate) mod proofs;

use ever_pinler_core::id::WorkspaceId;
use ever_pinler_db::{DbErr, TenantTxn, Txn};
use ever_pinler_projects_api::{Project, ProjectDetails, ProjectId, ProjectPage};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::Expr;
use sea_orm::{QueryOrder as _, QuerySelect as _};
use time::OffsetDateTime;

use crate::tables::{index, project};

impl From<project::Model> for Project {
    fn from(row: project::Model) -> Self {
        Self {
            id: ProjectId(row.id),
            workspace_id: WorkspaceId(row.workspace_id),
            name: row.name,
            domain: row.domain,
            market: row.market,
            language: row.language,
            created_at: row.created_at,
        }
    }
}

fn own(txn: &TenantTxn) -> Select<project::Entity> {
    let workspace = txn.scope().workspace().uuid();
    project::Entity::find().filter(project::Column::WorkspaceId.eq(workspace))
}

pub(crate) async fn find(txn: &TenantTxn, id: ProjectId) -> Result<Option<Project>, DbErr> {
    let query = own(txn).filter(project::Column::Id.eq(id.uuid()));
    let found = query.one(txn.conn()).await?;
    Ok(found.map(Project::from))
}

/// Those of these projects that belong to the workspace, in no order.
pub(crate) async fn find_all(txn: &TenantTxn, ids: &[ProjectId]) -> Result<Vec<Project>, DbErr> {
    let ids = ids.iter().map(|id| id.uuid());
    let query = own(txn).filter(project::Column::Id.is_in(ids));
    let found = query.all(txn.conn()).await?;
    Ok(found.into_iter().map(Project::from).collect())
}

/// The project, which nobody changes from now until the transaction ends. Others may hold it the same way at once; this
/// waits only for a caller who holds it alone, as the old product read it `FOR SHARE`.
pub(crate) async fn hold_shared(txn: &TenantTxn, id: ProjectId) -> Result<Option<Project>, DbErr> {
    let query = own(txn).filter(project::Column::Id.eq(id.uuid()));
    let held = query.lock_shared().one(txn.conn()).await?;
    Ok(held.map(Project::from))
}

/// The project, which nobody changes or holds from now until the transaction ends. The row is written as it is, so this
/// waits for whoever holds it, and the next one waits for this.
pub(crate) async fn hold_alone(txn: &TenantTxn, id: ProjectId) -> Result<Option<Project>, DbErr> {
    let workspace = txn.scope().workspace().uuid();
    let same_name = Expr::col(project::Column::Name);
    let held = project::Entity::update_many()
        .col_expr(project::Column::Name, same_name)
        .filter(project::Column::WorkspaceId.eq(workspace))
        .filter(project::Column::Id.eq(id.uuid()))
        .exec_with_returning(txn.conn())
        .await?;
    Ok(held.into_iter().next().map(Project::from))
}

/// The time zone somebody chose for a project. The outer nothing: there is no such project here.
pub(crate) async fn time_zone(
    txn: &TenantTxn,
    id: ProjectId,
) -> Result<Option<Option<String>>, DbErr> {
    let query = own(txn).filter(project::Column::Id.eq(id.uuid()));
    let found = query.one(txn.conn()).await?;
    Ok(found.map(|project| project.time_zone))
}

/// Keeps the time zone of a project, or that nobody chose one.
pub(crate) async fn set_time_zone(
    txn: &TenantTxn,
    id: ProjectId,
    name: Option<String>,
) -> Result<(), DbErr> {
    let workspace = txn.scope().workspace().uuid();
    project::Entity::update_many()
        .col_expr(project::Column::TimeZone, Expr::value(name))
        .filter(project::Column::WorkspaceId.eq(workspace))
        .filter(project::Column::Id.eq(id.uuid()))
        .exec(txn.conn())
        .await?;
    Ok(())
}

pub(crate) async fn set_name(txn: &TenantTxn, id: ProjectId, name: &str) -> Result<(), DbErr> {
    let workspace = txn.scope().workspace().uuid();
    project::Entity::update_many()
        .col_expr(project::Column::Name, Expr::value(name))
        .filter(project::Column::WorkspaceId.eq(workspace))
        .filter(project::Column::Id.eq(id.uuid()))
        .exec(txn.conn())
        .await?;
    Ok(())
}

/// The newest first.
pub(crate) async fn list(txn: &TenantTxn, page: ProjectPage) -> Result<Vec<Project>, DbErr> {
    let query = own(txn)
        .order_by_desc(project::Column::CreatedAt)
        .order_by_desc(project::Column::Id)
        .limit(page.limit)
        .offset(page.offset);
    let found = query.all(txn.conn()).await?;
    Ok(found.into_iter().map(Project::from).collect())
}

pub(crate) async fn count(txn: &TenantTxn) -> Result<u64, DbErr> {
    own(txn).count(txn.conn()).await
}

/// Adds a project, and its line in the index beside it.
pub(crate) async fn add(
    txn: &TenantTxn,
    id: ProjectId,
    details: ProjectDetails,
    now: OffsetDateTime,
) -> Result<Project, DbErr> {
    let workspace = txn.scope().workspace().uuid();
    let row = project::ActiveModel {
        id: Set(id.uuid()),
        workspace_id: Set(workspace),
        name: Set(details.name),
        domain: Set(details.domain),
        market: Set(details.market),
        language: Set(details.language),
        created_at: Set(now),
        time_zone: Set(None),
    };
    let added = row.insert(txn.conn()).await?;
    let line = index::ActiveModel {
        project_id: Set(id.uuid()),
        workspace_id: Set(workspace),
        look_again_at: Set(None),
    };
    line.insert(txn.conn()).await?;
    Ok(added.into())
}

/// Whose these projects are. One that does not exist is left out.
pub(crate) async fn workspaces_of(
    txn: &Txn,
    ids: &[ProjectId],
) -> Result<Vec<(ProjectId, WorkspaceId)>, DbErr> {
    let ids = ids.iter().map(|id| id.uuid());
    let lines = index::Entity::find()
        .filter(index::Column::ProjectId.is_in(ids))
        .all(txn.conn())
        .await?;
    let pair = |line: index::Model| (ProjectId(line.project_id), WorkspaceId(line.workspace_id));
    Ok(lines.into_iter().map(pair).collect())
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::id::{IdGenerator as _, SystemIds};
    use ever_pinler_db::testing::{Probe, TestDatabase};
    use ever_pinler_module_api::Module as _;
    use ever_pinler_projects_api::testing::new_project;
    use ever_pinler_test_utils::TEST_NOW;

    use super::*;
    use crate::ProjectsModule;
    use crate::tables::{ownership, problem};

    /// One project with a proof that has a problem.
    async fn fill(txn: &TenantTxn) -> Result<(), DbErr> {
        let details = new_project(1).check().expect("a project");
        let id = ProjectId(SystemIds.next());
        let project = add(txn, id, details, TEST_NOW).await?;
        let proof = ownership::ActiveModel {
            project_id: Set(project.id.uuid()),
            workspace_id: Set(project.workspace_id.uuid()),
            token: Set("made-up_token_0123456789".to_owned()),
            method: Set(None),
            proven_at: Set(None),
            seen_at: Set(None),
            checked_at: Set(Some(TEST_NOW)),
            asked_at: Set(None),
            created_at: Set(TEST_NOW),
        };
        proof.insert(txn.conn()).await?;
        let missed = problem::ActiveModel {
            project_id: Set(project.id.uuid()),
            position: Set(0),
            workspace_id: Set(project.workspace_id.uuid()),
            text: Set("No record was found.".to_owned()),
        };
        missed.insert(txn.conn()).await?;
        Ok(())
    }

    #[tokio::test]
    async fn no_query_reaches_the_projects_of_another_workspace() {
        let database = TestDatabase::migrated(ProjectsModule.migrations()).await;
        let probe = Probe::start(&database, fill).await.expect("no leak");
        let table = ever_pinler_core::name::TableName::from_static("projects_projects");
        let theirs = probe.ids_of_the_other(&table).await;
        let theirs = ProjectId(theirs.expect("the project of the other one")[0]);
        let page = ProjectPage::default();

        let one = async |txn: &TenantTxn| find(txn, theirs).await;
        probe.read("a project", one).await.expect("no leak");
        let several = async |txn: &TenantTxn| find_all(txn, &[theirs]).await;
        probe.read("several", several).await.expect("no leak");
        let newest = async |txn: &TenantTxn| list(txn, page).await;
        probe.read("the list", newest).await.expect("no leak");
        let zone = async |txn: &TenantTxn| time_zone(txn, theirs).await;
        probe.read("the time zone", zone).await.expect("no leak");
        let choose = async |txn: &TenantTxn| {
            let berlin = Some("Europe/Berlin".to_owned());
            set_time_zone(txn, theirs, berlin).await
        };
        let chosen = probe.write("choose a time zone", choose).await;
        chosen.expect("no leak");
        let rename = async |txn: &TenantTxn| set_name(txn, theirs, "Shop").await;
        let renamed = probe.write("rename a project", rename).await;
        renamed.expect("no leak");
        let number = async |txn: &TenantTxn| count(txn).await;
        probe.read("the number", number).await.expect("no leak");
        let shared = async |txn: &TenantTxn| hold_shared(txn, theirs).await;
        probe
            .read("hold a project with others", shared)
            .await
            .expect("no leak");
        let alone = async |txn: &TenantTxn| hold_alone(txn, theirs).await.map(drop);
        probe
            .write("hold a project alone", alone)
            .await
            .expect("no leak");
        let proof = async |txn: &TenantTxn| proofs::find(txn, theirs).await;
        probe.read("a proof", proof).await.expect("no leak");
        let token = "another-token_0123456789".to_owned();
        let begun =
            async |txn: &TenantTxn| proofs::begin(txn, theirs, token.clone(), TEST_NOW).await;
        let begun = probe.write("the token of a proof", begun).await;
        begun.expect("no leak");
        let looks = async |txn: &TenantTxn| proofs::may_look(txn, theirs, TEST_NOW).await.map(drop);
        let looks = probe.write("the time of a look", looks).await;
        looks.expect("no leak");
        let proven = proofs::Checked::Proven(ownership::Method::Dns);
        let saved =
            async |txn: &TenantTxn| proofs::save(txn, theirs, proven.clone(), TEST_NOW).await;
        let saved = probe.write("what a check found", saved).await;
        saved.expect("no leak");
        let later = async |txn: &TenantTxn| proofs::look_again(txn, theirs, Some(TEST_NOW)).await;
        let later = probe.write("the time of the next look", later).await;
        later.expect("no leak");
    }
}
