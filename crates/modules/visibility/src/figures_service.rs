// SPDX-License-Identifier: Apache-2.0
//! `visibility.figures@1`: the headline figures of a project, the pages its answers cite beside competitors, the pages of
//! tracked companies they cite, and its prompts, for the modules that build on them.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::problem::Problem;
use ever_pinler_db::{DbErr, TenantTxn, unanswered};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::{ProjectId, Projects};
use ever_pinler_visibility_api::{
    CitedPage, CitedPagesAsked, CitingPage, CitingPagesAsked, FigureFilter, Figures, FiguresAsked,
    PageOwner, Visibility, VisibilityPrompt, check_days,
};
use time::Duration;
use uuid::Uuid;

use crate::domain::caps::day_of;
use crate::domain::figures::{Figure, Voice, position, shares, tone, visibility};
use crate::store::citing::{Link, Naming, answers_beside, cited_for, links_of, named_in};
use crate::store::companies::companies_of;
use crate::store::figures::{Days, Filter, period};
use crate::store::prompts::{prompts_of, tags_of, texts_of};
use crate::store::sources::{owners, said_of};
use crate::tables::kinds::CompanyKind;

/// The latest answers whose pages are looked at, and the most pages of one answer of this service.
const ANSWERS: u64 = 500;
const PAGES: usize = 1_000;

/// The service, over the tables of the workspace a call is for.
pub(crate) struct FiguresService(pub(crate) ModuleContext);

/// The brand and the competitors of a project.
struct Tracked {
    brand: Vec<Uuid>,
    competitors: Vec<Uuid>,
}

impl Tracked {
    async fn read(txn: &TenantTxn, project: Uuid) -> Result<Self, DbErr> {
        let of = async |kind| -> Result<Vec<Uuid>, DbErr> {
            let companies = companies_of(txn, project, kind).await?;
            Ok(companies.into_iter().map(|one| one.company.id).collect())
        };
        Ok(Self {
            brand: of(CompanyKind::Brand).await?,
            competitors: of(CompanyKind::Competitor).await?,
        })
    }

    fn owner(&self, company: Uuid) -> Option<PageOwner> {
        if self.brand.contains(&company) {
            return Some(PageOwner::Brand);
        }
        let tracked = self.competitors.contains(&company);
        tracked.then_some(PageOwner::Competitor { company })
    }
}

impl FiguresService {
    /// A transaction in the workspace of the call, once the project is found there.
    async fn open(&self, call: &Call, project: ProjectId) -> Answer<Result<TenantTxn, Problem>> {
        let scope = call.scope()?;
        let projects = self.0.service::<dyn Projects>(&scope).await;
        let projects = projects.map_err(unanswered)?;
        if let Err(problem) = projects.find(call, project).await? {
            return Ok(Err(problem));
        }
        Ok(Ok(self.0.txn(&scope).await.map_err(unanswered)?))
    }

    /// The last so many days, today counted.
    fn last(&self, days: u32) -> Days {
        let to = day_of(self.0.now());
        let from = to.saturating_sub(Duration::days(i64::from(days) - 1));
        Days { from, to }
    }
}

#[async_trait]
impl Visibility for FiguresService {
    async fn figures(&self, call: &Call, asked: FiguresAsked) -> Answer<Result<Figures, Problem>> {
        if let Err(problem) = asked.filter.check() {
            return Ok(Err(problem));
        }
        let txn = match self.open(call, asked.project).await? {
            Ok(txn) => txn,
            Err(problem) => return Ok(Err(problem)),
        };
        let figures = headline(&txn, asked.project.0, asked.filter).await;
        let figures = figures.map_err(unanswered)?;
        txn.commit().await.map_err(unanswered)?;
        Ok(Ok(figures))
    }

