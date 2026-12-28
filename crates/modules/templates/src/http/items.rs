// SPDX-License-Identifier: Apache-2.0
//! The list of templates: seen, made, copied, renamed, archived and deleted.

use std::collections::HashSet;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::FieldProblem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_http::{ApiError, ApiResult, Body, Paging, Path, Query};
use ever_pinler_module_api::{MAX_CARDS, ModuleContext};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_templates_api::{check_template, template_not_found};
use ever_pinler_turns_api::HowClosed;
use serde_json::json;
use uuid::Uuid;

use super::input::{
    Chosen, CopyName, DeleteOnly, FromProject, ListFilter, NewTemplate, TemplateChanges, each_once,
};
use super::refusals::{belongs_elsewhere, changed_since, has_history, limit_reached, name_in_use};
use super::room::stay_within;
use super::views::{
    ListAnswer, MovedView, Owners, TemplateView, TemplatesView, goals_view, owner_of,
};
use super::who::{Names, moment};
use super::{Opened, open, project_of};
use crate::items::{self, Archived, Changed, Line, MOST, NewItem, Page};
use crate::tables::item;
use crate::turn;

/// List the templates of a project
///
/// The last changed come first, whether the template itself or one of its texts changed. The words of the texts are not
/// in the list.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/templates",
    operation_id = "listTemplates",
    tag = "Templates",
    params(("id" = Uuid, Path, description = "The project."), ListFilter, Paging),
    responses((status = 200, description = "Successful response.", body = ListAnswer))
)]
pub(super) async fn list_templates(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(filter): Query<ListFilter>,
    Query(paging): Query<Paging>,
) -> ApiResult<Json<ListAnswer>> {
    let filter = filter.checked()?;
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let chosen = filter.chosen.as_ref().map_or(0, Vec::len);
    let page = Page {
        limit: paging.limit().max(chosen as u64),
        offset: paging.offset(),
    };
    let lines = items::list(&txn, project.id, &filter, page).await?;
    let goals = items::goals(&txn, project.id, &filter).await?;
    txn.rollback().await?;
    let total = match &filter.goal {
        Some(goal) => goals.get(&Some(goal.clone())).copied().unwrap_or_default(),
        None => goals.values().sum(),
    };
    Ok(Json(ListAnswer {
        templates: views(&cx, &caller, project.id, lines).await?,
        total,
        goals: goals_view(goals),
    }))
}

/// Make an empty template
///
/// It has an empty draft in its first language. Nobody can send it before a person approved a version of it.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/templates",
    operation_id = "createTemplate",
    tag = "Templates",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = NewTemplate,
    responses((status = 201, description = "The template.", body = TemplateView))
)]
pub(super) async fn create_template(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<NewTemplate>,
) -> ApiResult<(StatusCode, Json<TemplateView>)> {
    input.check()?;
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    room_for(&txn, project.id, 1).await?;
    let new = NewItem {
        id: cx.ids().next(),
        project: project.id,
        kind: input.kind.into(),
        name: input.name,
        description: input.description.unwrap_or_default(),
        goal: input.goal,
        language: input.language.unwrap_or(project.language),
        origin: None,
    };
    let (template, language) = (new.id, new.language.clone());
    let moment = moment(&cx, &caller);
    if !items::create(&txn, vec![new], &moment).await? {
        return Err(name_in_use().into());
    }
    items::begin_draft(&txn, template, language, &moment).await?;
    let made = kept(&cx, &caller, project.id, txn, &[template]).await?;
    Ok((StatusCode::CREATED, only(made)?))
}

/// Read one template
///
/// It says where the text of each language stands. The words are read for one language at a time.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/templates/{templateId}",
    operation_id = "getTemplate",
    tag = "Templates",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("templateId" = Uuid, Path, description = "The template."),
    ),
    responses((status = 200, description = "Successful response.", body = TemplateView))
)]
pub(super) async fn get_template(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, template)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<TemplateView>> {
    let Found { txn, project, row } = found(&cx, &caller, id, template).await?;
    let lines = items::lines_of(&txn, &[row.id]).await?;
    txn.rollback().await?;
    only(views(&cx, &caller, project, lines).await?)
}

