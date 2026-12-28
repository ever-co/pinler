// SPDX-License-Identifier: Apache-2.0
//! What the engines read: the domains the answers of a filter cite, whose they are, how much of it is the brand's own,
//! the pages of one domain, and the step that marks a domain as the brand's or a competitor's.

use std::collections::{BTreeMap, HashMap};

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_http::{ApiResult, Body, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::overview::{Asked, FiguresQuery, before};
use super::{Opened, open};
use crate::domain::caps::day_of;
use crate::domain::setup::website;
use crate::domain::source_kinds::{COMPETITOR, OWN, by_name, written};
use crate::reading::read_soon;
use crate::store::companies::{brand_row, companies_of};
use crate::store::figures::{Days, Filter};
use crate::store::pages::{PageRow, readings};
use crate::store::source_kinds::{own_kinds, set_kind};
use crate::store::sources::{
    DomainSum, PageSum, answers_citing, domains_cited, mark, nearest, owners, pages_cited, said_of,
};
use crate::tables::kinds::{CompanyKind, ReadState};

/// The domains of a page of the list, and the pages of one domain.
const MOST_DOMAINS: usize = 200;
const MOST_PAGES: u64 = 100;
const NO_COMPANY: &str = "This project tracks no such company.";
const OWN_SITE: &str = "The site of the brand stays its own. Change it in the brand's set-up.";

/// A share of the citations or the answers, with what it is made of.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PartView {
    /// From 0 to 1.
    pub(crate) value: f64,
    pub(crate) part: i64,
    pub(crate) whole: i64,
    /// The same in the period before; empty when it had none.
    pub(crate) before: Option<f64>,
}

#[expect(clippy::cast_precision_loss, reason = "counts stay far below 2^52")]
pub(super) fn share(part: i64, whole: i64) -> Option<f64> {
    (whole > 0).then(|| part as f64 / whole as f64)
}

fn part_view(now: (i64, i64), earlier: (i64, i64)) -> Option<PartView> {
    share(now.0, now.1).map(|value| PartView {
        value,
        part: now.0,
        whole: now.1,
        before: share(earlier.0, earlier.1),
    })
}

/// A cited domain.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CitedDomainView {
    pub(crate) domain: String,
    /// The tracked company it belongs to.
    pub(crate) company_id: Option<Uuid>,
    pub(crate) company: Option<String>,
    /// It is the brand's own.
    pub(crate) own: bool,
    /// What kind of site it is: a kind the workspace gave it, or `own`, `competitor`, `blog`, `community`, `directory`,
    /// `news`, `press`, `public`, `reference`, `shop`, `video` or `other`, read from its name.
    pub(crate) kind: String,
    /// The workspace gave it that kind itself.
    pub(crate) kind_set: bool,
    /// Its pages in the answers, each once an answer.
    pub(crate) citations: i64,
    /// Its share of all citations, from 0 to 1.
    pub(crate) share: f64,
    pub(crate) answers: i64,
    pub(crate) prompts: i64,
    /// Its mean place in the list of links of an answer, from 1.
    pub(crate) place: Option<f64>,
    /// Its citations in the period before.
    pub(crate) before: i64,
}

/// The cited domains of one kind.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SourceKindView {
    pub(crate) kind: String,
    pub(crate) domains: usize,
    pub(crate) citations: i64,
    /// Its share of all citations, from 0 to 1.
    pub(crate) share: f64,
    /// Its citations in the period before.
    pub(crate) before: i64,
}

/// Which of the cited domains.
#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct SourcesQuery {
    /// Only the domains of this kind. The figures and the kinds stay those of all.
    #[serde(default)]
    pub(crate) kind: Option<String>,
}

/// A company a domain can belong to.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DomainOwnerView {
    pub(crate) id: Uuid,
    pub(crate) name: String,
    /// It is the brand itself.
    pub(crate) own: bool,
}

