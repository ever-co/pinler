// SPDX-License-Identifier: Apache-2.0
//! What every implementation of `visibility.figures@1` holds to. The fake and the module run the same suite:
//!
//! ```ignore
//! #[tokio::test]
//! async fn the_figures_stay_in_their_workspace() {
//!     conformance::service(&ModuleBench::new().await).await;
//! }
//! ```

use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::problem::Problem;
use ever_pinler_projects_api::ProjectId;
#[cfg(doc)]
use ever_pinler_test_utils::TEST_NOW;
use ever_pinler_test_utils::{call_in, two_workspaces};
use time::macros::date;

use crate::{
    CitedPagesAsked, CitingPagesAsked, FigureFilter, Figures, FiguresAsked, PageOwner, Visibility,
    WRONG_PERIOD, project_not_found,
};

/// What the suite needs of the service it tests.
#[async_trait]
pub trait Bench: Send + Sync {
    /// The service under test.
    fn service(&self) -> Arc<dyn Visibility>;

    /// A project of this workspace with answers, at least one page cited beside a competitor, and one cited page, all in
    /// the thirty days before [`TEST_NOW`], and one prompt.
    async fn seed(&self, workspace: &Workspace) -> ProjectId;
}

/// The thirty days before [`TEST_NOW`].
fn last_month() -> FigureFilter {
    FigureFilter::days(date!(2026 - 02 - 01), date!(2026 - 03 - 02))
}

/// Runs the whole suite.
pub async fn service(bench: &dyn Bench) {
    let [acme, birch] = two_workspaces();
    let project = bench.seed(&acme).await;
    let service = bench.service();
    figures_keep_their_rules(&*service, &acme, project).await;
    pages_and_prompts_are_there(&*service, &acme, project).await;
    another_workspace_finds_nothing(&*service, &birch, project).await;
    a_wrong_period_is_refused(&*service, &acme, project).await;
}

/// What is wrong with the figures, for the message of a failure.
#[must_use]
pub fn figures_problems(figures: &Figures) -> Vec<String> {
    let mut problems = Vec::new();
    let named = [
        ("visibility", figures.visibility, 0.0, 100.0),
        ("share of voice", figures.share_of_voice, 0.0, 100.0),
        ("position", figures.position, 1.0, f64::from(u16::MAX)),
        ("tone", figures.tone, 0.0, 100.0),
    ];
    for (name, figure, least, most) in named {
        let found = figure.problems(least, most);
        problems.extend(
            found
                .into_iter()
                .map(|problem| format!("{name}: {problem}")),
        );
    }
    if figures.answered > figures.planned {
        problems.push("more answers than planned samples".to_owned());
    }
    problems
}

async fn figures_keep_their_rules(
    service: &dyn Visibility,
    workspace: &Workspace,
    project: ProjectId,
) {
    let asked = FiguresAsked {
        project,
        filter: last_month(),
    };
    let figures = service.figures(&call_in(workspace), asked).await;
    let figures = figures.expect("an answer").expect("figures");
    assert_eq!(figures_problems(&figures), Vec::<String>::new());
    assert!(
        figures.visibility.answers > 0,
        "the seeded answers are counted"
    );
}

async fn pages_and_prompts_are_there(
    service: &dyn Visibility,
    workspace: &Workspace,
    project: ProjectId,
) {
    let call = call_in(workspace);
    let citing = CitingPagesAsked {
        project,
        competitor: None,
        days: 30,
    };
    let citing = service
        .citing_pages(&call, citing)
        .await
        .expect("an answer");
    let citing = citing.expect("pages");
    assert!(!citing.is_empty(), "the seeded citing page");
    let newest_first = citing
        .windows(2)
        .all(|two| two[0].cited_at >= two[1].cited_at);
    assert!(newest_first, "the newest first");
    let cited = CitedPagesAsked { project, days: 30 };
    let cited = service
        .cited_pages(&call, cited)
        .await
        .expect("an answer")
        .expect("pages");
    assert!(!cited.is_empty(), "the seeded cited page");
    for page in &cited {
        assert!(page.citations > 0, "{}: a page cited no time", page.url);
        assert!(
            !page.prompts.is_empty(),
            "{}: a page cited for no prompt",
            page.url
        );
    }
    let brand_first = cited.windows(2).all(|two| {
        let rank = |owner: PageOwner| owner != PageOwner::Brand;
        rank(two[0].owner) <= rank(two[1].owner)
    });
    assert!(brand_first, "the brand's pages first");
    let prompts = service
        .prompts(&call, project)
        .await
        .expect("an answer")
        .expect("prompts");
    assert!(!prompts.is_empty(), "the seeded prompt");
}

async fn another_workspace_finds_nothing(
    service: &dyn Visibility,
    other: &Workspace,
    project: ProjectId,
) {
    let call = call_in(other);
    let not_found = Err(project_not_found());
    let figures = FiguresAsked {
        project,
        filter: last_month(),
    };
    assert_eq!(
        service.figures(&call, figures).await.expect("an answer"),
        not_found
    );
    let citing = CitingPagesAsked {
        project,
        competitor: None,
        days: 30,
    };
    let citing = service
        .citing_pages(&call, citing)
        .await
        .expect("an answer");
    assert_eq!(citing, Err(project_not_found()));
    let cited = CitedPagesAsked { project, days: 30 };
    let cited = service.cited_pages(&call, cited).await.expect("an answer");
    assert_eq!(cited, Err(project_not_found()));
    let prompts = service.prompts(&call, project).await.expect("an answer");
    assert_eq!(prompts, Err(project_not_found()));
}

async fn a_wrong_period_is_refused(
    service: &dyn Visibility,
    workspace: &Workspace,
    project: ProjectId,
) {
    let call = call_in(workspace);
    let refused = Err(Problem::bad_request(WRONG_PERIOD));
    let backwards = FigureFilter::days(date!(2026 - 03 - 02), date!(2026 - 02 - 01));
    let figures = FiguresAsked {
        project,
        filter: backwards,
    };
    assert_eq!(
        service.figures(&call, figures).await.expect("an answer"),
        refused
    );
    let citing = CitingPagesAsked {
        project,
        competitor: None,
        days: 0,
    };
    let citing = service
        .citing_pages(&call, citing)
        .await
        .expect("an answer");
    assert_eq!(citing, Err(Problem::bad_request(WRONG_PERIOD)));
}
