// SPDX-License-Identifier: Apache-2.0
//! Reading what waits for a yes, saying yes to exactly that, and taking a yes back.

use std::collections::BTreeSet;

use axum::Json;
use axum::extract::State;
use ever_pinler_approval_mark::approve;
use ever_pinler_approvals_api::{
    ApprovalAsked, Approver, Fingerprint, PurposeKind, changed_since_read, needs_person,
};
use ever_pinler_auth::{InPerson, SignedIn};
use ever_pinler_core::name::PermissionName;
use ever_pinler_core::principal::{Caller, Principal};
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_template_words::WordsView;
use ever_pinler_templates_api::{TemplateApproved, TemplateId, VersionId};
use ever_pinler_turns_api::HowClosed;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use super::checks::{self, ChecksView, ToLookAt};
use super::comparison::{ComparisonView, compared};
use super::items::{Found, found, held};
use super::refusals::{needs_owner, no_version, not_approved, version_incomplete};
use super::versions::{SavedVersions, Standing, VersionView};
use super::who::{ChangerView, Names, moment};
use crate::access::{APPROVE, APPROVE_AUDIENCE, permissions};
use crate::tables::kinds::StoredKind;
use crate::tables::{item, version};
use crate::texts::{self, StoredWords};
use crate::turn;
use crate::versions::{self, Head};

/// A version that waits for a yes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = TemplateVersionToApprove)]
pub(super) struct ToApprove {
    version: VersionView,
    words: WordsView,
    /// What the rules of today say about it. While something holds, it cannot be approved.
    checks: ChecksView,
    /// Whether the draft says something else already, which this yes does not cover.
    has_newer_draft: bool,
    /// What is different from the version in use. Without one, everything is new.
    changes: ComparisonView,
}

/// A language that has no version in use, because somebody took the approval back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = TemplateApprovalTakenBack)]
pub(super) struct TakenBack {
    language: String,
    /// The version that was approved last.
    version_id: Uuid,
    /// Its number in its language.
    number: i32,
    /// Who took the approval back.
    by: ChangerView,
    #[serde(with = "ever_pinler_core::moment")]
    at: OffsetDateTime,
}

/// A version after its approval was taken back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = WithdrawnTemplateVersion)]
pub(super) struct Withdrawn {
    /// The version, not in use any more.
    version: VersionView,
    /// What to do to have a version in use again, in a sentence.
    next: String,
}

/// What a person reads before they say yes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = TemplateApprovalReading)]
pub(super) struct Reading {
    template_id: Uuid,
    /// The version of each language that somebody saved to have it approved. Empty when nothing waits.
    versions: Vec<ToApprove>,
    /// The languages without a version in use because somebody took the approval back. Nobody is asked for a new one until
    /// somebody saves the text as a version again.
    taken_back: Vec<TakenBack>,
    /// The mark of all of them together. Approving sends it back, so a yes counts only for what was read. Null when
    /// nothing waits.
    #[schema(required = true)]
    fingerprint: Option<String>,
    /// Whether the caller may approve them.
    may_approve: bool,
}

/// The yes to what was read.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = ApproveTemplateInput)]
pub(super) struct Approve {
    /// Every version that was read.
    #[schema(min_items = 1, max_items = 20)]
    versions: Vec<Uuid>,
    /// The fingerprint that came with them.
    #[schema(pattern = "^[0-9a-f]{64}$")]
    fingerprint: String,
}