/// What the answers of a filter cite.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SourcesView {
    pub(crate) citations: i64,
    /// The citations of the brand's own domains of all citations; empty without a citation.
    pub(crate) own_share: Option<PartView>,
    /// The answers that cite the brand's own domains of those that cite any page, among the answers still kept.
    pub(crate) cited_answers: Option<PartView>,
    /// The kinds of the cited domains, the most cited first. Their domains and citations add up to all.
    pub(crate) kinds: Vec<SourceKindView>,
    /// How many domains are cited, of the kind asked for; the list holds the 200 most cited ones.
    pub(crate) all_domains: usize,
    pub(crate) domains: Vec<CitedDomainView>,
    /// The companies a domain can be marked for: the brand first, then its competitors.
    pub(crate) owners: Vec<DomainOwnerView>,
}

pub(crate) fn sources_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_visibility_sources"))
        .description("Read which domains the answers of a project cite in a period: citations, answers, prompts, mean place and the period before, whose domain it is, and how much of all of it is the brand's own. Each domain has a kind of site; ask for one kind with `kind`. Takes the filters of the overview.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

/// Whose domains there are: the marks, and the name and kind of each company. And what kind of site each is.
pub(super) struct Owners {
    marks: BTreeMap<String, Uuid>,
    kinds: BTreeMap<String, String>,
    companies: Vec<DomainOwnerView>,
}

impl Owners {
    pub(super) async fn read(txn: &TenantTxn, project: Uuid) -> Result<Self, DbErr> {
        let mut tracked = companies_of(txn, project, CompanyKind::Brand).await?;
        tracked.extend(companies_of(txn, project, CompanyKind::Competitor).await?);
        let companies = tracked.into_iter().map(|read| DomainOwnerView {
            id: read.company.id,
            own: read.company.kind == CompanyKind::Brand,
            name: read.company.name,
        });
        Ok(Self {
            marks: owners(txn, project).await?,
            kinds: own_kinds(txn).await?,
            companies: companies.collect(),
        })
    }

    pub(super) fn companies(&self) -> &[DomainOwnerView] {
        &self.companies
    }

    pub(super) fn company(&self, id: Uuid) -> Option<&DomainOwnerView> {
        self.companies.iter().find(|one| one.id == id)
    }

    pub(super) fn of(&self, domain: &str) -> Option<&DomainOwnerView> {
        self.company(*said_of(&self.marks, domain)?)
    }

    /// The domain above this one that makes it a company's too, and that company.
    fn above(&self, domain: &str) -> Option<(&str, &DomainOwnerView)> {
        let (_, parent) = domain.split_once('.')?;
        let (above, company) = nearest(&self.marks, parent)?;
        Some((above, self.company(*company)?))
    }

    /// The kind of a domain, and whether the workspace said so itself.
    pub(super) fn kind(&self, domain: &str) -> (&str, bool) {
        if let Some(kind) = said_of(&self.kinds, domain) {
            return (kind, true);
        }
        let kind = match self.of(domain) {
            Some(one) if one.own => OWN,
            Some(_) => COMPETITOR,
            None => by_name(domain),
        };
        (kind, false)
    }

    /// The kinds of these domains, the most cited first, each beside its citations in the period before.
    fn by_kind(&self, cited: &[DomainSum], earlier: &[DomainSum]) -> Vec<SourceKindView> {
        let mut kinds: BTreeMap<&str, SourceKindView> = BTreeMap::new();
        let all: i64 = cited.iter().map(|one| one.citations).sum();
        for one in cited {
            let kind = self.kind(&one.domain).0;
            let row = kinds.entry(kind).or_insert_with(|| SourceKindView {
                kind: kind.to_owned(),
                domains: 0,
                citations: 0,
                share: 0.0,
                before: 0,
            });
            row.domains += 1;
            row.citations += one.citations;
        }
        for one in earlier {
            if let Some(row) = kinds.get_mut(self.kind(&one.domain).0) {
                row.before += one.citations;
            }
        }
        let mut kinds: Vec<SourceKindView> = kinds
            .into_values()
            .map(|row| SourceKindView {
                share: share(row.citations, all).unwrap_or(0.0),
                ..row
            })
            .collect();
        kinds.sort_by_key(|row| std::cmp::Reverse(row.citations));
        kinds
    }

    /// Whether any tracked competitor has a domain.
    pub(super) fn rivals_have_domains(&self) -> bool {
        let mut marked = self.marks.values();
        marked.any(|id| self.company(*id).is_some_and(|one| !one.own))
    }

    /// Those of the cited domains that are the brand's own. A name below one of them that was marked for a competitor
    /// is not among them, so every figure of the page counts the same domains.
    fn own<'a>(&self, cited: &'a [DomainSum]) -> impl Iterator<Item = &'a DomainSum> {
        cited
            .iter()
            .filter(move |one| self.of(&one.domain).is_some_and(|owner| owner.own))
    }

    /// Of all citations, those of the brand's own domains.
    fn own_part(&self, cited: &[DomainSum]) -> (i64, i64) {
        (
            self.own(cited).map(|one| one.citations).sum(),
            cited.iter().map(|one| one.citations).sum(),
        )
    }
}

