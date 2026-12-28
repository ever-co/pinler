// SPDX-License-Identifier: Apache-2.0
//! The operations of the module: their addresses, who may call them, and the tools agents get of them.

mod approval;
mod checks;
mod comparison;
mod fields;
mod input;
mod items;
mod links;
mod question;
mod refusals;
mod room;
mod texts;
mod tools;
mod versions;
mod views;
mod who;

#[cfg(test)]
mod tests;

use ever_pinler_core::access::AccessRule;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_http::{ApiResult, ModuleRouter, OperationPolicy, routes};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::{Project, ProjectId, Projects};
use ever_pinler_workspaces_api::KeyScope;
use uuid::Uuid;

use crate::access::{APPROVE, EDIT, READ};

pub(crate) fn router() -> ModuleRouter<ModuleContext> {
    let people = AccessRule::signed_in().browser_too();
    let readers = people
        .clone()
        .needs(READ)
        .integration(KeyScope::Read.name());
    let writers = people
        .clone()
        .needs(EDIT)
        .integration(KeyScope::Research.name());
    // A key gets as far as the answer that says where a person approves.
    let approvers = people
        .needs(APPROVE)
        .account_to("approve texts")
        .not_in_demo("Nobody approves texts in the public demo.")
        .integration(KeyScope::Research.name())
        .approves("/projects/{id}/campaigns/templates/{templateId}/approve");
    let read = |tool| OperationPolicy::new(readers.clone(), tool);
    // It takes a text and changes nothing, so whoever reads may ask.
    let look = |tool| OperationPolicy::new(readers.clone().viewers_too(), tool);
    let write = |tool| OperationPolicy::new(writers.clone(), tool);
    let decide = |tool| OperationPolicy::new(approvers.clone(), tool);
    ModuleRouter::new()
        .route(routes!(items::list_templates), read(tools::list()))
        .route(routes!(items::create_template), write(tools::create()))
        .route(
            routes!(items::copy_templates_from_project),
            write(tools::copy_from()),
        )
        .route(routes!(items::archive_templates), write(tools::archive()))
        .route(routes!(items::restore_templates), write(tools::restore()))
        .route(routes!(fields::list_template_fields), read(tools::fields()))
        .route(routes!(items::get_template), read(tools::get()))
        .route(routes!(items::update_template), write(tools::update()))
        .route(routes!(items::delete_template), write(tools::delete()))
        .route(routes!(items::copy_template), write(tools::copy()))
        .route(routes!(texts::get_template_text), read(tools::get_text()))
        .route(
            routes!(texts::save_template_text),
            write(tools::save_text()),
        )
        .route(
            routes!(texts::discard_template_text),
            write(tools::discard_text()),
        )
        .route(
            routes!(checks::check_template_text),
            look(tools::check_text()),
        )
        .route(
            routes!(links::try_template_links),
            write(tools::try_links()),
        )
        .route(
            routes!(versions::save_template_version),
            write(tools::save_version()),
        )
        .route(routes!(room::read_template_room), read(tools::room()))
        .route(
            routes!(room::remove_old_template_versions),
            write(tools::remove_old_versions()),
        )
        .route(
            routes!(question::stop_asking_for_template_approval),
            write(tools::stop_asking()),
        )
        .route(
            routes!(versions::list_template_versions),
            read(tools::list_versions()),
        )
        .route(
            routes!(versions::get_template_version),
            read(tools::get_version()),
        )
        .route(
            routes!(comparison::compare_template_versions),
            read(tools::compare_versions()),
        )
        .route(
            routes!(versions::reuse_template_version),
            write(tools::reuse_version()),
        )
        .route(
            routes!(approval::read_template_for_approval),
            read(tools::read_for_approval()),
        )
        .route(
            routes!(approval::approve_template),
            decide(tools::approve()),
        )
        .route(
            routes!(approval::withdraw_template_approval),
            decide(tools::withdraw()),
        )
}

/// A project of the caller, with a transaction of its workspace.
struct Opened {
    txn: TenantTxn,
    project: Project,
}

/// Finds the project in the caller's workspace, or answers as the projects module does when it is not there.
async fn open(cx: &ModuleContext, caller: &Principal, id: Uuid) -> ApiResult<Opened> {
    let project = project_of(cx, caller, id).await?;
    let txn = cx.txn(&TenantScope::of(caller)).await?;
    Ok(Opened { txn, project })
}

async fn project_of(cx: &ModuleContext, caller: &Principal, id: Uuid) -> ApiResult<Project> {
    let projects = cx.service::<dyn Projects>(&TenantScope::of(caller)).await?;
    let call = cx.call(&caller.workspace);
    Ok(projects.find(&call, ProjectId::from(id)).await??)
}
