// SPDX-License-Identifier: Apache-2.0
//! The same person or the same company twice in a project.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{ApiResult, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolBody, ToolHints, ToolNote};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::views::{NamedCompanyView, PersonView};
use super::{named, open, who};
use crate::same::list::{Behind, Duplicate, Two};
use crate::tables::duplicate::{PairState, Reason};
use crate::tables::kinds::Subject;

/// How many pairs one page has when nobody says.
const USUAL: u32 = 50;

pub(crate) fn list_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_duplicates"))
        .description("List pairs of people, or of companies, that look like one, each with the reasons. The sure ones come first. Pinler looks for them in the night after a change and joins nobody by itself, so show the pairs to whoever you work for and let them decide.")
        .hints(ToolHints::reads().open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn apart_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("keep_apart"))
        .changes(named::pair("Notes that these two are different. They are not proposed again."))
        .description("Note that the two of a pair are different people or companies. The pair is not proposed again. Only do this when somebody told you that they are two.")
        .hints(ToolHints::writes().destructive(false).idempotent(true).open_world(false))
        .rename(Member::path("id"), "projectId")
        .body(ToolBody::EmptyObject)
}

/// Whether pairs of people or of companies are asked for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
#[schema(as = DuplicatesOf)]
pub(crate) enum OfInput {
    #[default]
    People,
    Companies,
}

impl From<OfInput> for Subject {
    fn from(of: OfInput) -> Self {
        match of {
            OfInput::People => Self::Person,
            OfInput::Companies => Self::Company,
        }
    }
}

/// Which pairs somebody wants to see.
#[derive(Debug, Clone, Deserialize, IntoParams)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Asked {
    /// People when left out.
    #[param(inline, required = false, nullable = false)]
    of: Option<OfInput>,
    /// Only this pair, of people or of companies, as long as it waits. Then nothing else counts.
    #[param(required = false, nullable = false)]
    pair_id: Option<Uuid>,
    /// The `next` of the page before.
    #[param(required = false, nullable = false, max_length = 60)]
    after: Option<String>,
    /// How many pairs the page has, 50 when left out.
    #[param(required = false, nullable = false, minimum = 1, maximum = 200)]
    limit: Option<u32>,
}

/// What two have in common, so that they look like one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
#[schema(as = DuplicateReason)]
pub(crate) enum ReasonView {
    /// Their addresses lead to one mailbox: ines@example.com and ines+news@example.com.
    Mailbox,
    /// They have the same login at the same place.
    Login,
    /// The same page is about them.
    Page,
    /// They have the same name and work at the same company.
    NameAndCompany,
    /// They have the same phone number and the same family name.
    PhoneAndFamilyName,
    /// Two companies have the same name.
    Name,
}

impl From<Reason> for ReasonView {
    fn from(reason: Reason) -> Self {
        match reason {
            Reason::Mailbox => Self::Mailbox,
            Reason::Login => Self::Login,
            Reason::Page => Self::Page,
            Reason::NameAndCompany => Self::NameAndCompany,
            Reason::PhoneAndFamilyName => Self::PhoneAndFamilyName,
            Reason::Name => Self::Name,
        }
    }
}

/// Two people or two companies of the project that look like one.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = PossibleDuplicate)]
pub(crate) struct DuplicateView {
    id: Uuid,
    /// The strongest first.
    reasons: Vec<ReasonView>,
    /// Whether the reasons say that they are one. If not, they may be. Two whose names do not fit are never sure.
    sure: bool,
    /// Whether somebody said that they are two.
    different: bool,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    found_at: OffsetDateTime,
    /// The two people, the one the project knew first at the beginning. Empty for companies.
    people: Vec<PersonView>,
    /// The two companies in the same order. Empty for people.
    companies: Vec<NamedCompanyView>,
}

impl From<&Duplicate> for DuplicateView {
    fn from(pair: &Duplicate) -> Self {
        let row = &pair.row;
        let (people, companies) = match &pair.two {
            Two::People(two) => (two.iter().map(PersonView::from).collect(), Vec::new()),
            Two::Companies(two) => (Vec::new(), two.iter().map(NamedCompanyView::from).collect()),
        };
        Self {
            id: row.id,
            reasons: row.reasons.0.iter().copied().map(Into::into).collect(),
            sure: row.sure,
            different: row.state == PairState::Different,
            found_at: row.found_at,
            people,
            companies,
        }
    }
}

/// A page of the pairs that wait for a person.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = DuplicatesPage)]
pub(crate) struct PageView {
    pairs: Vec<DuplicateView>,
    /// Give this as `after` for the next page. Null on the last one.
    #[schema(required = true)]
    next: Option<String>,
    /// How many pairs wait. Counted with the first page, and null on the others and for one pair alone.
    #[schema(required = true)]
    number: Option<u64>,
    /// When the project was last compared. What changed since is not in the list yet. Null when it never was.
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime, required = true)]
    compared_at: Option<OffsetDateTime>,
}

/// List duplicates
///
/// Pairs of people, or of companies, that look like one, the sure ones first. Pinler looks for them in the night after a
/// change, and says when it looked last. It joins nobody by itself.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/people/duplicates",
    operation_id = "listDuplicates",
    tag = "People",
    params(("id" = Uuid, Path, description = "The project."), Asked),
    responses(
        (status = 200, description = "Successful response.", body = PageView),
        (status = 422, description = "The place after which the page starts is none.")
    )
)]
pub(crate) async fn list_duplicates(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(asked): Query<Asked>,
) -> ApiResult<Json<PageView>> {
    let after = asked.after.as_deref().map(|text| {
        let refused = "Give the place exactly as the page before gave it.";
        Behind::read(text).ok_or_else(|| Problem::new(422, "invalid_cursor", refused))
    });
    let after = after.transpose()?;
    let subject = asked.of.unwrap_or_default().into();
    let limit = asked.limit.unwrap_or(USUAL).into();
    let opened = open(&cx, &caller, id).await?;
    let people = opened.people(&cx);
    let found = match asked.pair_id {
        Some(pair) => people.waiting_pair(pair).await?,
        None => people.list_duplicates(subject, after, limit).await?,
    };
    let compared = people.compared().await?;
    let number = if after.is_none() && asked.pair_id.is_none() {
        Some(people.count_duplicates(subject).await?)
    } else {
        None
    };
    Ok(Json(PageView {
        pairs: found.pairs.iter().map(DuplicateView::from).collect(),
        next: found.next.map(Behind::text),
        number,
        compared_at: compared.map(|last| last.compared_at),
    }))
}

/// Keep two apart
///
/// Notes that the two of a pair are different. The pair leaves the list and is not proposed again.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/people/duplicates/{pairId}/different",
    operation_id = "keepApart",
    tag = "People",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("pairId" = Uuid, Path, description = "The pair.")
    ),
    responses((status = 200, description = "Successful response.", body = DuplicateView))
)]
pub(crate) async fn keep_apart(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, pair)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<DuplicateView>> {
    let actor = who(&caller)?;
    let opened = open(&cx, &caller, id).await?;
    let pair = opened.people(&cx).keep_apart(pair, &actor).await?;
    opened.txn.commit().await?;
    Ok(Json(DuplicateView::from(&pair)))
}