/// Read what waits for approval in a template
///
/// Save a version first: a draft is not approved, only a version of it. The answer has the words of each version and what
/// is different from the one in use.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/templates/{templateId}/approval",
    operation_id = "readTemplateForApproval",
    tag = "Templates",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("templateId" = Uuid, Path, description = "The template."),
    ),
    responses((status = 200, description = "Successful response.", body = Reading))
)]
pub(super) async fn read_template_for_approval(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    here: InPerson,
    Path((id, template)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Reading>> {
    let Found { txn, row, .. } = found(&cx, &caller, id, template).await?;
    let waiting = versions::waiting(&txn, &row).await?;
    let in_use = waiting.iter().filter_map(|one| one.in_use);
    let in_use = versions::find_all(&txn, &row, in_use).await?;
    let versions = waiting.iter().map(|one| &one.version);
    let shown: Vec<Head> = versions.chain(in_use.values()).map(Into::into).collect();
    let ids: Vec<Uuid> = shown.iter().map(|version| version.id).collect();
    let said = versions::last_words(&txn, &ids).await?;
    let mut to_check = Vec::new();
    for one in &waiting {
        to_check.push(ToLookAt::of_version(&txn, &row, &one.version, cx.now()).await?);
    }
    let ended = versions::ended(&txn, &row).await?;
    txn.rollback().await?;

    let fingerprint = match waiting.as_slice() {
        [] => None,
        waiting => Some(versions::shown(waiting)?.as_str().to_owned()),
    };
    let standing = Standing::new(in_use.keys().copied().collect(), said);
    let mut people = standing.people(&shown);
    people.extend(ended.iter().map(|one| &one.by));
    let names = Names::of(&cx, &caller, &people).await;
    let taken_back = ended.iter().map(|one| TakenBack {
        language: one.language.clone(),
        version_id: one.id,
        number: one.number,
        by: names.view(&one.by),
        at: one.at,
    });
    let taken_back = taken_back.collect();
    let mut to_approve = Vec::new();
    for (one, to_check) in waiting.into_iter().zip(to_check) {
        let before = one.in_use.and_then(|version| in_use.get(&version));
        let changes = compared(before, &one.version, &standing, &names).await?;
        let words = StoredWords::of_version(&one.version).read()?;
        to_approve.push(ToApprove {
            words: words.into(),
            checks: to_check.checked().await?,
            has_newer_draft: one.has_newer_draft,
            changes,
            version: standing.view((&one.version).into(), &names),
        });
    }
    let may_approve = approver(&cx, &caller, here, &row).is_ok();
    Ok(Json(Reading {
        template_id: row.id,
        versions: to_approve,
        taken_back,
        fingerprint,
        may_approve,
    }))
}

/// Approve the versions of a template that were read
///
/// A person does this. The versions are in use from then on, and nothing is sent: whoever sends asks for a yes of its own.
/// When anything changed since it was read, nothing is approved.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/templates/{templateId}/approve",
    operation_id = "approveTemplate",
    tag = "Templates",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("templateId" = Uuid, Path, description = "The template."),
    ),
    request_body = Approve,
    responses((status = 200, description = "The approved versions.", body = SavedVersions))
)]
pub(super) async fn approve_template(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    here: InPerson,
    Path((id, template)): Path<(Uuid, Uuid)>,
    Body(input): Body<Approve>,
) -> ApiResult<Json<SavedVersions>> {
    let Found { txn, project, row } = held(&cx, &caller, id, template).await?;
    let by = approver(&cx, &caller, here, &row)?;
    let read = Fingerprint::parse(input.fingerprint).map_err(|_| changed_since_read())?;
    let asked: BTreeSet<Uuid> = input.versions.into_iter().collect();
    let mut waiting = versions::waiting(&txn, &row).await?;
    waiting.retain(|one| asked.contains(&one.version.id));
    if waiting.len() != asked.len() {
        return Err(changed_since_read().into());
    }
    let mut checked = Vec::new();
    for one in &waiting {
        let words = StoredWords::of_version(&one.version).read()?;
        words.check().map_err(|_| version_incomplete())?;
        let to_check = ToLookAt::of_version(&txn, &row, &one.version, cx.now()).await?;
        checked.push((&one.version, to_check.checked().await?));
    }
    checks::nothing_holds(&checked)?;
    drop(checked);
    // This yes is for the texts alone and sends nothing. The rule for letters, a yes for each, is asked when one is sent.
    let covers = versions::covers(&waiting)?;
    let approval = approve(covers, PurposeKind::Marketing, &read, by, cx.now())?;
    let moment = moment(&cx, &caller);
    let in_use = versions::put_in_use(&txn, &waiting, &approval, &moment, cx.ids()).await?;
    if !in_use {
        return Err(changed_since_read().into());
    }
    for one in &waiting {
        let event = approved(project, &one.version);
        cx.events().emit(&txn, &event).await?;
    }
    turn::follow(&cx, &txn, &caller, &[row.id], Some(HowClosed::Done)).await?;

    let in_use = texts::in_use(&txn, row.id).await?;
    let ids: Vec<Uuid> = asked.into_iter().collect();
    let said = versions::last_words(&txn, &ids).await?;
    txn.commit().await?;
    let standing = Standing::new(in_use, said);
    let versions: Vec<Head> = waiting.iter().map(|one| (&one.version).into()).collect();
    let names = Names::of(&cx, &caller, &standing.people(&versions)).await;
    let versions = versions.into_iter().map(|one| standing.view(one, &names));
    Ok(Json(SavedVersions {
        versions: versions.collect(),
    }))
}

