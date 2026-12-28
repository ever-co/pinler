// SPDX-License-Identifier: Apache-2.0
//! The draft of a template in one language: read, saved and discarded.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::language::Language;
use ever_pinler_core::principal::{Principal, WorkspaceKind};
use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_db::TenantTxn;
use ever_pinler_http::{ApiError, ApiResult, Body, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_template_words::WordsView;
use ever_pinler_templates_api::{TemplateText, check_template, template_not_found};
use ever_pinler_turns_api::HowClosed;
use sea_orm::EntityTrait as _;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::items::{Found, found, own};
use super::refusals::{main_language, no_text, too_many_languages};
use super::room::{save_version, stay_within};
use super::views::LanguageView;
use super::who::{Names, moment};
use crate::items::{self, InLanguage, Moment};
use crate::tables::{item, text, version};
use crate::texts::{self, Kept, MOST_LANGUAGES, StoredWords};
use crate::turn;
use crate::versions::{self, Save, room};

/// The longest name of a language.
const LANGUAGE_LENGTH: usize = 40;

/// The text of a template in one language.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = TemplateText)]
pub(super) struct TextView {
    template_id: Uuid,
    /// Where it stands.
    draft: LanguageView,
    words: WordsView,
}

/// The draft after a save, and what the save replaced.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = SavedTemplateText)]
pub(super) struct TakenUpView {
    template_id: Uuid,
    /// The revision of the draft now. The next save begins at it.
    revision: i32,
    /// The version that holds the words the save replaced. Taking it up again brings them back. Null when none were kept.
    #[schema(required = true)]
    kept_version_id: Option<Uuid>,
    /// Where it stands.
    draft: LanguageView,
    words: WordsView,
}

/// A draft as somebody wrote it.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = SaveTemplateTextInput)]
pub(super) struct SavedText {
    /// The revision the writing began at, and 0 for a language the template does not have yet. The save is refused when
    /// somebody else was faster.
    #[schema(minimum = 0)]
    revision: i32,
    /// The words. Gaps are allowed while somebody writes: an empty subject, a button that leads nowhere.
    words: WordsView,
    /// Whether the words this save replaces become a version first, so that nothing somebody else wrote is lost. Send it
    /// with the revision of their text.
    #[serde(default)]
    keep_other: bool,
}

#[derive(Debug, Clone, Copy, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(super) struct ReadRevision {
    /// The revision that was read. Nothing is discarded when somebody else changed the text since.
    #[param(minimum = 1)]
    revision: i32,
}

/// Read the text of a template in one language
///
/// It is the draft. What was approved is read as a version.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/templates/{templateId}/texts/{language}",
    operation_id = "getTemplateText",
    tag = "Templates",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("templateId" = Uuid, Path, description = "The template."),
        ("language" = String, Path, description = "The language, such as de or pt-BR."),
    ),
    responses((status = 200, description = "Successful response.", body = TextView))
)]
pub(super) async fn get_template_text(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, template, language)): Path<(Uuid, Uuid, String)>,
) -> ApiResult<Json<TextView>> {
    let language = read_language(language)?;
    let Found { txn, row, .. } = found(&cx, &caller, id, template).await?;
    let draft = texts::find(&txn, row.id, &language).await?;
    let draft = draft.ok_or_else(no_text)?;
    let shown = shown(&txn, row.id, &language).await?;
    txn.rollback().await?;
    let names = Names::of(&cx, &caller, &[&draft.changed_by]).await;
    Ok(Json(view(shown, &draft, &names)?))
}

