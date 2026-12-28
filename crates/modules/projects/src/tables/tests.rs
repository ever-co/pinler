// SPDX-License-Identifier: Apache-2.0

use ever_pinler_core::id::{IdGenerator as _, SystemIds};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::testing::{Probe, TestDatabase, broken_rule};
use ever_pinler_db::{DbErr, TableDecl, TenantTxn};
use ever_pinler_module_api::Module as _;
use ever_pinler_test_utils::{TEST_NOW, misplaced_columns, two_workspaces};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;

use super::{declared, index, ownership, problem, project};
use crate::ProjectsModule;

async fn database() -> TestDatabase {
    TestDatabase::migrated(ProjectsModule.migrations()).await
}

fn a_project(txn: &TenantTxn) -> project::ActiveModel {
    project::ActiveModel {
        id: Set(SystemIds.next()),
        workspace_id: Set(txn.scope().workspace().uuid()),
        name: Set("Acme".to_owned()),
        domain: Set("acme.example.com".to_owned()),
        market: Set("US".to_owned()),
        language: Set("pt-BR".to_owned()),
        created_at: Set(TEST_NOW),
        time_zone: Set(None),
    }
}

fn a_proof(txn: &TenantTxn, project: Uuid) -> ownership::ActiveModel {
    ownership::ActiveModel {
        project_id: Set(project),
        workspace_id: Set(txn.scope().workspace().uuid()),
        token: Set("made-up_token_0123456789".to_owned()),
        method: Set(Some(ownership::Method::Dns)),
        proven_at: Set(Some(TEST_NOW)),
        seen_at: Set(Some(TEST_NOW)),
        checked_at: Set(Some(TEST_NOW)),
        asked_at: Set(Some(TEST_NOW)),
        created_at: Set(TEST_NOW),
    }
}

fn a_problem(txn: &TenantTxn, project: Uuid, position: i32) -> problem::ActiveModel {
    problem::ActiveModel {
        project_id: Set(project),
        position: Set(position),
        workspace_id: Set(txn.scope().workspace().uuid()),
        text: Set("No record was found.".to_owned()),
    }
}

/// A project with everything that can stand beside it.
pub(crate) async fn add_one_of_each(txn: &TenantTxn) -> Result<Uuid, DbErr> {
    let project = a_project(txn).insert(txn.conn()).await?;
    let whose = index::ActiveModel {
        project_id: Set(project.id),
        workspace_id: Set(project.workspace_id),
        look_again_at: Set(Some(TEST_NOW)),
    };
    whose.insert(txn.conn()).await?;
    a_proof(txn, project.id).insert(txn.conn()).await?;
    a_problem(txn, project.id, 0).insert(txn.conn()).await?;
    Ok(project.id)
}

#[tokio::test]
async fn no_workspace_sees_the_projects_of_another() {
    let database = database().await;
    let fill = async |txn: &TenantTxn| add_one_of_each(txn).await.map(drop);
    Probe::start(&database, fill).await.expect("no leak");
}

#[tokio::test]
async fn what_belongs_to_a_project_goes_with_it() {
    let database = database().await;
    let scope = TenantScope::for_workspace(two_workspaces()[0].id);
    let txn = database.app().await.tenant_txn(&scope).await;
    let txn = txn.expect("a transaction");
    let id = add_one_of_each(&txn).await.expect("a project");
    let gone = project::Entity::delete_by_id(id).exec(txn.conn()).await;
    assert_eq!(gone.expect("an answer").rows_affected, 1);
    let left = [
        index::Entity::find().count(txn.conn()).await,
        ownership::Entity::find().count(txn.conn()).await,
        problem::Entity::find().count(txn.conn()).await,
    ];
    for count in left {
        assert_eq!(count.expect("a number"), 0);
    }
}