/// Rename a template or change its description, goal or main language
///
/// The revision says what was read. When somebody else changed the template since, nothing is kept and the answer names
/// them.
#[utoipa::path(
    patch,
    path = "/v1/projects/{id}/templates/{templateId}",
    operation_id = "updateTemplate",
    tag = "Templates",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("templateId" = Uuid, Path, description = "The template."),
    ),
    request_body = TemplateChanges,
    responses((status = 200, description = "Successful response.", body = TemplateView))
)]
pub(super) async fn update_template(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, template)): Path<(Uuid, Uuid)>,
    Body(input): Body<TemplateChanges>,
) -> ApiResult<Json<TemplateView>> {
    let Found { txn, project, row } = own(&cx, &caller, id, template).await?;
    let revision = input.revision;
    let lines = items::lines_of(&txn, &[row.id]).await?;
    let texts = lines.into_iter().flat_map(|line| line.texts);
    let changes = input.checked(texts.map(|text| text.language))?;
    let moment = moment(&cx, &caller);
    match items::change(&txn, &row, revision, changes, &moment).await? {
        Changed::Done => {
            turn::follow(&cx, &txn, &caller, &[row.id], None).await?;
            only(kept(&cx, &caller, project, txn, &[row.id]).await?)
        }
        Changed::NameInUse => Err(name_in_use().into()),
        Changed::Meanwhile => {
            let row = items::find(&txn, project, row.id).await?;
            txn.rollback().await?;
            let row = row.ok_or_else(template_not_found)?;
            let names = Names::of(&cx, &caller, &[&row.changed_by]).await;
            let refusal = names.changed_elsewhere(&row.changed_by, row.changed_at);
            Err(refusal.into())
        }
    }
}

/// Delete a template with its drafts
///
/// One that was approved or sent stays, because its history says what people got. It can be archived. To take back the
/// making of a template, ask for `asMade`: then one that somebody changed or wrote in since stays as well.
#[utoipa::path(
    delete,
    path = "/v1/projects/{id}/templates/{templateId}",
    operation_id = "deleteTemplate",
    tag = "Templates",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("templateId" = Uuid, Path, description = "The template."),
        DeleteOnly,
    ),
    responses((status = 204, description = "It is gone, with its drafts."))
)]
pub(super) async fn delete_template(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, template)): Path<(Uuid, Uuid)>,
    Query(only): Query<DeleteOnly>,
) -> ApiResult<StatusCode> {
    let Found { txn, row, .. } = own(&cx, &caller, id, template).await?;
    if only.as_made && !items::is_as_made(&txn, &row).await? {
        return Err(changed_since().into());
    }
    if !items::delete(&txn, &row).await? {
        return Err(has_history().into());
    }
    turn::follow(&cx, &txn, &caller, &[row.id], Some(HowClosed::Gone)).await?;
    txn.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Copy a template in its project
///
/// The copy is a draft in every language of the first one. An approval does not come along.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/templates/{templateId}/copy",
    operation_id = "copyTemplate",
    tag = "Templates",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("templateId" = Uuid, Path, description = "The template."),
    ),
    request_body = CopyName,
    responses((status = 201, description = "The copy.", body = TemplateView))
)]
pub(super) async fn copy_template(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, template)): Path<(Uuid, Uuid)>,
    Body(input): Body<CopyName>,
) -> ApiResult<(StatusCode, Json<TemplateView>)> {
    input.check()?;
    let Found {
        txn,
        project,
        mut row,
    } = own(&cx, &caller, id, template).await?;
    let taken = match input.name {
        Some(name) => {
            row.name = name;
            HashSet::new()
        }
        None => items::names_in_use(&txn, project).await?,
    };
    let copy = copy_all(&cx, &caller, project, txn, vec![row], taken).await?;
    Ok((StatusCode::CREATED, only(copy)?))
}

/// Copy templates of another project into this one
///
/// Both projects belong to the same workspace. Each copy is a draft, and one whose name is taken here gets a number.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/templates/copy-from",
    operation_id = "copyTemplatesFromProject",
    tag = "Templates",
    params(("id" = Uuid, Path, description = "The project that gets the copies.")),
    request_body = FromProject,
    responses((status = 201, description = "The copies.", body = TemplatesView))
)]
pub(super) async fn copy_templates_from_project(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<FromProject>,
) -> ApiResult<(StatusCode, Json<TemplatesView>)> {
    if input.from == id {
        let message = "must be another project".to_owned();
        let path = "from".to_owned();
        return Err(check_template(vec![FieldProblem { path, message }]).into());
    }
    let from = project_of(&cx, &caller, input.from).await?.id;
    let (txn, rows) = chosen(&cx, &caller, from, input.templates).await?;
    let project = project_of(&cx, &caller, id).await?.id;
    let taken = items::names_in_use(&txn, project).await?;
    let templates = copy_all(&cx, &caller, project, txn, rows, taken).await?;
    Ok((StatusCode::CREATED, Json(TemplatesView { templates })))
}

