// SPDX-License-Identifier: Apache-2.0
//! The pages answers to questions cited. Only answers whose links say something of the question count, each capture
//! once. Texts are sorted here by their bytes, so the order never depends on the language of a database.

use std::cmp::Reverse;
use std::collections::{BTreeSet, HashMap};

use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_research_data_api::{
    Bucket, CitedPage, CitedPageAsked, CitedPages, CitedPagesAsked, PageOwner, QUESTIONS_PER_PAGE,
    RunId,
};
use sea_orm::sea_query::{Expr, ExprTrait as _, SelectStatement};
use sea_orm::{
    ColumnTrait as _, EntityTrait as _, JoinType, QueryFilter as _, QuerySelect as _,
    QueryTrait as _, RelationDef,
};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use super::questions::{first_questions, place};
use crate::figures::questions::name_of;
use crate::tables::{answer, citation};

/// What a supplier says of a link to a page of the project.
const OWN: &str = "project";
/// What a supplier says of a link to a page of a competitor.
const COMPETING: &str = "competing";

/// The answers whose links count, of runs since a moment or of all.
fn citing(txn: &TenantTxn, project: Uuid, since: Option<OffsetDateTime>) -> SelectStatement {
    use answer::Column as A;
    let mut answers =
        first_questions(txn, project).filter(A::Bucket.is_in(Bucket::CITING.map(name_of)));
    if let Some(since) = since {
        answers = answers.filter(A::RunCreatedAt.gte(since));
    }
    answers.select_only().column(A::Id).into_query()
}

fn answer_of_citation() -> RelationDef {
    citation::Entity::belongs_to(answer::Entity)
        .from((citation::Column::WorkspaceId, citation::Column::AnswerId))
        .to((answer::Column::WorkspaceId, answer::Column::Id))
        .into()
}

/// A page with what the list is ordered and filtered by.
type Counted = (
    String,
    String,
    String,
    i64,
    i64,
    OffsetDateTime,
    Option<i32>,
    Option<i32>,
);

/// A page of the list, before its questions and titles are read.
struct Listed {
    key: String,
    url: String,
    site: String,
    citations: i64,
    questions: i64,
    last_cited_at: OffsetDateTime,
    owner: PageOwner,
    /// The first of the saved competitors the site belongs to.
    saved: Option<String>,
}

impl Listed {
    fn of(counted: Counted, saved: &[String]) -> Self {
        let (key, url, site, citations, questions, last_cited_at, own, competing) = counted;
        let below = |one: &&String| site == **one || site.ends_with(&format!(".{one}"));
        let saved = saved.iter().find(below).cloned();
        let owner = match (own, competing) {
            (Some(1), _) => PageOwner::Project,
            (_, Some(1)) => PageOwner::Competitor,
            _ if saved.is_some() => PageOwner::Competitor,
            _ => PageOwner::Other,
        };
        Self {
            key,
            url,
            site,
            citations,
            questions,
            last_cited_at,
            owner,
            saved,
        }
    }
}

/// The one page with this id, whenever it was cited.
pub(super) async fn one(
    txn: &TenantTxn,
    asked: &CitedPagesAsked,
    id: &str,
) -> Result<CitedPages, DbErr> {
    let answers = citing(txn, asked.project.0, None);
    let counted = counted(txn, answers.clone(), Some(id)).await?.into_iter();
    let found = counted.map(|page| Listed::of(page, &asked.competitor_sites));
    let pages = views(txn, answers, found.collect()).await?;
    Ok(CitedPages {
        total: pages.len() as u64,
        pages,
    })
}

/// One page of the list: by questions, citations and last time, all descending, then by address.
pub(super) async fn listed(
    txn: &TenantTxn,
    asked: &CitedPagesAsked,
    now: OffsetDateTime,
) -> Result<CitedPages, DbErr> {
    let since = now - Duration::days(i64::from(asked.days));
    let answers = citing(txn, asked.project.0, Some(since));
    let counted = counted(txn, answers.clone(), None).await?.into_iter();
    let every = counted.map(|page| Listed::of(page, &asked.competitor_sites));
    let mut every: Vec<Listed> = every
        .filter(|page| asked.owner.is_none_or(|owner| page.owner == owner))
        .collect();
    every.sort_by(|one, other| {
        let rank = |page: &Listed| Reverse((page.questions, page.citations, page.last_cited_at));
        let most = rank(one).cmp(&rank(other));
        most.then_with(|| one.url.cmp(&other.url))
    });
    let total = every.len() as u64;
    let skipped = usize::try_from(asked.offset).unwrap_or(usize::MAX);
    let taken = usize::try_from(asked.limit).unwrap_or(usize::MAX);
    let shown = every.into_iter().skip(skipped).take(taken).collect();
    let pages = views(txn, answers, shown).await?;
    Ok(CitedPages { total, pages })
}

/// These pages with their questions and titles.
async fn views(
    txn: &TenantTxn,
    answers: SelectStatement,
    shown: Vec<Listed>,
) -> Result<Vec<CitedPage>, DbErr> {
    let mut cited = links(txn, answers, &shown).await?;
    let pages = shown.into_iter().filter_map(|page| {
        let links = cited.remove(&page.key)?;
        view(page, &links)
    });
    Ok(pages.collect())
}

