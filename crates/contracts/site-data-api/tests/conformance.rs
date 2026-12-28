// SPDX-License-Identifier: Apache-2.0
//! The fake keeps the rules every implementation keeps, and sums its rows as the module does.

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::id::IdGenerator as _;
use ever_pinler_core::principal::Workspace;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_site_data_api::figures::{
    IndexStanding, PageIndex, SearchFilter, SearchGroup, SearchRowsAsked, SiteDataFigures,
    SummaryAsked,
};
use ever_pinler_site_data_api::testing::conformance::{self, Bench, Seeded};
use ever_pinler_site_data_api::testing::{FakeSiteData, SearchFact, VisitFact};
use ever_pinler_test_utils::{CountedIds, TEST_NOW, call_in, two_workspaces};
use time::macros::date;

const SITE: &str = "https://example.com/";
const SHOES: &str = "https://example.com/shoes";

struct FakeBench {
    fake: FakeSiteData,
    ids: CountedIds,
}

impl FakeBench {
    fn new() -> Self {
        Self {
            fake: FakeSiteData::default(),
            ids: CountedIds::default(),
        }
    }
}

#[async_trait]
impl Bench for FakeBench {
    fn service(&self) -> Arc<dyn SiteDataFigures> {
        Arc::new(self.fake.clone())
    }

    async fn seed(&self, workspace: &Workspace) -> Seeded {
        let project = ProjectId(self.ids.next());
        self.fake.add(workspace.id, project);
        let search = vec![
            SearchFact::new(date!(2026 - 02 - 23), "example shoes", SHOES, 10, 100),
            SearchFact::new(
                date!(2026 - 03 - 01),
                "red boots",
                "https://example.com/boots",
                5,
                300,
            ),
            SearchFact::new(date!(2026 - 01 - 20), "example shoes", SHOES, 4, 80),
        ];
        self.fake.add_search(workspace.id, project, search);
        let not_read = date!(2026 - 02 - 26);
        self.fake.leave_out(workspace.id, project, &[not_read]);
        let visit = |page: &str, channel: &str, sessions| VisitFact {
            day: date!(2026 - 02 - 24),
            page: page.to_owned(),
            channel: channel.to_owned(),
            source: None,
            sessions,
        };
        let visits = vec![
            visit(SHOES, "organic_search", 12),
            visit(SHOES, "direct", 3),
            visit("https://example.com/boots", "organic_search", 2),
        ];
        self.fake.add_visits(workspace.id, project, visits);
        let checked = PageIndex {
            standing: IndexStanding::Indexed,
            verdict: Some("PASS".to_owned()),
            checked_at: Some(TEST_NOW),
            ..PageIndex::not_checked(SHOES.to_owned())
        };
        self.fake.set_index(workspace.id, project, checked);
        Seeded {
            project,
            site: SITE.to_owned(),
            page: SHOES.to_owned(),
            not_read,
        }
    }
}

#[tokio::test]
async fn the_fake_keeps_the_rules() {
    conformance::service(&FakeBench::new()).await;
}

#[tokio::test]
async fn the_fake_weights_positions_and_splits_the_brand() {
    let bench = FakeBench::new();
    let [acme, _] = two_workspaces();
    let seeded = bench.seed(&acme).await;
    bench.fake.set_brand(acme.id, seeded.project, &["example"]);
    let call = call_in(&acme);
    let mut asked = SearchRowsAsked {
        project: seeded.project,
        range: None,
        filter: SearchFilter::default(),
        group: SearchGroup::Query,
        limit: 10,
    };
    let all = bench.fake.search_rows(&call, asked.clone()).await;
    let all = all.expect("an answer").expect("rows");
    assert_eq!(all.totals.clicks, 15);
    assert_eq!(all.totals.position, Some(3.0));
    asked.filter.brand = Some(false);
    let others = bench.fake.search_rows(&call, asked).await;
    let others = others.expect("an answer").expect("rows");
    let keys: Vec<&str> = others.rows.iter().map(|row| row.key.as_str()).collect();
    assert_eq!(keys, ["red boots"]);
    let summary = SummaryAsked {
        project: seeded.project,
        range: None,
    };
    let summary = bench.fake.summary(&call, summary).await;
    let [now, before] = summary
        .expect("an answer")
        .expect("a summary")
        .search
        .expect("search");
    assert_eq!((now.clicks, before.clicks), (15, 4));
}