#[tokio::test]
async fn the_database_refuses_what_is_no_project() {
    let database = database().await;
    let scope = TenantScope::for_workspace(two_workspaces()[0].id);
    let txn = database.app().await.tenant_txn(&scope).await;
    let txn = txn.expect("a transaction");
    let with = |change: fn(&mut project::ActiveModel)| {
        let mut row = a_project(&txn);
        change(&mut row);
        row
    };
    let cases = [
        (with(|_| {}), None),
        (with(|row| row.name = Set("a".repeat(160))), None),
        (with(|row| row.name = Set(String::new())), Some("name")),
        (with(|row| row.name = Set("a".repeat(161))), Some("name")),
        (
            with(|row| row.domain = Set("Acme.example.com".to_owned())),
            Some("domain"),
        ),
        (
            with(|row| row.domain = Set("https://acme.example.com".to_owned())),
            Some("domain"),
        ),
        (
            with(|row| row.market = Set("us".to_owned())),
            Some("market"),
        ),
        (
            with(|row| row.language = Set("EN".to_owned())),
            Some("language"),
        ),
    ];
    for (row, rule) in cases {
        let shown = format!("{row:?}");
        let rule = rule.map(|one| format!("projects_projects_{one}"));
        assert_eq!(broken_rule(&txn, row).await, rule, "{shown}");
    }
}

#[tokio::test]
async fn the_database_refuses_half_a_proof() {
    let database = database().await;
    let scope = TenantScope::for_workspace(two_workspaces()[0].id);
    let txn = database.app().await.tenant_txn(&scope).await;
    let txn = txn.expect("a transaction");
    let project = a_project(&txn).insert(txn.conn()).await.expect("a project");
    let with = |change: fn(&mut ownership::ActiveModel)| {
        let mut row = a_proof(&txn, project.id);
        change(&mut row);
        row
    };
    let cases = [
        (with(|_| {}), None),
        (with(|row| row.method = Set(None)), Some("proof")),
        (with(|row| row.proven_at = Set(None)), Some("proof")),
        (with(|row| row.seen_at = Set(None)), Some("proof")),
        (with(|row| row.checked_at = Set(None)), Some("proof")),
        (
            with(|row| row.token = Set("a token".to_owned())),
            Some("token"),
        ),
    ];
    for (row, rule) in cases {
        let shown = format!("{row:?}");
        let rule = rule.map(|one| format!("projects_ownership_{one}"));
        assert_eq!(broken_rule(&txn, row).await, rule, "{shown}");
    }
    let proof = a_proof(&txn, project.id).insert(txn.conn()).await;
    let proof = proof.expect("a proof").project_id;
    let before_the_first = broken_rule(&txn, a_problem(&txn, proof, -1)).await;
    let rule = "projects_ownership_problems_position";
    assert_eq!(before_the_first.as_deref(), Some(rule));
}

#[test]
fn every_old_column_has_its_place() {
    let places = [
        ("projects.id", "projects_projects.id"),
        ("projects.tenant", "projects_projects.workspace_id"),
        ("projects.name", "projects_projects.name"),
        ("projects.domain", "projects_projects.domain"),
        ("projects.market", "projects_projects.market"),
        ("projects.language", "projects_projects.language"),
        ("projects.created_at", "projects_projects.created_at"),
        (
            "project_ownership.project_id",
            "projects_ownership.project_id",
        ),
        ("project_ownership.token", "projects_ownership.token"),
        ("project_ownership.method", "projects_ownership.method"),
        (
            "project_ownership.verified_at",
            "projects_ownership.proven_at",
        ),
        (
            "project_ownership.checked_at",
            "projects_ownership.checked_at",
        ),
        (
            "project_ownership.problems",
            "projects_ownership_problems.text",
        ),
        (
            "project_ownership.created_at",
            "projects_ownership.created_at",
        ),
    ];
    let new: Vec<_> = declared()
        .iter()
        .flat_map(TableDecl::column_names)
        .collect();
    let wrong = misplaced_columns(&["projects", "project_ownership"], &places, &new);
    assert_eq!(wrong, Vec::<String>::new());
}
