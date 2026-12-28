// SPDX-License-Identifier: Apache-2.0
//! What every implementation of `site-data.figures@1` holds to. The fake and the module run the same suite:
//!
//! ```ignore
//! #[tokio::test]
//! async fn the_figures_keep_the_rules_of_the_contract() {
//!     conformance::service(&ModuleBench::new().await).await;
//! }
//! ```

use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::contract::Call;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::problem::Problem;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{TEST_NOW, call_in, two_workspaces};
use time::{Date, Duration};

use crate::figures::{
    DayRange, IndexStanding, MOST_PROJECTS, PageClicksAsked, PagesAsked, ProjectSearch,
    SearchFilter, SearchGroup, SearchMeasures, SearchRowsAsked, SearchSpansAsked, SiteDataFigures,
    SummaryAsked, VisitGroup, VisitRowsAsked, WRONG_LIMIT, WRONG_PAGES, WRONG_RANGE, WRONG_SPANS,
    project_not_found,
};

/// No source named.
const NO_SOURCE: [String; 0] = [];

/// What the bench seeded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seeded {
    /// The project.
    pub project: ProjectId,
    /// The address of the project's site, ending with `/`.
    pub site: String,
    /// A page of the site with clicks and visits in the 28 days before [`TEST_NOW`], beside at least one other page
    /// with clicks; its last check found it in the index.
    pub page: String,
    /// A day before [`TEST_NOW`] of which no source read the search rows. The day before it was read.
    pub not_read: Date,
}

/// What the suite needs of the service it tests.
#[async_trait]
pub trait Bench: Send + Sync {
    /// The service under test.
    fn service(&self) -> Arc<dyn SiteDataFigures>;

    /// A project of this workspace as [`Seeded`] says. The service answers as on the day of [`TEST_NOW`].
    async fn seed(&self, workspace: &Workspace) -> Seeded;
}

/// Runs the whole suite.
pub async fn service(bench: &dyn Bench) {
    let [acme, birch] = two_workspaces();
    let seeded = bench.seed(&acme).await;
    let service = bench.service();
    let call = call_in(&acme);
    search_rows_are_sorted_limited_and_summed(&*service, &call, &seeded).await;
    visits_are_sorted_and_summed(&*service, &call, &seeded).await;
    index_states_answer_each_page_and_a_check_waits(&*service, &call, &seeded).await;
    page_clicks_stay_under_their_address(&*service, &call, &seeded).await;
    the_summary_compares_with_the_days_before(&*service, &call, &seeded).await;
    spans_sum_what_the_rows_sum(&*service, &call, &seeded).await;
    another_workspace_finds_nothing(&*service, &call_in(&birch), seeded.project).await;
    wrong_questions_are_refused(&*service, &call, seeded.project).await;
}

fn search_asked(seeded: &Seeded, group: SearchGroup, limit: u32) -> SearchRowsAsked {
    SearchRowsAsked {
        project: seeded.project,
        range: None,
        filter: SearchFilter::default(),
        group,
        limit,
    }
}

/// The 28 days before the day of [`TEST_NOW`], or a later end that is still before it.
fn is_usual_range(range: DayRange) -> bool {
    range.days() == 28 && range.to < TEST_NOW.date()
}

