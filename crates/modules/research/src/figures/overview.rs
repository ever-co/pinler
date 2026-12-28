// SPDX-License-Identifier: Apache-2.0
//! The overview of a project over some days. It counts the rows of its runs; texts are sorted here by their bytes, so
//! the order never depends on the language of a database.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};

use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::sea_query::{Expr, ExprTrait as _, Query};
use sea_orm::{
    ColumnTrait, EntityTrait, QueryFilter as _, QueryOrder as _, QuerySelect as _, Select,
};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use super::view::{
    ActionCounts, CoverageView, DashboardView, RankView, RunCounts, SiteAuthorityView, SourceView,
};
use crate::tables::run::{self, Status};
use crate::tables::{action, answer, answer_source, authority_reading, rank_point};

/// How many keywords an overview names.
const KEYWORDS: usize = 100;
/// How many cited hosts an overview names.
const HOSTS: usize = 50;

/// The days up to now an overview looks at.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Window {
    pub(crate) days: i32,
    pub(crate) since: OffsetDateTime,
    pub(crate) until: OffsetDateTime,
}

impl Window {
    pub(crate) fn of(days: i32, until: OffsetDateTime) -> Self {
        let since = until - Duration::days(days.into());
        Self { days, since, until }
    }
}

/// The figures of a project whose site has this domain. The rows of its runs are there, as
/// [`catch_up`](super::catch_up) makes them.
pub(crate) async fn read(
    txn: &TenantTxn,
    project: Uuid,
    domain: &str,
    window: Window,
) -> Result<DashboardView, DbErr> {
    Ok(DashboardView {
        days: window.days,
        since: window.since,
        run_counts: runs(txn, project, window).await?,
        organic_ranks: ranks(txn, project, window).await?,
        answer_coverage: coverage(txn, project, window).await?,
        citation_sources: sources(txn, project, window).await?,
        recommendation_counts: actions(txn, project).await?,
        authority: authority(txn, project, domain).await?,
    })
}