/// Save the text of a template in one language
///
/// It stays a draft: what was approved is still in use until somebody approves a version of the new words. When somebody
/// else saved since, nothing is kept and the answer names them. With `keepOther` the words it replaces become a version, and
/// the answer names that version.
#[utoipa::path(
    put,
    path = "/v1/projects/{id}/templates/{templateId}/texts/{language}",
    operation_id = "saveTemplateText",
    tag = "Templates",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("templateId" = Uuid, Path, description = "The template."),
        ("language" = String, Path, description = "The language, such as de or pt-BR."),
    ),
    request_body = SavedText,
    responses((status = 200, description = "Successful response.", body = TakenUpView))
)]
pub(super) async fn save_template_text(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, template, language)): Path<(Uuid, Uuid, String)>,
    Body(input): Body<SavedText>,
) -> ApiResult<Json<TakenUpView>> {
    let language = read_language(language)?;
    let words = TemplateText::from(input.words);
    words.check_draft()?;
    let words = StoredWords::of(words)?;
    let found = own(&cx, &caller, id, template).await?;
    take_up(
        &cx,
        &caller,
        found,
        &language,
        input.revision,
        words,
        input.keep_other,
    )
    .await
}

/// Discard the draft of a template in one language
///
/// Where a version is in use, the draft says again what that version says. Otherwise the template loses the language.
#[utoipa::path(
    delete,
    path = "/v1/projects/{id}/templates/{templateId}/texts/{language}",
    operation_id = "discardTemplateText",
    tag = "Templates",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("templateId" = Uuid, Path, description = "The template."),
        ("language" = String, Path, description = "The language, such as de or pt-BR."),
        ReadRevision,
    ),
    responses((status = 204, description = "The draft is discarded."))
)]
pub(super) async fn discard_template_text(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, template, language)): Path<(Uuid, Uuid, String)>,
    Query(read): Query<ReadRevision>,
) -> ApiResult<StatusCode> {
    let language = read_language(language)?;
    let Found { txn, row, .. } = own(&cx, &caller, id, template).await?;
    let draft = texts::find(&txn, row.id, &language).await?;
    let draft = draft.ok_or_else(no_text)?;
    let moment = moment(&cx, &caller);
    let kept = match draft.approved_version_id {
        Some(version) => {
            let version = version::Entity::find_by_id((row.workspace_id, version));
            let version = version.one(txn.conn()).await?.ok_or_else(no_text)?;
            let words = StoredWords::of_version(&version);
            let kept = texts::keep(&txn, &draft, read.revision, words, &moment).await?;
            if kept == Kept::Yes {
                versions::stop_asking(&txn, &draft).await?;
            }
            kept
        }
        None if row.language == language => return Err(main_language().into()),
        None => texts::put_away(&txn, &draft, read.revision, &moment).await?,
    };
    if kept == Kept::ChangedMeanwhile {
        return Err(faster(&cx, &caller, txn, row.id, &language).await?);
    }
    let ended = draft.asked_version_id.map(|_| HowClosed::Gone);
    turn::follow(&cx, &txn, &caller, &[row.id], ended).await?;
    txn.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Puts words into the draft of a language, or begins it. The words they replace become a version when `keep_other` asks
/// for it.
pub(super) async fn take_up(
    cx: &ModuleContext,
    caller: &Principal,
    found: Found,
    language: &str,
    revision: i32,
    words: StoredWords,
    keep_other: bool,
) -> ApiResult<Json<TakenUpView>> {
    let Found { txn, row, .. } = found;
    let moment = moment(cx, caller);
    let draft = texts::find(&txn, row.id, language).await?;
    let mut version = None;
    // A text that gets shorter is kept in a full workspace too.
    let grows = words.size() > draft.as_ref().map_or(0, |draft| draft.size);
    let kept = match &draft {
        None if revision > 0 => return Err(no_text().into()),
        None => {
            if texts::count(&txn, row.id).await? >= MOST_LANGUAGES {
                return Err(too_many_languages().into());
            }
            texts::begin(&txn, row.id, language, words, &moment).await?
        }
        Some(draft) if draft.revision != revision => Kept::ChangedMeanwhile,
        Some(draft) if StoredWords::of_draft(draft) == words => Kept::Yes,
        Some(draft) => {
            let kept = texts::keep(&txn, draft, revision, words, &moment).await?;
            if kept == Kept::Yes && keep_other {
                version = keep_as_version(cx, caller.workspace.kind, &txn, &row, draft).await?;
                versions::stop_asking(&txn, draft).await?;
                let ended = draft.asked_version_id.map(|_| HowClosed::Gone);
                turn::follow(cx, &txn, caller, &[row.id], ended).await?;
            }
            kept
        }
    };
    if kept == Kept::ChangedMeanwhile {
        return Err(faster(cx, caller, txn, row.id, language).await?);
    }
    if grows {
        stay_within(cx, &txn, caller.workspace.kind).await?;
    }
    answer(cx, caller, txn, row.id, language, version).await
}

pub(super) fn read_language(language: String) -> Result<String, Problem> {
    let read = Language::parse(language).map(String::from);
    let read = read.map_err(|problem| problem.to_string());
    let rule = match read {
        Ok(language) if language.len() <= LANGUAGE_LENGTH => return Ok(language),
        Ok(_) => format!("must have at most {LANGUAGE_LENGTH} characters"),
        Err(rule) => rule,
    };
    Err(check_template(vec![FieldProblem {
        path: "language".to_owned(),
        message: rule,
    }]))
}

/// The words a save replaced, as a version of whoever wrote them. Nobody is asked for a yes to it. An empty draft leaves
/// none.
async fn keep_as_version(
    cx: &ModuleContext,
    kind: WorkspaceKind,
    txn: &TenantTxn,
    item: &item::Model,
    replaced: &text::Model,
) -> ApiResult<Option<Uuid>> {
    let words = StoredWords::of_draft(replaced);
    if words == StoredWords::empty()? {
        return Ok(None);
    }
    let save = Save {
        id: cx.ids().next(),
        item,
        language: &replaced.language,
        words,
        most: room::most(cx.env(), kind),
    };
    let of_its_writer = Moment {
        by: replaced.changed_by.clone(),
        at: cx.now(),
    };
    let version = save_version(txn, save, &of_its_writer).await?;
    Ok(Some(version.id))
}

/// The refusal of whoever was slower. It has the revision of the text that is there now, for "Keep mine".
async fn faster(
    cx: &ModuleContext,
    caller: &Principal,
    txn: TenantTxn,
    item: Uuid,
    language: &str,
) -> ApiResult<ApiError> {
    let draft = texts::find(&txn, item, language).await?;
    txn.rollback().await?;
    let draft = draft.ok_or_else(no_text)?;
    let names = Names::of(cx, caller, &[&draft.changed_by]).await;
    let refusal = names.changed_elsewhere(&draft.changed_by, draft.changed_at);
    Ok(refusal.with("revision", draft.revision).into())
}

async fn answer(
    cx: &ModuleContext,
    caller: &Principal,
    txn: TenantTxn,
    item: Uuid,
    language: &str,
    kept_version_id: Option<Uuid>,
) -> ApiResult<Json<TakenUpView>> {
    let draft = texts::find(&txn, item, language).await?;
    let draft = draft.ok_or_else(no_text)?;
    let shown = shown(&txn, item, language).await?;
    txn.commit().await?;
    let names = Names::of(cx, caller, &[&draft.changed_by]).await;
    let TextView {
        template_id,
        draft: standing,
        words,
    } = view(shown, &draft, &names)?;
    Ok(Json(TakenUpView {
        template_id,
        revision: draft.revision,
        kept_version_id,
        draft: standing,
        words,
    }))
}

/// Where the text of a language stands, as the list says it.
async fn shown(txn: &TenantTxn, item: Uuid, language: &str) -> ApiResult<InLanguage> {
    let lines = items::lines_of(txn, &[item]).await?;
    let mut texts = lines.into_iter().flat_map(|line| line.texts);
    let text = texts.find(|text| text.language == language);
    Ok(text.ok_or_else(template_not_found)?)
}

fn view(shown: InLanguage, draft: &text::Model, names: &Names) -> ApiResult<TextView> {
    let words = StoredWords::of_draft(draft).read()?;
    Ok(TextView {
        template_id: draft.item_id,
        draft: LanguageView::of(shown, names),
        words: words.into(),
    })
}
