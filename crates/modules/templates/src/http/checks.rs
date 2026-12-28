// SPDX-License-Identifier: Apache-2.0
//! What the rules say about a text, as the answers of this module carry it.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::problem::Problem;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_template_words::WordsView;
use ever_pinler_templates_api::TemplateText;
use serde::{Deserialize, Serialize};
use serde_json::json;
use time::{Date, OffsetDateTime};
use utoipa::ToSchema;
use uuid::Uuid;

use super::items::{Found, found};
use super::links::{LinkView, views};
use super::refusals::{checks_open, no_text};
use super::texts::read_language;
use crate::aside::aside;
use crate::checks::links::{Address, Known, LinkRules};
use crate::checks::{About, Book, Checked, Finding, check, links};
use crate::tables::kinds::{StoredKind, StoredPurpose};
use crate::tables::{item, version};
use crate::texts::{self, StoredWords};

/// Something in a text that somebody should look at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = TemplateFinding)]
pub(super) struct FindingView {
    /// The name of the rule, such as leads-nowhere. It never changes.
    code: String,
    /// Whether the text cannot be approved before this is put right. Otherwise it is advice.
    holds: bool,
    /// What was found, in a sentence.
    message: String,
    /// Where: subject, preview, or a block such as blocks.3 or blocks.3.columns.1.2. Null when it is about the whole
    /// text.
    #[schema(required = true)]
    place: Option<String>,
}

/// What the rules say about a text. A rule gives advice or holds the approval. None changes the text, and there is no
/// score.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = TemplateChecks)]
pub(super) struct ChecksView {
    /// The day of the rules.
    #[schema(format = Date)]
    rules_dated: String,
    /// Whether something keeps the text from being approved.
    holds: bool,
    /// What was found. What holds the approval comes first.
    findings: Vec<FindingView>,
    /// What is not measured in this language, in a sentence for each.
    not_measured: Vec<String>,
    /// The pages the text leads to, with what the last try found. Empty for what was found when a version was saved.
    links: Vec<LinkView>,
}

/// What is checked.
#[derive(Debug, Clone, Default, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = CheckTemplateTextInput)]
pub(super) struct ToCheck {
    /// Words that are not saved yet. The draft when left out.
    #[serde(default)]
    #[schema(nullable = false)]
    words: Option<WordsView>,
}

/// Check the text of a template in one language
///
/// It reads the draft, or words that are not saved yet. It costs nothing, keeps nothing and changes nothing. No link is
/// opened: what the last try of each found is in the answer.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/templates/{templateId}/texts/{language}/check",
    operation_id = "checkTemplateText",
    tag = "Templates",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("templateId" = Uuid, Path, description = "The template."),
        ("language" = String, Path, description = "The language, such as de or pt-BR."),
    ),
    request_body = ToCheck,
    responses((status = 200, description = "What the rules say.", body = ChecksView))
)]
pub(super) async fn check_template_text(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, template, language)): Path<(Uuid, Uuid, String)>,
    Body(input): Body<ToCheck>,
) -> ApiResult<Json<ChecksView>> {
    let language = read_language(language)?;
    let words = input.words.map(TemplateText::from);
    if let Some(words) = &words {
        words.check_draft()?;
    }
    let Found { txn, project, row } = found(&cx, &caller, id, template).await?;
    let draft = texts::find(&txn, row.id, &language).await?;
    let words = match (words, draft) {
        (Some(words), _) => words,
        (None, Some(draft)) => StoredWords::of_draft(&draft).read()?,
        (None, None) => return Err(no_text().into()),
    };
    let addresses = links::addresses(LinkRules::built_in()?, &words);
    let to_check = ToLookAt {
        known: links::known(&txn, project, &addresses).await?,
        addresses,
        words,
        kind: row.kind,
        purpose: StoredPurpose::of(row.kind),
        language,
        now: cx.now(),
    };
    txn.rollback().await?;
    Ok(Json(to_check.checked().await?))
}

/// A text with everything the rules look at. Nothing is read for it any more, so no connection has to wait for them.
pub(super) struct ToLookAt {
    words: TemplateText,
    kind: StoredKind,
    purpose: StoredPurpose,
    language: String,
    addresses: Vec<Address>,
    known: Known,
    now: OffsetDateTime,
}

impl ToLookAt {
    /// A version, with what is known of its links.
    pub(super) async fn of_version(
        txn: &TenantTxn,
        item: &item::Model,
        version: &version::Model,
        now: OffsetDateTime,
    ) -> Result<Self, DbErr> {
        let words = StoredWords::of_version(version).read()?;
        let addresses = links::addresses(LinkRules::built_in()?, &words);
        let project = ProjectId::from(item.project_id);
        Ok(Self {
            known: links::known(txn, project, &addresses).await?,
            addresses,
            words,
            kind: item.kind,
            purpose: version.purpose,
            language: version.language.clone(),
            now,
        })
    }

    /// What the rules of today say about it.
    pub(super) async fn checked(self) -> Result<ChecksView, DbErr> {
        aside(move || self.look()).await?
    }

    fn look(&self) -> Result<ChecksView, DbErr> {
        let book = Book::built_in()?;
        let about = About {
            kind: self.kind,
            purpose: self.purpose,
            language: &self.language,
        };
        let mut checked = check(book, &self.words, &about);
        checked.add(links::found(book, &about, &self.addresses, &self.known));
        let rules = LinkRules::built_in()?;
        Ok(ChecksView {
            links: views(rules, &self.addresses, &self.known, self.now),
            ..ChecksView::new(book.dated, checked)
        })
    }
}

impl ChecksView {
    fn new(dated: Date, checked: Checked) -> Self {
        Self {
            rules_dated: dated.to_string(),
            holds: checked.holds(),
            findings: checked.findings.into_iter().map(Into::into).collect(),
            not_measured: checked.not_measured,
            links: Vec::new(),
        }
    }

    /// What was found when the version was saved. Nothing for one that no rule looked at.
    pub(super) fn kept_with(version: &version::Model) -> Result<Option<Self>, DbErr> {
        let (Some(findings), Some(dated)) = (&version.findings, version.rules_dated) else {
            return Ok(None);
        };
        let checked = serde_json::from_value(findings.clone());
        let checked: Checked = checked.map_err(|error| DbErr::Json(error.to_string()))?;
        Ok(Some(Self::new(dated, checked)))
    }
}

impl From<Finding> for FindingView {
    fn from(finding: Finding) -> Self {
        Self {
            code: finding.rule,
            holds: finding.holds,
            message: finding.says,
            place: finding.place,
        }
    }
}

/// Refuses the approval of versions with something that holds it, and says what and where.
pub(super) fn nothing_holds(checked: &[(&version::Model, ChecksView)]) -> Result<(), Problem> {
    let mut open = Vec::new();
    let mut said: Vec<&str> = Vec::new();
    for (version, checks) in checked {
        for finding in checks.findings.iter().filter(|finding| finding.holds) {
            if !said.contains(&&*finding.message) {
                said.push(&finding.message);
            }
            open.push(json!({
                "versionId": version.id,
                "language": version.language,
                "code": finding.code,
                "message": finding.message,
                "place": finding.place,
            }));
        }
    }
    if open.is_empty() {
        return Ok(());
    }
    Err(checks_open(&said).with("findings", open))
}
