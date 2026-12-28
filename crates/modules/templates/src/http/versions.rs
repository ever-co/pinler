// SPDX-License-Identifier: Apache-2.0
//! The saved versions of a template: saved, listed, read and taken up again.

use std::collections::BTreeSet;

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_http::{ApiResult, Body, Paging, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_template_words::WordsView;
use ever_pinler_templates_api::check_template;
use ever_pinler_turns_api::HowClosed;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::checks::ChecksView;
use super::items::{Found, found, own};
use super::refusals::{no_text, no_version};
use super::room::save_version;
use super::texts::{TakenUpView, read_language, take_up};
use super::who::{ChangerView, Names, moment};
use crate::items::Page;
use crate::tables::approval;
use crate::texts::{self, StoredWords};
use crate::turn;
use crate::versions::{self, Head, LastWords, Save, room};

/// Whether a version may be sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
#[schema(as = TemplateVersionState)]
pub(super) enum VersionStateView {
    /// Nobody approved it.
    NotApproved,
    /// A person approved it.
    Approved,
    /// A person approved it, and somebody took that back since.
    Withdrawn,
}

/// The approval of a version, or its withdrawal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = TemplateApproval)]
pub(super) struct ApprovalView {
    by: ChangerView,
    #[serde(with = "ever_pinler_core::moment")]
    at: OffsetDateTime,
}

/// A saved version of a text. It never changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = TemplateVersion)]
pub(super) struct VersionView {
    id: Uuid,
    language: String,
    /// Its number in its language, from 1.
    number: i32,
    state: VersionStateView,
    /// Whether it is the version that is sent.
    in_use: bool,
    /// Who approved it or took that back last. Null when nobody did.
    #[schema(required = true)]
    approval: Option<ApprovalView>,
    /// The fields it names.
    fields: Vec<String>,
    saved_by: ChangerView,
    #[serde(with = "ever_pinler_core::moment")]
    saved_at: OffsetDateTime,
}

/// A saved version with its words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = TemplateVersionWithWords)]
pub(super) struct VersionWithWords {
    version: VersionView,
    words: WordsView,
    /// What the rules found when it was saved. Null for a version that no rule looked at.
    #[schema(required = true)]
    checks: Option<ChecksView>,
}

/// Some versions of a template.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = TemplateVersions)]
pub(super) struct SavedVersions {
    pub(super) versions: Vec<VersionView>,
}

/// The versions that a save made or found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = AskedTemplateVersions)]
pub(super) struct AskedVersions {
    template_id: Uuid,
    /// Those that wait for approval since this call. One that waited already, or that says what the version in use says, is
    /// not among them.
    asked: Vec<Uuid>,
    /// The version of each language.
    versions: Vec<VersionView>,
}

/// A part of the versions of a template, the newest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = TemplateVersionList)]
pub(super) struct VersionList {
    versions: Vec<VersionView>,
    /// How many there are in all with this filter.
    total: u64,
}

/// What is saved as a version.
#[derive(Debug, Clone, Default, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = SaveTemplateVersionInput)]
pub(super) struct SaveVersion {
    /// The languages. All the template has when left out.
    #[serde(default)]
    #[schema(nullable = false, min_items = 1, max_items = 20)]
    languages: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(super) struct VersionFilter {
    /// Only versions of this language.
    language: Option<String>,
}

/// The draft that takes up a version.
#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = ReuseTemplateVersionInput)]
pub(super) struct Reuse {
    /// The revision of the draft in the language of the version, and 0 when the template has no text in it any more.
    #[schema(minimum = 0)]
    revision: i32,
}

/// Save the drafts of a template as versions
///
/// It asks for a yes to them. A version never changes, and nobody can send it before a person approved it. When a draft
/// says what the newest version of its language says, that one is the answer and no new one is made. A draft with gaps
/// cannot become a version. The answer names the versions that wait since this call, so that the question can be taken back.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/templates/{templateId}/versions",
    operation_id = "saveTemplateVersion",
    tag = "Templates",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("templateId" = Uuid, Path, description = "The template."),
    ),
    request_body = SaveVersion,
    responses((status = 200, description = "The version of each language.", body = AskedVersions))
)]
pub(super) async fn save_template_version(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, template)): Path<(Uuid, Uuid)>,
    Body(input): Body<SaveVersion>,
) -> ApiResult<Json<AskedVersions>> {
    let Found { txn, row, .. } = own(&cx, &caller, id, template).await?;
    let drafts = texts::all(&txn, row.id).await?;
    let wanted = match input.languages {
        Some(languages) => languages.into_iter().collect::<BTreeSet<String>>(),
        None => drafts.iter().map(|draft| draft.language.clone()).collect(),
    };
    let moment = moment(&cx, &caller);
    let mut saved = Vec::new();
    let mut asked = Vec::new();
    let mut wrong = Vec::new();
    for language in &wanted {
        let draft = drafts.iter().find(|draft| draft.language == *language);
        let draft = draft.ok_or_else(no_text)?;
        let words = StoredWords::of_draft(draft);
        if let Err(problem) = words.clone().read()?.check() {
            let errors = problem.errors.into_iter().map(|mut error| {
                error.path = format!("{language}.{}", error.path);
                error
            });
            wrong.extend(errors);
            continue;
        }
        let save = Save {
            id: cx.ids().next(),
            item: &row,
            language,
            words,
            most: room::most(cx.env(), caller.workspace.kind),
        };
        let version = save_version(&txn, save, &moment).await?;
        if versions::ask(&txn, draft, &version).await? {
            asked.push(version.id);
        }
        saved.push(Head::from(&version));
    }
    if !wrong.is_empty() {
        return Err(check_template(wrong).into());
    }
    let ids: Vec<Uuid> = saved.iter().map(|version| version.id).collect();
    let said = versions::last_words(&txn, &ids).await?;
    let any_waited = drafts.iter().any(|draft| draft.asked_version_id.is_some());
    let ended = any_waited.then_some(HowClosed::Gone);
    turn::follow(&cx, &txn, &caller, &[row.id], ended).await?;
    txn.commit().await?;
    let in_use = drafts.iter().filter_map(|draft| draft.approved_version_id);
    let standing = Standing::new(in_use.collect(), said);
    let names = Names::of(&cx, &caller, &standing.people(&saved)).await;
    let versions = saved
        .into_iter()
        .map(|version| standing.view(version, &names));
    Ok(Json(AskedVersions {
        template_id: row.id,
        asked,
        versions: versions.collect(),
    }))
}