async fn search_rows_are_sorted_limited_and_summed(
    service: &dyn SiteDataFigures,
    call: &Call,
    seeded: &Seeded,
) {
    let one = service.search_rows(call, search_asked(seeded, SearchGroup::Page, 1));
    let one = one.await.expect("an answer").expect("rows");
    assert!(is_usual_range(one.range), "{:?}", one.range);
    assert_eq!(one.rows.len(), 1, "the limit holds");
    assert!(one.total_rows >= 2, "the groups past the limit are counted");
    assert_ne!(one.sources, NO_SOURCE, "the source of the rows is named");
    let all = service.search_rows(call, search_asked(seeded, SearchGroup::Page, 1_000));
    let all = all.await.expect("an answer").expect("rows");
    assert_eq!(all.rows.first(), one.rows.first(), "the same first row");
    assert_eq!(
        all.totals.problems(),
        Vec::<&str>::new(),
        "{:?}",
        all.totals
    );
    let clicks: Vec<i64> = all.rows.iter().map(|row| row.measures.clicks).collect();
    assert!(clicks.is_sorted_by(|one, other| one >= other), "{clicks:?}");
    assert!(clicks.iter().sum::<i64>() <= all.totals.clicks);
    for row in &all.rows {
        assert_eq!(row.measures.problems(), Vec::<&str>::new(), "{row:?}");
        assert!(row.key.starts_with(&seeded.site), "{}", row.key);
    }
    assert!(all.rows.iter().any(|row| row.key == seeded.page));
    let mut only = search_asked(seeded, SearchGroup::Page, 1_000);
    only.filter.page = Some(seeded.page.clone());
    let only = service.search_rows(call, only).await.expect("an answer");
    let keys: Vec<String> = only
        .expect("rows")
        .rows
        .into_iter()
        .map(|row| row.key)
        .collect();
    assert!(
        keys.iter().all(|key| key.starts_with(&seeded.page)),
        "{keys:?}"
    );
}

async fn visits_are_sorted_and_summed(service: &dyn SiteDataFigures, call: &Call, seeded: &Seeded) {
    let asked = VisitRowsAsked {
        project: seeded.project,
        range: None,
        page: None,
        channel: None,
        group: VisitGroup::Channel,
        limit: 1_000,
    };
    let visits = service.visit_rows(call, asked).await.expect("an answer");
    let visits = visits.expect("visits");
    assert!(is_usual_range(visits.range), "{:?}", visits.range);
    assert_ne!(
        visits.sources, NO_SOURCE,
        "the source of the visits is named"
    );
    let sessions: Vec<i64> = visits
        .rows
        .iter()
        .map(|row| row.measures.sessions.unwrap_or_default())
        .collect();
    assert!(
        sessions.is_sorted_by(|one, other| one >= other),
        "{sessions:?}"
    );
    let total = visits.totals.sessions.unwrap_or_default();
    assert!(total > 0, "{visits:?}");
    assert_eq!(
        sessions.iter().sum::<i64>(),
        total,
        "each visit has one channel"
    );
    assert_eq!(
        visits.total_rows,
        u64::try_from(sessions.len()).unwrap_or(0)
    );
}

async fn index_states_answer_each_page_and_a_check_waits(
    service: &dyn SiteDataFigures,
    call: &Call,
    seeded: &Seeded,
) {
    let unchecked = format!("{}never-checked", seeded.site);
    let pages = |pages: &[&String]| PagesAsked {
        project: seeded.project,
        pages: pages.iter().map(|page| (*page).clone()).collect(),
    };
    let asked = pages(&[&seeded.page, &unchecked, &seeded.page]);
    let known = service.index_states(call, asked).await.expect("an answer");
    let known = known.expect("states");
    let answered: Vec<(&str, IndexStanding, bool)> = known
        .iter()
        .map(|state| (state.page.as_str(), state.standing, state.waits))
        .collect();
    let expected = [
        (seeded.page.as_str(), IndexStanding::Indexed, false),
        (unchecked.as_str(), IndexStanding::NotChecked, false),
    ];
    assert_eq!(answered, expected, "each page once, in the order asked");
    assert!(known[0].checked_at.is_some(), "{:?}", known[0]);
    for _ in 0..2 {
        let queued = service.inspect(call, pages(&[&unchecked])).await;
        let queued = queued.expect("an answer").expect("states");
        let waiting: Vec<(&str, IndexStanding, bool)> = queued
            .iter()
            .map(|state| (state.page.as_str(), state.standing, state.waits))
            .collect();
        assert_eq!(
            waiting,
            [(unchecked.as_str(), IndexStanding::NotChecked, true)]
        );
    }
    let after = service.index_states(call, pages(&[&unchecked])).await;
    let after = after.expect("an answer").expect("states");
    assert!(after.iter().all(|state| state.waits), "{after:?}");
}