/// Take templates out of the list
///
/// Nothing of them is lost, and their names are free for others. Archiving an archived one changes nothing. The answer says
/// which ones this call archived.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/templates/archive",
    operation_id = "archiveTemplates",
    tag = "Templates",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = Chosen,
    responses((status = 200, description = "Successful response.", body = MovedView))
)]
pub(super) async fn archive_templates(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<Chosen>,
) -> ApiResult<Json<MovedView>> {
    let project = project_of(&cx, &caller, id).await?.id;
    let (txn, rows) = chosen(&cx, &caller, project, input.templates).await?;
    let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
    let live = rows.iter().filter(|row| row.archived_at.is_none());
    let changed: Vec<Uuid> = live.map(|row| row.id).collect();
    items::archive(&txn, &changed, &moment(&cx, &caller)).await?;
    turn::follow(&cx, &txn, &caller, &ids, Some(HowClosed::Gone)).await?;
    let templates = kept(&cx, &caller, project, txn, &ids).await?;
    Ok(Json(MovedView { changed, templates }))
}

/// Bring archived templates back into the list
///
/// When another template has the name of one of them by now, none comes back. An archived template can be renamed. The
/// answer says which ones this call brought back.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/templates/restore",
    operation_id = "restoreTemplates",
    tag = "Templates",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = Chosen,
    responses((status = 200, description = "Successful response.", body = MovedView))
)]
pub(super) async fn restore_templates(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<Chosen>,
) -> ApiResult<Json<MovedView>> {
    let project = project_of(&cx, &caller, id).await?.id;
    let (txn, rows) = chosen(&cx, &caller, project, input.templates).await?;
    let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
    let archived = rows.iter().filter(|row| row.archived_at.is_some());
    let changed: Vec<Uuid> = archived.map(|row| row.id).collect();
    room_for(&txn, project, changed.len()).await?;
    let restored = items::restore(&txn, &changed, &moment(&cx, &caller)).await?;
    if restored == Archived::NameInUse {
        return Err(name_in_use().into());
    }
    turn::follow(&cx, &txn, &caller, &ids, None).await?;
    let templates = kept(&cx, &caller, project, txn, &ids).await?;
    Ok(Json(MovedView { changed, templates }))
}

/// A template of the caller, with the transaction it was read in.
pub(super) struct Found {
    pub(super) txn: TenantTxn,
    pub(super) project: ProjectId,
    pub(super) row: item::Model,
}

pub(super) async fn found(
    cx: &ModuleContext,
    caller: &Principal,
    id: Uuid,
    template: Uuid,
) -> ApiResult<Found> {
    let Opened { txn, project } = open(cx, caller, id).await?;
    let project = project.id;
    let row = items::find(&txn, project, template).await?;
    let row = row.ok_or_else(template_not_found)?;
    Ok(Found { txn, project, row })
}

/// The same, held until the transaction ends. Whatever changes a template, a text of it or its approval holds it before it
/// reads or writes anything else of it. Changes at the same time then come one after the other.
pub(super) async fn held(
    cx: &ModuleContext,
    caller: &Principal,
    id: Uuid,
    template: Uuid,
) -> ApiResult<Found> {
    let Opened { txn, project } = open(cx, caller, id).await?;
    let row = items::hold_in(&txn, project.id, template).await?;
    let row = row.ok_or_else(template_not_found)?;
    Ok(Found {
        txn,
        project: project.id,
        row,
    })
}

/// A held template that is changed here, and not where a record of another part has its page.
pub(super) async fn own(
    cx: &ModuleContext,
    caller: &Principal,
    id: Uuid,
    template: Uuid,
) -> ApiResult<Found> {
    let found = held(cx, caller, id, template).await?;
    if found.row.owner_id.is_some() {
        found.txn.rollback().await?;
        return Err(elsewhere(cx, caller, found.project, &found.row).await);
    }
    Ok(found)
}