fn whole(count: u64) -> i64 {
    i64::try_from(count).unwrap_or(i64::MAX)
}

async fn citing(
    txn: &TenantTxn,
    project: Uuid,
    filter: &Filter,
    days: Days,
    own: &[String],
) -> Result<(i64, i64), DbErr> {
    let (any, ours) = answers_citing(txn, project, filter, days, own).await?;
    Ok((whole(ours), whole(any)))
}

/// Read what the answers cite
///
/// A page counts once an answer. A domain belongs to a company from the moment it is marked, for every day there is.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/visibility/sources",
    operation_id = "getVisibilitySources",
    params(("id" = Uuid, Path, description = "The project."), SourcesQuery, FiguresQuery),
    responses(
        (status = 200, description = "The cited domains and the brand's part.", body = SourcesView),
        (status = 422, description = "The days or an id do not read.")
    )
)]
pub(crate) async fn get_visibility_sources(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(SourcesQuery { kind: wanted }): Query<SourcesQuery>,
    Query(query): Query<FiguresQuery>,
) -> ApiResult<Json<SourcesView>> {
    let Asked { filter, days } = query.read(day_of(cx.now()))?;
    let Opened { txn, project, .. } = open(&cx, &caller, id).await?;
    let marked = Owners::read(&txn, project).await?;
    let earlier_days = before(days);
    let cited = domains_cited(&txn, project, &filter, days).await?;
    let earlier = domains_cited(&txn, project, &filter, earlier_days).await?;
    let own = |cited: &[DomainSum]| -> Vec<String> {
        marked.own(cited).map(|one| one.domain.clone()).collect()
    };
    let answers = citing(&txn, project, &filter, days, &own(&cited)).await?;
    let answers_before = citing(&txn, project, &filter, earlier_days, &own(&earlier)).await?;
    let (ours, all) = marked.own_part(&cited);
    let before: BTreeMap<&str, i64> = earlier
        .iter()
        .map(|one| (one.domain.as_str(), one.citations))
        .collect();
    let own_before = marked.own_part(&earlier);
    let of_kind = |one: &&DomainSum| {
        let wanted = wanted.as_deref();
        wanted.is_none_or(|wanted| marked.kind(&one.domain).0 == wanted)
    };
    let listed: Vec<&DomainSum> = cited.iter().filter(of_kind).collect();
    let domains = listed.iter().take(MOST_DOMAINS).map(|one| {
        let owner = marked.of(&one.domain);
        let (kind, kind_set) = marked.kind(&one.domain);
        CitedDomainView {
            domain: one.domain.clone(),
            company_id: owner.map(|one| one.id),
            company: owner.map(|one| one.name.clone()),
            own: owner.is_some_and(|one| one.own),
            kind: kind.to_owned(),
            kind_set,
            citations: one.citations,
            share: share(one.citations, all).unwrap_or(0.0),
            answers: one.answers,
            prompts: one.prompts,
            place: share(one.place_sum, one.citations),
            before: before.get(one.domain.as_str()).copied().unwrap_or(0),
        }
    });
    let domains = domains.collect();
    Ok(Json(SourcesView {
        citations: all,
        own_share: part_view((ours, all), own_before),
        cited_answers: part_view(answers, answers_before),
        kinds: marked.by_kind(&cited, &earlier),
        all_domains: listed.len(),
        domains,
        owners: marked.companies,
    }))
}

/// A cited page.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CitedPageView {
    pub(crate) url: String,
    pub(crate) title: Option<String>,
    /// The answers that cite it.
    pub(crate) citations: i64,
    pub(crate) prompts: i64,
    /// What Pinler read there; empty until it did. A page is read again 30 days later, when it is still cited.
    pub(crate) reading: Option<PageReadingView>,
}