async fn runs(txn: &TenantTxn, project: Uuid, window: Window) -> Result<RunCounts, DbErr> {
    use run::Column as R;
    let rows: Vec<(Status, i64)> = run::Entity::find()
        .select_only()
        .column(R::Status)
        .column_as(R::Id.count(), "count")
        .filter(R::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(R::ProjectId.eq(project))
        .filter(R::CreatedAt.gte(window.since))
        .group_by(R::Status)
        .into_tuple()
        .all(txn.conn())
        .await?;
    let mut counts = RunCounts::default();
    for (status, count) in rows {
        match status {
            Status::Queued => counts.queued = count,
            Status::Running => counts.running = count,
            Status::Completed => counts.completed = count,
            Status::Failed => counts.failed = count,
        }
    }
    Ok(counts)
}

async fn actions(txn: &TenantTxn, project: Uuid) -> Result<ActionCounts, DbErr> {
    use action::Column as A;
    let rows: Vec<(String, i64)> = action::Entity::find()
        .select_only()
        .column(A::Status)
        .column_as(A::Id.count(), "count")
        .filter(A::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(A::ProjectId.eq(project))
        .group_by(A::Status)
        .into_tuple()
        .all(txn.conn())
        .await?;
    let mut counts = ActionCounts::default();
    for (status, count) in rows {
        match status.as_str() {
            "in_progress" => counts.in_progress = count,
            "implemented" => counts.implemented = count,
            "verified" => counts.verified = count,
            "dismissed" => counts.dismissed = count,
            _ => counts.open += count,
        }
    }
    Ok(counts)
}

/// Keeps the first reading of each capture: no run before it, by its start and then its id, read the same one. That
/// comes before any window, so a capture read again later does not move into a later window.
pub(crate) fn first_readings<E, C>(
    txn: &TenantTxn,
    table: E,
    project: Uuid,
    columns: [C; 5],
) -> Select<E>
where
    E: EntityTrait<Column = C>,
    C: ColumnTrait + Copy,
{
    first_readings_of(txn, table, &[project], columns)
}

/// The same for several projects. A capture belongs to its project, so the same one in two projects counts in each.
pub(crate) fn first_readings_of<E, C>(
    txn: &TenantTxn,
    table: E,
    projects: &[Uuid],
    columns: [C; 5],
) -> Select<E>
where
    E: EntityTrait<Column = C>,
    C: ColumnTrait + Copy,
{
    let [of_workspace, of_project, capture, started, run] = columns;
    let workspace = txn.scope().workspace().uuid();
    let before = |column: C| Expr::col(("earlier", column));
    let own = |column: C| Expr::col(column.as_column_ref());
    let order = Expr::tuple([before(started), before(run)]);
    let earlier = Query::select()
        .expr(Expr::val(1))
        .from_as(table, "earlier")
        .and_where(before(of_workspace).eq(workspace))
        .and_where(before(of_project).eq(own(of_project)))
        .and_where(before(capture).eq(own(capture)))
        .and_where(order.lt(Expr::tuple([own(started), own(run)])))
        .to_owned();
    E::find()
        .filter(of_workspace.eq(workspace))
        .filter(of_project.is_in(projects.iter().copied()))
        .filter(Expr::not_exists(earlier))
}

/// The answers of a project, each capture once.
pub(crate) fn first_answers(txn: &TenantTxn, project: Uuid) -> Select<answer::Entity> {
    use answer::Column as A;
    let columns = [
        A::WorkspaceId,
        A::ProjectId,
        A::CaptureKey,
        A::RunCreatedAt,
        A::RunId,
    ];
    first_readings(txn, answer::Entity, project, columns)
}

/// The answers of the window, each capture once.
fn answers(txn: &TenantTxn, project: Uuid, window: Window) -> Select<answer::Entity> {
    let measured = answer::Column::MeasuredAt.between(window.since, window.until);
    first_answers(txn, project).filter(measured)
}

/// Answers that agree in everything a coverage counts, and how many there are.
type Alike = (
    String,
    Option<String>,
    Option<String>,
    bool,
    Option<bool>,
    Option<bool>,
    i64,
);

async fn coverage(
    txn: &TenantTxn,
    project: Uuid,
    window: Window,
) -> Result<Vec<CoverageView>, DbErr> {
    use answer::Column as A;
    let alike = [
        A::ProviderId,
        A::Engine,
        A::Method,
        A::Returned,
        A::Mentioned,
        A::Cited,
    ];
    let mut asked = answers(txn, project, window).select_only();
    for column in alike {
        asked = asked.column(column).group_by(column);
    }
    let asked = asked.column_as(A::Id.count(), "count");
    let rows: Vec<Alike> = asked.into_tuple().all(txn.conn()).await?;
    // What a supplier did not state comes last.
    let last = |text: &Option<String>| (text.is_none(), text.clone());
    let mut groups = BTreeMap::new();
    for (provider_id, engine, method, returned, mentioned, cited, count) in rows {
        let key = (provider_id.clone(), last(&engine), last(&method));
        let group = groups.entry(key).or_insert(CoverageView {
            provider_id,
            engine,
            method,
            samples: 0,
            no_answer: 0,
            mention_known: 0,
            mentioned: 0,
            citation_known: 0,
            cited: 0,
        });
        let when = |holds: bool| if holds { count } else { 0 };
        group.samples += when(returned);
        group.no_answer += when(!returned);
        group.mention_known += when(mentioned.is_some());
        group.mentioned += when(mentioned == Some(true));
        group.citation_known += when(cited.is_some());
        group.cited += when(cited == Some(true));
    }
    Ok(groups.into_values().collect())
}

async fn sources(txn: &TenantTxn, project: Uuid, window: Window) -> Result<Vec<SourceView>, DbErr> {
    use answer_source::Column as S;
    let counted = answers(txn, project, window).select_only();
    let counted = counted.column(answer::Column::Id);
    let mut rows: Vec<(String, i64)> = answer_source::Entity::find()
        .select_only()
        .column(S::Host)
        .column_as(S::Id.count(), "count")
        .filter(S::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(S::AnswerId.in_subquery(sea_orm::QueryTrait::into_query(counted)))
        .group_by(S::Host)
        .into_tuple()
        .all(txn.conn())
        .await?;
    rows.sort_unstable_by(|(host, count), (other, more)| more.cmp(count).then(host.cmp(other)));
    rows.truncate(HOSTS);
    let rows = rows.into_iter();
    Ok(rows
        .map(|(host, citations)| SourceView { host, citations })
        .collect())
}

/// A keyword of one supplier and series: how often it was measured and ranked, and its best position.
type Measured = (String, String, String, i64, i64, Option<i32>);

async fn ranks(txn: &TenantTxn, project: Uuid, window: Window) -> Result<Vec<RankView>, DbErr> {
    use rank_point::Column as P;
    let columns = [
        P::WorkspaceId,
        P::ProjectId,
        P::CaptureKey,
        P::RunCreatedAt,
        P::RunId,
    ];
    let points = first_readings(txn, rank_point::Entity, project, columns)
        .filter(P::MeasuredAt.between(window.since, window.until));
    let keyword = [P::ProviderId, P::Series, P::Keyword];
    let mut counted = points.clone().select_only();
    let mut newest = points.distinct_on(keyword.map(|column| column.as_column_ref()));
    for column in keyword {
        counted = counted.column(column).group_by(column);
        newest = newest.order_by_asc(column);
    }
    let counted: Vec<Measured> = counted
        .column_as(P::Id.count(), "samples")
        .column_as(P::Rank.count(), "ranked")
        .column_as(P::Rank.min(), "best")
        .into_tuple()
        .all(txn.conn())
        .await?;
    let counted = counted.into_iter();
    let mut counts: HashMap<_, _> = counted
        .map(|(provider, series, keyword, samples, ranked, best)| {
            ((provider, series, keyword), (samples, ranked, best))
        })
        .collect();
    let mut newest = newest
        .order_by_desc(P::MeasuredAt)
        .order_by_desc(P::RunCreatedAt)
        .order_by_desc(P::RunId)
        .order_by_asc(P::Position)
        .all(txn.conn())
        .await?;
    newest.sort_by_cached_key(|point| {
        let names = (point.series.clone(), point.keyword.clone());
        (Reverse(point.measured_at), names, point.provider_id.clone())
    });
    newest.truncate(KEYWORDS);
    let views = newest.into_iter().filter_map(|point| {
        let key = (
            point.provider_id.clone(),
            point.series.clone(),
            point.keyword.clone(),
        );
        let (samples, ranked_samples, best_position) = counts.remove(&key)?;
        let (provider_id, series, keyword) = key;
        Some(RankView {
            provider_id,
            series,
            keyword,
            samples,
            ranked_samples,
            best_position,
            latest_position: point.rank,
            latest_evidence: point.into(),
        })
    });
    Ok(views.collect())
}

/// The newest reading of the project's own site and the one before it from the same supplier.
async fn authority(
    txn: &TenantTxn,
    project: Uuid,
    domain: &str,
) -> Result<Option<SiteAuthorityView>, DbErr> {
    use authority_reading::Column as R;
    let Some(site) = super::authority::site_of(domain) else {
        return Ok(None);
    };
    let newest_first = authority_reading::Entity::find()
        .filter(R::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(R::ProjectId.eq(project))
        .filter(R::Site.eq(site))
        .order_by_desc(R::MeasuredAt)
        .order_by_desc(R::RunId);
    let Some(latest) = newest_first.clone().one(txn.conn()).await? else {
        return Ok(None);
    };
    let previous = newest_first
        .filter(R::ProviderId.eq(latest.provider_id.as_str()))
        .filter(R::Id.ne(latest.id))
        .one(txn.conn())
        .await?;
    Ok(Some(SiteAuthorityView::of(latest, previous)))
}