/// The pages these answers cite, or only one of them.
async fn counted(
    txn: &TenantTxn,
    answers: SelectStatement,
    only: Option<&str>,
) -> Result<Vec<Counted>, DbErr> {
    use answer::Column as A;
    use citation::Column as C;
    let says = |relationship: &str| {
        let is_said: Expr = Expr::case(C::Relationship.eq(relationship), 1)
            .finally(0)
            .into();
        is_said.max()
    };
    citation::Entity::find()
        .select_only()
        .join(JoinType::InnerJoin, answer_of_citation())
        .column(C::PageKey)
        .column_as(C::PageUrl.min(), "url")
        .column_as(C::Site.min(), "site")
        .column_as(C::Id.count(), "citations")
        .column_as(
            Expr::col((answer::Entity, A::Prompt)).count_distinct(),
            "questions",
        )
        .column_as(A::RunCreatedAt.max(), "last_cited_at")
        .column_as(says(OWN), "own")
        .column_as(says(COMPETING), "competing")
        .filter(C::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(C::AnswerId.in_subquery(answers))
        .apply_if(only, |found, id| found.filter(C::PageKey.eq(id)))
        .group_by(C::PageKey)
        .into_tuple()
        .all(txn.conn())
        .await
}

/// A link to a page, with the answer it stands in.
struct Link {
    citation: citation::Model,
    question: Option<String>,
    engine: Option<String>,
    cited_at: OffsetDateTime,
}

/// The links to some pages, by page, the newest first and then by their place among the findings.
async fn links(
    txn: &TenantTxn,
    answers: SelectStatement,
    pages: &[Listed],
) -> Result<HashMap<String, Vec<Link>>, DbErr> {
    use citation::Column as C;
    let keys = pages.iter().map(|page| page.key.as_str());
    let rows = citation::Entity::find()
        .filter(C::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(C::PageKey.is_in(keys))
        .filter(C::AnswerId.in_subquery(answers))
        .all(txn.conn())
        .await?;
    let ids: BTreeSet<Uuid> = rows.iter().map(|row| row.answer_id).collect();
    let answers = answer::Entity::find()
        .filter(answer::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(answer::Column::Id.is_in(ids))
        .all(txn.conn())
        .await?;
    let answers: HashMap<Uuid, answer::Model> = answers
        .into_iter()
        .map(|answer| (answer.id, answer))
        .collect();
    let mut links: HashMap<String, Vec<Link>> = HashMap::new();
    for citation in rows {
        let Some(answer) = answers.get(&citation.answer_id) else {
            continue;
        };
        links
            .entry(citation.page_key.clone())
            .or_default()
            .push(Link {
                question: answer.prompt.clone(),
                engine: answer.question_engine.clone(),
                cited_at: answer.run_created_at,
                citation,
            });
    }
    for links in links.values_mut() {
        links.sort_by_key(|link| {
            let citation = &link.citation;
            (
                Reverse(link.cited_at),
                citation.position,
                Reverse(citation.run_id),
            )
        });
    }
    Ok(links)
}

fn view(page: Listed, links: &[Link]) -> Option<CitedPage> {
    let newest = links.first()?;
    let (run, observation) = (newest.citation.run_id, newest.citation.position);
    let title = links.iter().find_map(|link| link.citation.title.clone());
    let questions: BTreeSet<&String> = links
        .iter()
        .filter_map(|link| link.question.as_ref())
        .collect();
    let engines: BTreeSet<&String> = links
        .iter()
        .filter_map(|link| link.engine.as_ref())
        .collect();
    let first_cited_at = links.iter().map(|link| link.cited_at).min();
    let rivals = links.iter().filter_map(|link| {
        let is_rival = link.citation.relationship.as_deref() == Some(COMPETING);
        link.citation.matched_domain.as_ref().filter(|_| is_rival)
    });
    let competitor = rivals.min().cloned().or(page.saved);
    Some(CitedPage {
        page_id: page.key,
        url: page.url,
        site: page.site,
        title,
        citations: u64::try_from(page.citations).unwrap_or_default(),
        question_count: u64::try_from(page.questions).unwrap_or_default(),
        questions: questions
            .into_iter()
            .take(QUESTIONS_PER_PAGE)
            .cloned()
            .collect(),
        engines: engines.into_iter().cloned().collect(),
        competitor: competitor.filter(|_| page.owner == PageOwner::Competitor),
        owner: page.owner,
        first_cited_at: first_cited_at.unwrap_or(page.last_cited_at),
        last_cited_at: page.last_cited_at,
        run: RunId(run),
        observation: place(observation),
    })
}

/// The address behind the id of a page, cited at any time.
pub(super) async fn address(
    txn: &TenantTxn,
    asked: &CitedPageAsked,
) -> Result<Option<String>, DbErr> {
    use citation::Column as C;
    citation::Entity::find()
        .select_only()
        .column(C::PageUrl)
        .filter(C::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(C::ProjectId.eq(asked.project.0))
        .filter(C::PageKey.eq(asked.page_id.as_str()))
        .filter(C::AnswerId.in_subquery(citing(txn, asked.project.0, None)))
        .limit(1)
        .into_tuple()
        .one(txn.conn())
        .await
}