    async fn citing_pages(
        &self,
        call: &Call,
        asked: CitingPagesAsked,
    ) -> Answer<Result<Vec<CitingPage>, Problem>> {
        if let Err(problem) = check_days(asked.days) {
            return Ok(Err(problem));
        }
        let txn = match self.open(call, asked.project).await? {
            Ok(txn) => txn,
            Err(problem) => return Ok(Err(problem)),
        };
        let days = self.last(asked.days);
        let pages = citing(
            &txn,
            asked.project.0,
            asked.competitor,
            &Filter::default(),
            days,
        )
        .await;
        let pages = pages.map_err(unanswered)?;
        txn.commit().await.map_err(unanswered)?;
        Ok(Ok(pages))
    }

    async fn cited_pages(
        &self,
        call: &Call,
        asked: CitedPagesAsked,
    ) -> Answer<Result<Vec<CitedPage>, Problem>> {
        if let Err(problem) = check_days(asked.days) {
            return Ok(Err(problem));
        }
        let txn = match self.open(call, asked.project).await? {
            Ok(txn) => txn,
            Err(problem) => return Ok(Err(problem)),
        };
        let pages = cited(&txn, asked.project.0, self.last(asked.days)).await;
        let pages = pages.map_err(unanswered)?;
        txn.commit().await.map_err(unanswered)?;
        Ok(Ok(pages))
    }

    async fn prompts(
        &self,
        call: &Call,
        project: ProjectId,
    ) -> Answer<Result<Vec<VisibilityPrompt>, Problem>> {
        let txn = match self.open(call, project).await? {
            Ok(txn) => txn,
            Err(problem) => return Ok(Err(problem)),
        };
        let prompts = asked_of(&txn, project.0).await.map_err(unanswered)?;
        txn.commit().await.map_err(unanswered)?;
        Ok(Ok(prompts))
    }
}

fn filter_of(asked: FigureFilter) -> (Filter, Days) {
    let days = Days {
        from: asked.from,
        to: asked.to,
    };
    let filter = Filter {
        engines: asked.engines,
        tags: asked.tags,
        countries: asked.countries,
        branded: asked.branded,
        ..Filter::default()
    };
    (filter, days)
}

/// A figure as other modules read it, each number so many times as large.
fn offered(figure: Option<Figure>, times: f64) -> ever_pinler_visibility_api::Figure {
    let Some(figure) = figure else {
        return ever_pinler_visibility_api::Figure::NONE;
    };
    ever_pinler_visibility_api::Figure {
        value: Some(figure.value * times),
        low: Some(figure.low * times),
        high: Some(figure.high * times),
        answers: count(figure.answers),
        pairs: u64::try_from(figure.pairs).unwrap_or(u64::MAX),
    }
}

fn count(number: i64) -> u64 {
    u64::try_from(number).unwrap_or_default()
}

/// The figures of the brand from the daily counts, so they stay when the answers are removed.
async fn headline(txn: &TenantTxn, project: Uuid, asked: FigureFilter) -> Result<Figures, DbErr> {
    let (filter, days) = filter_of(asked);
    let counts = period(txn, project, &filter, days).await?;
    let brand = Tracked::read(txn, project).await?.brand;
    let of = |figure: &dyn Fn(Uuid) -> Option<Figure>, times| {
        offered(brand.first().copied().and_then(figure), times)
    };
    Ok(Figures {
        visibility: of(&|brand| visibility(&counts, brand), 100.0),
        share_of_voice: of(
            &|brand| Some(shares(&counts, Voice::Named).remove(&brand)?.figure),
            100.0,
        ),
        position: of(&|brand| position(&counts, brand), 1.0),
        tone: of(&|brand| tone(&counts, brand), 1.0),
        planned: count(counts.values().map(|pair| pair.planned).sum()),
        answered: count(counts.values().map(|pair| pair.answered).sum()),
    })
}