/// List the saved versions of a template
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/templates/{templateId}/versions",
    operation_id = "listTemplateVersions",
    tag = "Templates",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("templateId" = Uuid, Path, description = "The template."),
        VersionFilter,
        Paging,
    ),
    responses((status = 200, description = "Successful response.", body = VersionList))
)]
pub(super) async fn list_template_versions(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, template)): Path<(Uuid, Uuid)>,
    Query(filter): Query<VersionFilter>,
    Query(paging): Query<Paging>,
) -> ApiResult<Json<VersionList>> {
    let language = filter.language.map(read_language).transpose()?;
    let Found { txn, row, .. } = found(&cx, &caller, id, template).await?;
    let page = Page {
        limit: paging.limit(),
        offset: paging.offset(),
    };
    let listed = versions::list(&txn, &row, language.as_deref(), page).await?;
    let total = versions::count(&txn, &row, language.as_deref()).await?;
    let ids: Vec<Uuid> = listed.iter().map(|version| version.id).collect();
    let said = versions::last_words(&txn, &ids).await?;
    let in_use = texts::in_use(&txn, row.id).await?;
    txn.rollback().await?;
    let standing = Standing::new(in_use, said);
    let names = Names::of(&cx, &caller, &standing.people(&listed)).await;
    let versions = listed.into_iter().map(|row| standing.view(row, &names));
    Ok(Json(VersionList {
        versions: versions.collect(),
        total,
    }))
}