/// How the last reading of a cited page ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum CitedPageReadingState {
    Read,
    /// The site says that the page is not there any more.
    Gone,
    /// The page did not answer, or its site asks not to be read.
    Failed,
}

/// What Pinler read on a cited page.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PageReadingView {
    pub(crate) state: CitedPageReadingState,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    pub(crate) read_at: OffsetDateTime,
    /// As the page says.
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub(crate) published_at: Option<OffsetDateTime>,
    pub(crate) author: Option<String>,
}

pub(super) fn reading_view(row: PageRow) -> Option<PageReadingView> {
    let state = match row.read_state {
        ReadState::Waiting => return None,
        ReadState::Read => CitedPageReadingState::Read,
        ReadState::Gone => CitedPageReadingState::Gone,
        ReadState::Failed => CitedPageReadingState::Failed,
    };
    Some(PageReadingView {
        state,
        read_at: row.read_at?,
        published_at: row.published_at,
        author: row.author,
    })
}

impl CitedPageView {
    /// A page with what was read of it.
    pub(crate) fn of(page: PageSum, readings: &mut HashMap<String, PageRow>) -> Self {
        Self {
            url: page.url,
            title: page.title,
            citations: page.citations,
            prompts: page.prompts,
            reading: readings.remove(&page.page_key).and_then(reading_view),
        }
    }
}

/// The cited pages of a domain.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CitedPagesView {
    /// The 100 most cited ones, among the answers still kept.
    pub(crate) pages: Vec<CitedPageView>,
}

pub(crate) fn pages_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_visibility_cited_pages"))
        .description("List the pages of one domain that the answers of a project cite in a period, the most cited first, with the prompts behind them, and when each was read, published and by whom. Takes the filters of the overview.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

/// List the cited pages of a domain
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/visibility/sources/{domain}/pages",
    operation_id = "listVisibilityCitedPages",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("domain" = String, Path, description = "The domain, as the sources name it."),
        FiguresQuery
    ),
    responses(
        (status = 200, description = "The pages.", body = CitedPagesView),
        (status = 422, description = "The days or an id do not read.")
    )
)]
pub(crate) async fn list_visibility_cited_pages(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, domain)): Path<(Uuid, String)>,
    Query(query): Query<FiguresQuery>,
) -> ApiResult<Json<CitedPagesView>> {
    let Asked { filter, days } = query.read(day_of(cx.now()))?;
    let Opened { txn, project, .. } = open(&cx, &caller, id).await?;
    let pages = pages_cited(&txn, project, &filter, days, &domain, MOST_PAGES).await?;
    let keys = pages.iter().map(|page| page.page_key.clone()).collect();
    let mut readings = readings(&txn, project, keys).await?;
    let pages = pages.into_iter();
    let pages = pages.map(|page| CitedPageView::of(page, &mut readings));
    Ok(Json(CitedPagesView {
        pages: pages.collect(),
    }))
}

const WHOLE_SITE: &str = "Citations are counted by site. Leave out what follows the domain.";

/// A site as the citations are counted. One with a path is refused: the whole site would be meant, such as that of a
/// network where the brand has an account.
fn cited_site(domain: &str) -> Result<String, Problem> {
    let wrong = |why: &'static str| Problem::new(422, "invalid_domain", why);
    let site = website(domain).map_err(wrong)?;
    match site.path {
        Some(_) => Err(wrong(WHOLE_SITE)),
        None => Ok(site.host),
    }
}

/// Whose domain it is.
#[derive(Debug, Clone, Deserialize, JsonSchema, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct DomainMark {
    /// The brand's company or a competitor of the project; empty when it belongs to nobody tracked.
    pub(crate) company_id: Option<Uuid>,
}

pub(crate) fn mark_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("mark_visibility_domain"))
        .changes(super::shown::owner("Says whose domain this is."))
        .description("Say whose domain a cited domain is: the brand's own, a tracked competitor's, or nobody's. The sources count it at once for every day there is, and the stored answers are matched again, as one that only writes this domain names the company too. No model is asked for it.")
        .hints(ToolHints::writes().idempotent(true).open_world(false))
        .rename(Member::path("id"), "projectId")
}