/// Stop using an approved version
///
/// It takes the yes back. The version stays in the history, and nothing that waits is sent with it any more. Nobody is asked
/// for a new yes until somebody saves the text as a version again. The same words will do.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/templates/{templateId}/versions/{versionId}/withdraw",
    operation_id = "withdrawTemplateApproval",
    tag = "Templates",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("templateId" = Uuid, Path, description = "The template."),
        ("versionId" = Uuid, Path, description = "The version."),
    ),
    responses((status = 200, description = "The version, and what to do next.", body = Withdrawn))
)]
pub(super) async fn withdraw_template_approval(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    here: InPerson,
    Path((id, template, version)): Path<(Uuid, Uuid, Uuid)>,
) -> ApiResult<Json<Withdrawn>> {
    let Found { txn, row, .. } = held(&cx, &caller, id, template).await?;
    approver(&cx, &caller, here, &row)?;
    let version = versions::find(&txn, &row, version).await?;
    let version = version.ok_or_else(no_version)?;
    let said = versions::last_words(&txn, &[version.id]).await?;
    let yes = said.get(&version.id).filter(|yes| yes.withdraws.is_none());
    let yes = yes.ok_or_else(not_approved)?;
    let moment = moment(&cx, &caller);
    versions::withdraw(&txn, &version, yes, &moment, cx.ids().next()).await?;
    turn::follow(&cx, &txn, &caller, &[row.id], None).await?;

    let in_use = texts::in_use(&txn, row.id).await?;
    let said = versions::last_words(&txn, &[version.id]).await?;
    txn.commit().await?;
    let standing = Standing::new(in_use, said);
    let version = Head::from(&version);
    let people = standing.people(std::slice::from_ref(&version));
    let names = Names::of(&cx, &caller, &people).await;
    let next = if row.owner_id.is_some() {
        "Nobody is asked for a new approval until the part of Pinler that this text belongs to asks for one."
    } else {
        "Nobody is asked for a new approval until somebody saves the text as a version again. The same words will do."
    };
    Ok(Json(Withdrawn {
        version: standing.view(version, &names),
        next: next.to_owned(),
    }))
}

fn approved(project: ProjectId, version: &version::Model) -> TemplateApproved {
    TemplateApproved {
        template_id: TemplateId(version.item_id),
        project_id: project,
        version_id: VersionId(version.id),
        number: version.number.unsigned_abs(),
    }
}

/// Who says yes with this request, or why they may not. The texts everybody gets who joins an audience need an owner.
fn approver(
    cx: &ModuleContext,
    caller: &Principal,
    InPerson(at_a_page): InPerson,
    item: &item::Model,
) -> ApiResult<Approver> {
    let page = page_of(cx, item);
    // Whoever tries Pinler without an account writes texts. What readers get for real, somebody with an account approves.
    if matches!(
        caller.caller,
        Caller::Visitor { .. } | Caller::DemoRole { .. }
    ) {
        return Err(needs_person(&page).into());
    }
    let of_an_audience = matches!(item.kind, StoredKind::Confirmation | StoredKind::Welcome);
    let needed: &[PermissionName] = if of_an_audience {
        &[APPROVE, APPROVE_AUDIENCE]
    } else {
        &[APPROVE]
    };
    let is_held = |name: &PermissionName| {
        let Caller::Account(person) = &caller.caller else {
            return false;
        };
        let declared = permissions();
        let declared = declared.iter().find(|one| one.name == *name);
        declared.is_some_and(|one| one.roles.contains(&person.role))
    };
    let asked = ApprovalAsked {
        permissions: needed,
        is_held: &is_held,
        at_a_page,
        key: None,
        approve_at: &page,
    };
    let is_person = matches!(caller.caller, Caller::Account(_));
    if is_person && of_an_audience && is_held(&APPROVE) && !is_held(&APPROVE_AUDIENCE) {
        return Err(needs_owner().into());
    }
    Ok(Approver::of(caller, &asked)?)
}

/// The page where a person approves the texts of a template.
fn page_of(cx: &ModuleContext, item: &item::Model) -> String {
    let page = format!("/projects/{}{}", item.project_id, turn::page(item.id));
    let full = cx.public_url().and_then(|app| app.join(&page).ok());
    full.map_or(page, |full| full.to_string())
}