/// Read a saved version with its words
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/templates/{templateId}/versions/{versionId}",
    operation_id = "getTemplateVersion",
    tag = "Templates",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("templateId" = Uuid, Path, description = "The template."),
        ("versionId" = Uuid, Path, description = "The version."),
    ),
    responses((status = 200, description = "Successful response.", body = VersionWithWords))
)]
pub(super) async fn get_template_version(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, template, version)): Path<(Uuid, Uuid, Uuid)>,
) -> ApiResult<Json<VersionWithWords>> {
    let Found { txn, row, .. } = found(&cx, &caller, id, template).await?;
    let version = versions::find(&txn, &row, version).await?;
    let version = version.ok_or_else(no_version)?;
    let said = versions::last_words(&txn, &[version.id]).await?;
    let in_use = texts::in_use(&txn, row.id).await?;
    txn.rollback().await?;
    let words = StoredWords::of_version(&version).read()?;
    let standing = Standing::new(in_use, said);
    let head = Head::from(&version);
    let people = standing.people(std::slice::from_ref(&head));
    let names = Names::of(&cx, &caller, &people).await;
    Ok(Json(VersionWithWords {
        checks: ChecksView::kept_with(&version)?,
        version: standing.view(head, &names),
        words: words.into(),
    }))
}

/// Write the words of a version into the draft again
///
/// The words the draft has now become a version first, so nothing is lost, and nobody is asked for a yes to them any more.
/// What is in use stays in use. The answer names the version that holds the replaced words.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/templates/{templateId}/versions/{versionId}/reuse",
    operation_id = "reuseTemplateVersion",
    tag = "Templates",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("templateId" = Uuid, Path, description = "The template."),
        ("versionId" = Uuid, Path, description = "The version."),
    ),
    request_body = Reuse,
    responses((status = 200, description = "The draft.", body = TakenUpView))
)]
pub(super) async fn reuse_template_version(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, template, version)): Path<(Uuid, Uuid, Uuid)>,
    Body(input): Body<Reuse>,
) -> ApiResult<Json<TakenUpView>> {
    let found = own(&cx, &caller, id, template).await?;
    let version = versions::find(&found.txn, &found.row, version).await?;
    let version = version.ok_or_else(no_version)?;
    let words = StoredWords::of_version(&version);
    take_up(
        &cx,
        &caller,
        found,
        &version.language,
        input.revision,
        words,
        true,
    )
    .await
}

/// What the versions of a template need to be shown: which are in use, and what was said last about each.
pub(super) struct Standing {
    in_use: BTreeSet<Uuid>,
    said: LastWords,
}

impl Standing {
    pub(super) fn new(in_use: BTreeSet<Uuid>, said: LastWords) -> Self {
        Self { in_use, said }
    }

    /// Everybody whose name the views of these versions show.
    pub(super) fn people<'a>(&'a self, versions: &'a [Head]) -> Vec<&'a Value> {
        let saved = versions.iter().map(|version| &version.created_by);
        saved.chain(self.said.values().map(|row| &row.by)).collect()
    }

    pub(super) fn view(&self, version: Head, names: &Names) -> VersionView {
        let said = self.said.get(&version.id);
        let state = match said {
            None => VersionStateView::NotApproved,
            Some(approval::Model {
                withdraws: None, ..
            }) => VersionStateView::Approved,
            Some(_) => VersionStateView::Withdrawn,
        };
        VersionView {
            id: version.id,
            number: version.number,
            state,
            in_use: self.in_use.contains(&version.id),
            approval: said.map(|row| ApprovalView {
                by: names.view(&row.by),
                at: row.at,
            }),
            fields: version.fields,
            saved_by: names.view(&version.created_by),
            saved_at: version.created_at,
            language: version.language,
        }
    }
}
