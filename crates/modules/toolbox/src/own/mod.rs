// SPDX-License-Identifier: Apache-2.0
//! Services a workspace describes itself, in the files of the catalog: its members find, price and run their tools like
//! those of the catalog. The files are data and nothing else: a tool of a workspace calls over HTTP or a tool server,
//! never code of its own, and its service is named apart from every service of the catalog.

mod keys;
pub(crate) mod openapi;
pub(crate) mod table;

use std::collections::BTreeMap;

use ever_pinler_catalog_api::{Catalog, Problem, Runs, read_files};
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_tool_template::{check_provider, check_tool};
use sea_orm::ActiveValue::Set;
use sea_orm::QueryOrder as _;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::OnConflict;
use serde_json::Value;

use table::{ActiveModel, Column, Entity, Model};

/// The most files of one service: its own file, its tools and their examples.
pub(crate) const MOST_FILES: usize = 201;
/// The most services one workspace describes.
pub(crate) const MOST_SERVICES: u64 = 50;

fn own(txn: &TenantTxn) -> Select<Entity> {
    let workspace = txn.scope().workspace().uuid();
    Entity::find().filter(Column::WorkspaceId.eq(workspace))
}

/// The services of the workspace, by their id.
pub(crate) async fn all(txn: &TenantTxn) -> Result<Vec<Model>, DbErr> {
    own(txn).order_by_asc(Column::Service).all(txn.conn()).await
}

/// How many services the workspace describes besides this one.
pub(crate) async fn others(txn: &TenantTxn, service: &str) -> Result<u64, DbErr> {
    let others = own(txn).filter(Column::Service.ne(service));
    others.count(txn.conn()).await
}

/// Writes the files of a service, in the place of those it had.
pub(crate) async fn set(txn: &TenantTxn, service: Model) -> Result<(), DbErr> {
    let mut row = ActiveModel::from(service);
    row.workspace_id = Set(txn.scope().workspace().uuid());
    let replace = OnConflict::columns([Column::WorkspaceId, Column::Service])
        .update_columns([Column::Files, Column::ChangedAt, Column::ChangedBy])
        .to_owned();
    Entity::insert(row)
        .on_conflict(replace)
        .exec_without_returning(txn.conn())
        .await
        .map(drop)
}

/// Takes a service away, and answers whether there was one.
pub(crate) async fn remove(txn: &TenantTxn, service: &str) -> Result<bool, DbErr> {
    let workspace = txn.scope().workspace().uuid();
    let gone = Entity::delete_many()
        .filter(Column::WorkspaceId.eq(workspace))
        .filter(Column::Service.eq(service))
        .exec(txn.conn())
        .await?;
    Ok(gone.rows_affected > 0)
}

/// The files of a stored service.
pub(crate) fn files_of(service: &Model) -> BTreeMap<String, String> {
    serde_json::from_value(service.files.clone()).unwrap_or_default()
}

/// Reads and checks the files of a service against the catalog it joins. Each problem names its file and field.
pub(crate) fn read(
    catalog: &Catalog,
    service: &str,
    files: &BTreeMap<String, String>,
) -> Result<Catalog, Vec<Problem>> {
    let mut problems = place_problems(service, files);
    if catalog.providers.contains_key(service) {
        let message = format!("{service} is a service of the catalog; choose another name");
        problems.push(Problem::at(provider_file(service), "id", message));
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    let (read, mut problems) = read_files(files.clone());
    let provider_file = provider_file(service);
    let Some(provider) = read.providers.get(service) else {
        problems.push(Problem::at(
            &provider_file,
            "id",
            format!("must be {service}"),
        ));
        return Err(problems);
    };
    problems.extend(check_provider(&provider_file, provider));
    problems.extend(keys::provider_problems(&provider_file, provider));
    for area in &provider.areas {
        if !catalog.areas.contains_key(area) {
            let message = format!("{area} is no area of the catalog");
            problems.push(Problem::at(&provider_file, "areas", message));
        }
    }
    for (id, tool) in &read.tools {
        let name = id.strip_prefix(&format!("{service}.")).unwrap_or(id);
        let file = format!("providers/{service}/tools/{name}.yaml");
        if tool.runs == Runs::Native {
            let message = "native tools belong to Pinler itself; use http or mcp";
            problems.push(Problem::at(&file, "runs", message));
        }
        let job = tool.does.as_ref().and_then(|job| catalog.jobs.get(job));
        if tool.does.is_some() && job.is_none() {
            problems.push(Problem::at(&file, "does", "names no job of the catalog"));
        }
        problems.extend(check_tool(&file, tool, provider, job));
        problems.extend(keys::tool_problems(&file, tool));
    }
    if problems.is_empty() {
        Ok(read)
    } else {
        Err(problems)
    }
}

/// Files may stand only in the folders of this service.
fn place_problems(service: &str, files: &BTreeMap<String, String>) -> Vec<Problem> {
    let mut problems = Vec::new();
    if !is_service_id(service) {
        let message = "must be 2 to 40 small letters, digits and hyphens";
        problems.push(Problem::at(provider_file(service), "id", message));
    }
    if files.len() > MOST_FILES {
        let message = format!("a service has at most {MOST_FILES} files");
        problems.push(Problem::at(provider_file(service), "", message));
    }
    let tools = format!("providers/{service}/tools/");
    let examples = format!("examples/{service}/");
    for path in files.keys() {
        let ending = path.rsplit_once('.').map(|(_, ending)| ending);
        let in_place = *path == provider_file(service)
            || (path.starts_with(&tools) && ending == Some("yaml"))
            || (path.starts_with(&examples) && ending == Some("json"));
        let is_flat = !path.contains("..") && path.matches('/').count() <= 3;
        if !in_place || !is_flat {
            let message =
                format!("files of this service stand in {tools}, {examples} or its provider.yaml");
            problems.push(Problem::at(path, "", message));
        }
    }
    problems
}

fn provider_file(service: &str) -> String {
    format!("providers/{service}/provider.yaml")
}

fn is_service_id(service: &str) -> bool {
    let fits = |one: char| one.is_ascii_lowercase() || one.is_ascii_digit() || one == '-';
    (2..=40).contains(&service.len()) && service.chars().all(fits) && !service.starts_with('-')
}

/// The catalog with the services of a workspace added. A service of the catalog is never replaced.
pub(crate) fn joined(catalog: &Catalog, services: &[Model]) -> Catalog {
    let mut joined = catalog.clone();
    for service in services {
        let Ok(read) = read(catalog, &service.service, &files_of(service)) else {
            continue;
        };
        joined.providers.extend(read.providers);
        joined.tools.extend(read.tools);
        joined.examples.extend(read.examples);
    }
    joined
}

/// The ids of the tools of a service, from its files.
pub(crate) fn tools_of(catalog: &Catalog, service: &Model) -> Vec<String> {
    let read = read(catalog, &service.service, &files_of(service));
    read.map_or_else(|_| Vec::new(), |read| read.tools.into_keys().collect())
}

/// The value the files are kept as.
pub(crate) fn files_value(files: &BTreeMap<String, String>) -> Value {
    serde_json::to_value(files).unwrap_or_default()
}