/// The pages cited in the latest answers that name competitors and not the brand: each once for a prompt, from its
/// newest answer.
pub(crate) async fn citing(
    txn: &TenantTxn,
    project: Uuid,
    competitor: Option<Uuid>,
    filter: &Filter,
    days: Days,
) -> Result<Vec<CitingPage>, DbErr> {
    let tracked = Tracked::read(txn, project).await?;
    let wanted: Vec<Uuid> = match competitor {
        Some(one) if !tracked.competitors.contains(&one) => return Ok(Vec::new()),
        Some(one) => vec![one],
        None => tracked.competitors.clone(),
    };
    let answers =
        answers_beside(txn, project, &tracked.brand, &wanted, filter, days, ANSWERS).await?;
    let ids: Vec<Uuid> = answers.iter().map(|one| one.id).collect();
    let mut named: HashMap<Uuid, Vec<Naming>> = HashMap::new();
    for one in named_in(txn, &ids, &tracked.competitors).await? {
        named.entry(one.answer_id).or_default().push(one);
    }
    let mut links: HashMap<Uuid, Vec<Link>> = HashMap::new();
    for one in links_of(txn, &ids).await? {
        links.entry(one.answer_id).or_default().push(one);
    }
    let texts = texts_of(txn, answers.iter().map(|one| one.prompt_id)).await?;
    let mut seen: HashSet<(String, Uuid)> = HashSet::new();
    let mut pages = Vec::new();
    for answer in answers {
        let naming = named.remove(&answer.id).unwrap_or_default();
        let passage = naming.iter().find_map(|one| one.passage.clone());
        for link in links.remove(&answer.id).unwrap_or_default() {
            if !seen.insert((link.page_key, answer.prompt_id)) {
                continue;
            }
            pages.push(CitingPage {
                url: link.url,
                domain: link.domain,
                prompt_id: answer.prompt_id,
                prompt: texts.get(&answer.prompt_id).cloned().unwrap_or_default(),
                answer_id: answer.id,
                passage: passage.clone().unwrap_or_default(),
                competitors: naming.iter().map(|one| one.company_id).collect(),
                cited_at: answer.received_at,
            });
        }
    }
    pages.truncate(PAGES);
    Ok(pages)
}

/// The brand's cited pages, then those of competitors cited for one of the same prompts, the most cited first.
async fn cited(txn: &TenantTxn, project: Uuid, days: Days) -> Result<Vec<CitedPage>, DbErr> {
    let tracked = Tracked::read(txn, project).await?;
    let marks = owners(txn, project).await?;
    let domains: Vec<String> = marks.keys().cloned().collect();
    let mut pages: BTreeMap<String, CitedPage> = BTreeMap::new();
    for one in cited_for(txn, project, &domains, days).await? {
        let company = said_of(&marks, &one.domain).copied();
        let Some(owner) = company.and_then(|company| tracked.owner(company)) else {
            continue;
        };
        let page = pages.entry(one.page_key).or_insert_with(|| CitedPage {
            url: one.url,
            owner,
            citations: 0,
            prompts: Vec::new(),
        });
        page.citations += count(one.answers);
        page.prompts.push(one.prompt_id);
    }
    let (own, theirs): (Vec<CitedPage>, Vec<CitedPage>) = pages
        .into_values()
        .partition(|page| page.owner == PageOwner::Brand);
    let same: BTreeSet<Uuid> = own.iter().flat_map(|page| page.prompts.clone()).collect();
    let beside = theirs
        .into_iter()
        .filter(|page| page.prompts.iter().any(|prompt| same.contains(prompt)));
    let mut pages: Vec<CitedPage> = own.into_iter().chain(beside).collect();
    pages.sort_by(|one, other| {
        let after = |page: &CitedPage| page.owner != PageOwner::Brand;
        (after(one), other.citations, &one.url).cmp(&(after(other), one.citations, &other.url))
    });
    pages.truncate(PAGES);
    Ok(pages)
}

async fn asked_of(txn: &TenantTxn, project: Uuid) -> Result<Vec<VisibilityPrompt>, DbErr> {
    let mut tags = tags_of(txn, project).await?;
    let prompts = prompts_of(txn, project).await?.into_iter();
    Ok(prompts
        .map(|one| VisibilityPrompt {
            tags: tags.remove(&one.id).unwrap_or_default(),
            id: one.id,
            text: one.text,
            language: one.language,
            country: Some(one.country).filter(|country| !country.is_empty()),
            branded: one.branded,
            enabled: one.enabled,
        })
        .collect())
}