/// The templates somebody chose, held until the transaction ends, all of them or none. They are changed here.
async fn chosen(
    cx: &ModuleContext,
    caller: &Principal,
    project: ProjectId,
    ids: Vec<Uuid>,
) -> ApiResult<(TenantTxn, Vec<item::Model>)> {
    let ids = each_once(ids);
    let txn = cx.txn(&TenantScope::of(caller)).await?;
    let rows = items::hold_all(&txn, project, &ids).await?;
    if rows.len() < ids.len() {
        return Err(template_not_found().into());
    }
    if let Some(row) = rows.iter().find(|row| row.owner_id.is_some()) {
        txn.rollback().await?;
        return Err(elsewhere(cx, caller, project, row).await);
    }
    Ok((txn, rows))
}

/// The refusal of a change to a text that belongs to a record of another part, with the page of that record.
async fn elsewhere(
    cx: &ModuleContext,
    caller: &Principal,
    project: ProjectId,
    row: &item::Model,
) -> ApiError {
    let record = owner_of(row);
    let records = record.as_slice();
    let card = cx.cards().show(caller, project, records).await;
    let card = card.ok().and_then(|cards| cards.into_iter().next());
    belongs_elsewhere(card.as_ref()).into()
}

/// Refuses more templates than a project has room for.
async fn room_for(txn: &TenantTxn, project: ProjectId, more: usize) -> ApiResult<()> {
    let live = items::count_live(txn, project).await?;
    if more > 0 && live + more as u64 > MOST {
        return Err(limit_reached(live).into());
    }
    Ok(())
}

/// Copies templates into a project. `taken` holds the keys of the names in use there.
async fn copy_all(
    cx: &ModuleContext,
    caller: &Principal,
    project: ProjectId,
    txn: TenantTxn,
    rows: Vec<item::Model>,
    mut taken: HashSet<String>,
) -> ApiResult<Vec<TemplateView>> {
    room_for(&txn, project, rows.len()).await?;
    let moment = moment(cx, caller);
    let mut copies = Vec::new();
    let mut pairs = Vec::new();
    for row in rows {
        let id = cx.ids().next();
        pairs.push((row.id, id));
        copies.push(NewItem {
            id,
            project,
            kind: row.kind,
            name: items::free_name(&row.name, &mut taken),
            description: row.description,
            goal: row.goal,
            language: row.language,
            origin: Some(json!({ "copied_from": row.id })),
        });
    }
    if !items::create(&txn, copies, &moment).await? {
        return Err(name_in_use().into());
    }
    for (from, to) in &pairs {
        items::copy_drafts(&txn, *from, *to, &moment).await?;
    }
    stay_within(cx, &txn, caller.workspace.kind).await?;
    let ids: Vec<Uuid> = pairs.into_iter().map(|(_, to)| to).collect();
    kept(cx, caller, project, txn, &ids).await
}

/// Keeps what a transaction did to these templates and shows them, in the order of `ids`.
async fn kept(
    cx: &ModuleContext,
    caller: &Principal,
    project: ProjectId,
    txn: TenantTxn,
    ids: &[Uuid],
) -> ApiResult<Vec<TemplateView>> {
    let mut lines = items::lines_of(&txn, ids).await?;
    txn.commit().await?;
    lines.sort_by_key(|line| ids.iter().position(|id| *id == line.item.id));
    views(cx, caller, project, lines).await
}

/// The one template of an answer about one.
fn only(templates: Vec<TemplateView>) -> ApiResult<Json<TemplateView>> {
    let template = templates.into_iter().next();
    Ok(Json(template.ok_or_else(template_not_found)?))
}

async fn views(
    cx: &ModuleContext,
    caller: &Principal,
    project: ProjectId,
    lines: Vec<Line>,
) -> ApiResult<Vec<TemplateView>> {
    let mut changers = Vec::new();
    let mut records = Vec::new();
    for line in &lines {
        changers.push(&line.item.changed_by);
        changers.extend(line.texts.iter().map(|text| &text.changed_by));
        records.extend(owner_of(&line.item));
    }
    let names = Names::of(cx, caller, &changers).await;
    let mut owners = Owners::new();
    for some in records.chunks(MAX_CARDS) {
        let cards = cx.cards().show(caller, project, some).await?;
        owners.extend(some.iter().map(|record| record.id).zip(cards));
    }
    let views = lines.into_iter();
    Ok(views
        .map(|line| TemplateView::of(line, &names, &owners))
        .collect())
}