async fn page_clicks_stay_under_their_address(
    service: &dyn SiteDataFigures,
    call: &Call,
    seeded: &Seeded,
) {
    let asked = PageClicksAsked {
        project: seeded.project,
        range: None,
        prefix: seeded.site.clone(),
    };
    let found = service.page_clicks(call, asked).await.expect("an answer");
    let found = found.expect("pages");
    assert!(is_usual_range(found.range), "{:?}", found.range);
    let clicks: Vec<i64> = found.pages.iter().map(|page| page.clicks).collect();
    assert!(clicks.is_sorted_by(|one, other| one >= other), "{clicks:?}");
    assert!(found.pages.len() >= 2, "{found:?}");
    for page in &found.pages {
        assert!(page.page.starts_with(&seeded.site), "{page:?}");
        assert!(page.clicks <= page.impressions, "{page:?}");
    }
    assert!(found.pages.iter().any(|page| page.page == seeded.page));
}

async fn the_summary_compares_with_the_days_before(
    service: &dyn SiteDataFigures,
    call: &Call,
    seeded: &Seeded,
) {
    let asked = SummaryAsked {
        project: seeded.project,
        range: None,
    };
    let summary = service.summary(call, asked).await.expect("an answer");
    let summary = summary.expect("a summary");
    assert!(is_usual_range(summary.range), "{:?}", summary.range);
    assert_eq!(summary.before.days(), summary.range.days());
    assert_eq!(summary.before.to + Duration::days(1), summary.range.from);
    let [now, _] = summary.search.expect("search measures");
    assert!(now.clicks > 0, "{now:?}");
    for measures in summary.search.iter().flatten() {
        assert_eq!(measures.problems(), Vec::<&str>::new(), "{measures:?}");
    }
    let [visits, _] = summary.visits.expect("visits");
    assert!(visits.sessions.unwrap_or_default() > 0, "{visits:?}");
}

fn spans_of(projects: Vec<ProjectId>, spans: Vec<DayRange>) -> SearchSpansAsked {
    SearchSpansAsked { projects, spans }
}

async fn spans_sum_what_the_rows_sum(service: &dyn SiteDataFigures, call: &Call, seeded: &Seeded) {
    let summary = SummaryAsked {
        project: seeded.project,
        range: None,
    };
    let summary = service.summary(call, summary).await.expect("an answer");
    let summary = summary.expect("a summary");
    let [now, before] = summary.search.expect("search measures");
    let nobody = ProjectId(uuid::Uuid::nil());
    let projects = vec![nobody, seeded.project, seeded.project];
    let two = spans_of(projects, vec![summary.before, summary.range]);
    let two = service.search_spans(call, two).await.expect("an answer");
    let expected = ProjectSearch {
        project: seeded.project,
        spans: vec![Some(before), Some(now)],
    };
    assert_eq!(
        two.expect("spans"),
        [expected],
        "each project of the workspace once, with the sums of the summary"
    );
    let mut days = vec![summary.range.from];
    while let Some(next) = days.last().and_then(|day| day.next_day())
        && next <= summary.range.to
    {
        days.push(next);
    }
    let day_spans = days.iter().map(|day| DayRange::new(*day, *day));
    let by_day = spans_of(vec![seeded.project], day_spans.collect());
    let by_day = service.search_spans(call, by_day).await.expect("an answer");
    let by_day = by_day.expect("spans").remove(0).spans;
    assert_eq!(by_day.len(), days.len(), "one for each day");
    let clicks: i64 = by_day.iter().flatten().map(|one| one.clicks).sum();
    assert_eq!(clicks, now.clicks, "the days add up to the range");
    for measures in by_day.iter().flatten() {
        assert_eq!(measures.problems(), Vec::<&str>::new(), "{measures:?}");
    }
    let around = [seeded.not_read - Duration::days(1), seeded.not_read];
    let around = around.map(|day| DayRange::new(day, day));
    let asked = spans_of(vec![seeded.project], around.to_vec());
    let found = service.search_spans(call, asked).await.expect("an answer");
    let read: Vec<Option<SearchMeasures>> = found.expect("spans").remove(0).spans;
    assert_eq!(read[1], None, "a day nobody read is not 0");
    assert!(read[0].is_some(), "a day that was read has its measures");
}

