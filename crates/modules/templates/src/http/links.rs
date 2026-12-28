// SPDX-License-Identifier: Apache-2.0
//! Trying the links of a text: asked for here, done by a job, read with the checks.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use ever_pinler_auth::SignedIn;
use ever_pinler_http::{ApiResult, Path};
use ever_pinler_module_api::ModuleContext;
use serde::Serialize;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use super::items::{Found, found};
use super::refusals::no_text;
use super::texts::read_language;
use crate::checks::links::{self, Address, Known, LinkRules, MOST, Stands};
use crate::tables::link;
use crate::tables::link::LinkState;
use crate::texts::{self, StoredWords};
use crate::versions;

/// What is known of the page behind a link.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
#[schema(as = TemplateLinkState)]
pub(super) enum LinkStateView {
    /// Nobody tried it.
    NotTried,
    /// It is tried now. Read the checks again in a moment.
    Trying,
    /// It waits, because the project tried as many links in this hour as it may.
    Later,
    /// The page is there.
    Works,
    /// The server says that the page is not there, or that it cannot show it.
    Gone,
    /// The server answered, but not whether a person would see the page. Many sites turn programs away.
    Unclear,
    /// It could not be opened. A finding says what happened.
    NotReached,
    /// Nobody opens it, because that could use it up: a way to leave a list, to confirm something or to sign in.
    NotOpened,
}

/// A page that a text leads to. A value in its address is replaced by its example.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = TemplateLinkTried)]
pub(super) struct LinkView {
    address: String,
    /// Where the text leads there, such as blocks.3.
    places: Vec<String>,
    state: LinkStateView,
    /// The status of the last answer. Null when nothing answered.
    #[schema(required = true)]
    status: Option<i32>,
    /// When it was tried last. Null when nobody tried it.
    #[schema(required = true, value_type = Option<String>, format = DateTime)]
    #[serde(with = "ever_pinler_core::moment::option")]
    tried_at: Option<OffsetDateTime>,
    /// When a link that waits is tried. Null for every other one.
    #[schema(required = true, value_type = Option<String>, format = DateTime)]
    #[serde(with = "ever_pinler_core::moment::option")]
    waits_until: Option<OffsetDateTime>,
    /// Why nobody opened it, for a link that waits or that nobody opens. Null for every other one.
    #[schema(required = true)]
    note: Option<String>,
}

/// The pages a text leads to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = TemplateLinksTried)]
pub(super) struct LinksView {
    links: Vec<LinkView>,
    /// How many pages are not tried, because at most 50 of a text are.
    left_out: usize,
}

/// Try the links of a template in one language
///
/// The pages behind the links of the draft, and of the version that waits for a yes, are opened in the background. Read
/// the checks of the text for what came of it. An address with an answer from the last minute is not tried again. Links
/// that come with each message are never opened, and neither is an address that may do something when it is opened, such
/// as leaving a list. A project has 500 tries in an hour, 60 of them at one site, and a redirect counts as one more. All
/// projects of a workspace together have 2,000, and those of a visitor without an account 100. A link beyond them waits
/// and says until when.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/templates/{templateId}/texts/{language}/try-links",
    operation_id = "tryTemplateLinks",
    tag = "Templates",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("templateId" = Uuid, Path, description = "The template."),
        ("language" = String, Path, description = "The language, such as de or pt-BR."),
    ),
    responses((status = 202, description = "The links are tried.", body = LinksView))
)]
pub(super) async fn try_template_links(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, template, language)): Path<(Uuid, Uuid, String)>,
) -> ApiResult<(StatusCode, Json<LinksView>)> {
    let language = read_language(language)?;
    let Found { txn, project, row } = found(&cx, &caller, id, template).await?;
    let draft = texts::find(&txn, row.id, &language).await?;
    let draft = draft.ok_or_else(no_text)?;
    let rules = LinkRules::built_in()?;
    let mut addresses = links::addresses(rules, &StoredWords::of_draft(&draft).read()?);
    let waiting = match draft.asked_version_id {
        Some(version) => versions::find(&txn, &row, version).await?,
        None => None,
    };
    if let Some(version) = waiting {
        let words = StoredWords::of_version(&version).read()?;
        for address in links::addresses(rules, &words) {
            if !addresses.iter().any(|known| known.key == address.key) {
                addresses.push(address);
            }
        }
    }
    let mut opened: usize = 0;
    addresses.retain(|one| {
        opened += usize::from(!one.is_left_alone);
        one.is_left_alone || opened <= MOST
    });
    let left_out = opened.saturating_sub(MOST);
    let now = cx.now();
    let try_id = cx.ids().next();
    if links::ask(&txn, project, &addresses, try_id, now).await? {
        cx.jobs().add(&txn, links::of_try(try_id)).await?;
    }
    let known = links::known(&txn, project, &addresses).await?;
    txn.commit().await?;
    let links = views(rules, &addresses, &known, now);
    Ok((StatusCode::ACCEPTED, Json(LinksView { links, left_out })))
}

/// The pages behind the links of a text with what is known of each.
pub(super) fn views(
    rules: &LinkRules,
    addresses: &[Address],
    known: &Known,
    now: OffsetDateTime,
) -> Vec<LinkView> {
    let addresses = addresses.iter();
    addresses
        .map(|one| view(rules, one, known.get(&one.key), now))
        .collect()
}

fn view(
    rules: &LinkRules,
    address: &Address,
    link: Option<&link::Model>,
    now: OffsetDateTime,
) -> LinkView {
    let stands = link.map_or(Stands::Over, |link| Stands::of(link, now));
    let state = match (stands, link.and_then(|link| link.state)) {
        _ if address.is_left_alone => LinkStateView::NotOpened,
        (Stands::Now, _) => LinkStateView::Trying,
        (Stands::Later(_), _) => LinkStateView::Later,
        (Stands::Over, None) => LinkStateView::NotTried,
        (Stands::Over, Some(LinkState::Works)) => LinkStateView::Works,
        (Stands::Over, Some(LinkState::Gone)) => LinkStateView::Gone,
        (Stands::Over, Some(LinkState::Unclear)) => LinkStateView::Unclear,
        (Stands::Over, Some(LinkState::NotReached)) => LinkStateView::NotReached,
        (Stands::Over, Some(LinkState::NotOpened)) => LinkStateView::NotOpened,
    };
    let waits_until = match stands {
        Stands::Later(until) => Some(until),
        Stands::Over | Stands::Now => None,
    };
    let note = match (state, waits_until) {
        (LinkStateView::NotOpened, _) => Some(rules.of_one_nobody_opens().to_owned()),
        (_, Some(until)) => Some(rules.of_one_that_waits(until)),
        _ => None,
    };
    LinkView {
        address: address.page.clone(),
        places: address.places.clone(),
        state,
        status: link.and_then(|link| link.status),
        tried_at: link.and_then(|link| link.tried_at),
        waits_until,
        note,
    }
}