/// Mark a domain as the brand's or a competitor's
///
/// The sources count it at once for every day there is, and for the names below it. The stored answers are matched again,
/// as one that only writes the domain names the company too. No model is asked for it.
#[utoipa::path(
    put,
    path = "/v1/projects/{id}/visibility/sources/{domain}",
    operation_id = "markVisibilityDomain",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("domain" = String, Path, description = "The domain, as the sources name it.")
    ),
    request_body = DomainMark,
    responses(
        (status = 204, description = "The domain is marked."),
        (status = 404, description = "The project tracks no such company."),
        (status = 409, description = "The site of the brand stays its own, and a domain below one of a company is not nobody's."),
        (status = 422, description = "It is not a domain.")
    )
)]
pub(crate) async fn mark_visibility_domain(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, domain)): Path<(Uuid, String)>,
    Body(DomainMark { company_id }): Body<DomainMark>,
) -> ApiResult<StatusCode> {
    let domain = cited_site(&domain)?;
    let opened = open(&cx, &caller, id).await?;
    let (txn, project) = (&opened.txn, opened.project);
    let marked = Owners::read(txn, project).await?;
    let owner = company_id.and_then(|company| marked.company(company));
    if company_id.is_some() && owner.is_none() {
        return Err(Problem::new(404, "not_found", NO_COMPANY).into());
    }
    // The brand may stand on another site than the one the project was made with.
    let brand = brand_row(txn, project).await?;
    let own_site = brand.is_some_and(|brand| brand.host == domain)
        || super::same_domain(&domain, &opened.site.domain);
    if own_site && !owner.is_some_and(|one| one.own) {
        return Err(Problem::new(409, "own_site", OWN_SITE).into());
    }
    if company_id.is_none()
        && let Some((above, one)) = marked.above(&domain)
    {
        let sentence = format!(
            "{domain} belongs to {} because {above} does. Pick another company for it, or change {above} first.",
            one.name
        );
        return Err(Problem::new(409, "owned_above", sentence).into());
    }
    let before = marked.marks.get(&domain).copied();
    if before == company_id {
        return Ok(StatusCode::NO_CONTENT);
    }
    mark(txn, cx.ids(), project, &domain, company_id, cx.now()).await?;
    let mut moved = [before, company_id].into_iter().flatten();
    let own = moved.any(|company| marked.company(company).is_some_and(|one| one.own));
    opened.writer(&cx).domain_moved(own).await?;
    read_soon(&cx, txn, project).await?;
    opened.txn.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// What kind of site a domain is.
#[derive(Debug, Clone, Deserialize, JsonSchema, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct DomainKindInput {
    /// Any name of 1 to 40 characters; empty for the kind Pinler reads from the domain.
    pub(crate) kind: Option<String>,
}

pub(crate) fn kind_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("set_visibility_source_kind"))
        .description("Say what kind of site a cited domain is, in the workspace's own words, such as `news` or `Partner sites`. It holds for the names below the domain, in every project of the workspace, and at once for every day there is. Leave the kind empty to go back to the one Pinler reads from the name.")
        .hints(ToolHints::writes().idempotent(true).open_world(false))
        .rename(Member::path("id"), "projectId")
}

/// Say what kind of site a domain is
///
/// In every project of the workspace, for the names below it too, and at once for every day there is.
#[utoipa::path(
    put,
    path = "/v1/projects/{id}/visibility/sources/{domain}/kind",
    operation_id = "setVisibilitySourceKind",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("domain" = String, Path, description = "The domain, as the sources name it.")
    ),
    request_body = DomainKindInput,
    responses(
        (status = 204, description = "The kind is kept."),
        (status = 422, description = "It is not a domain alone, or the kind is too long or says whose site it is.")
    )
)]
pub(crate) async fn set_visibility_source_kind(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, domain)): Path<(Uuid, String)>,
    Body(DomainKindInput { kind }): Body<DomainKindInput>,
) -> ApiResult<StatusCode> {
    let domain = cited_site(&domain)?;
    let kind = kind
        .as_deref()
        .map(written)
        .transpose()
        .map_err(|why| Problem::new(422, "invalid_kind", why))?;
    let Opened { txn, .. } = open(&cx, &caller, id).await?;
    set_kind(&txn, cx.ids(), &domain, kind, cx.now()).await?;
    txn.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