async fn another_workspace_finds_nothing(
    service: &dyn SiteDataFigures,
    call: &Call,
    project: ProjectId,
) {
    let seeded = Seeded {
        project,
        site: "https://example.com/".to_owned(),
        page: "https://example.com/".to_owned(),
        not_read: TEST_NOW.date(),
    };
    let search = service.search_rows(call, search_asked(&seeded, SearchGroup::Query, 10));
    let visits = VisitRowsAsked {
        project,
        range: None,
        page: None,
        channel: None,
        group: VisitGroup::Page,
        limit: 10,
    };
    let pages = PagesAsked {
        project,
        pages: vec![seeded.page.clone()],
    };
    let clicks = PageClicksAsked {
        project,
        range: None,
        prefix: seeded.site.clone(),
    };
    let summary = SummaryAsked {
        project,
        range: None,
    };
    let missing = Err(project_not_found());
    assert_eq!(search.await.expect("an answer").map(|_| ()), missing);
    let visits = service.visit_rows(call, visits).await.expect("an answer");
    assert_eq!(visits.map(|_| ()), missing);
    let known = service.index_states(call, pages.clone()).await;
    assert_eq!(known.expect("an answer").map(|_| ()), missing);
    let queued = service.inspect(call, pages).await.expect("an answer");
    assert_eq!(queued.map(|_| ()), missing);
    let clicks = service.page_clicks(call, clicks).await.expect("an answer");
    assert_eq!(clicks.map(|_| ()), missing);
    let summary = service.summary(call, summary).await.expect("an answer");
    assert_eq!(summary.map(|_| ()), missing);
    let yesterday = TEST_NOW.date() - Duration::days(1);
    let month = DayRange::new(yesterday - Duration::days(27), yesterday);
    let spans = service.search_spans(call, spans_of(vec![project], vec![month]));
    let spans = spans.await.expect("an answer").expect("spans");
    assert_eq!(spans, Vec::new(), "another workspace's project is left out");
}

async fn wrong_questions_are_refused(
    service: &dyn SiteDataFigures,
    call: &Call,
    project: ProjectId,
) {
    let today = TEST_NOW.date();
    let backwards = DayRange::new(today, today - Duration::days(1));
    let seeded = Seeded {
        project,
        site: String::new(),
        page: String::new(),
        not_read: today,
    };
    let mut asked = search_asked(&seeded, SearchGroup::Query, 10);
    asked.range = Some(backwards);
    let refused = service.search_rows(call, asked).await.expect("an answer");
    assert_eq!(refused.map(|_| ()), Err(Problem::bad_request(WRONG_RANGE)));
    let none = search_asked(&seeded, SearchGroup::Query, 0);
    let refused = service.search_rows(call, none).await.expect("an answer");
    assert_eq!(refused.map(|_| ()), Err(Problem::bad_request(WRONG_LIMIT)));
    let no_pages = PagesAsked {
        project,
        pages: Vec::new(),
    };
    let refused = service.inspect(call, no_pages).await.expect("an answer");
    assert_eq!(refused.map(|_| ()), Err(Problem::bad_request(WRONG_PAGES)));
    let day = DayRange::new(today, today);
    let many = spans_of(vec![project; MOST_PROJECTS + 1], vec![day]);
    for wrong in [many, spans_of(vec![project], vec![backwards])] {
        let refused = service.search_spans(call, wrong).await.expect("an answer");
        assert_eq!(refused, Err(Problem::bad_request(WRONG_SPANS)));
    }
}
