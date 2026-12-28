// SPDX-License-Identifier: Apache-2.0
//! Which of the pages a press release went live on the project's AI answers cited, how often, by which engines and for
//! which questions.

use std::collections::BTreeSet;

use ever_pinler_core::contract::Call;
use ever_pinler_http::ApiResult;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_research_data_api::{
    CITATION_WINDOW_DAYS, CitedPage, CitedPagesAsked, LARGEST_CITED_PAGE_LIST, QUESTIONS_PER_PAGE,
    ResearchData,
};
use serde::Serialize;
use url::Url;
use utoipa::ToSchema;

/// The most lists of cited pages one reading goes through, the pages cited for the most questions first.
const MOST_LISTS: u32 = 10;

/// What the project's AI answers of the last 90 days made of a page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = PressPickupCitations)]
pub(crate) struct CitationsView {
    /// How often they cited it. 0 when none did, also when the project keeps no answers. It can be too low in a
    /// project with more than 5000 cited pages: an address of this page past those is not counted.
    times: u64,
    /// The engines that cited it.
    engines: Vec<String>,
    /// Questions whose answers cited it, 10 at most.
    questions: Vec<String>,
}

/// The parts of an address that name a page. Engines add words to the query, such as where a visitor comes from, and
/// write a site with or without `www.` and a last slash.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Address {
    host: String,
    path: String,
    query: BTreeSet<(String, String)>,
}

impl Address {
    fn of(url: &str) -> Option<Self> {
        let url = Url::parse(url).ok()?;
        let host = url.host_str()?.to_ascii_lowercase();
        Some(Self {
            host: host.strip_prefix("www.").unwrap_or(&host).to_owned(),
            path: url.path().trim_end_matches('/').to_owned(),
            query: url.query_pairs().into_owned().collect(),
        })
    }

    /// Whether a cited address leads to this page: the same page, with every word of its query.
    fn is_cited_as(&self, cited: &Self) -> bool {
        self.host == cited.host && self.path == cited.path && self.query.is_subset(&cited.query)
    }
}

/// The pages the project's answers cited in the last 90 days, as far as one reading goes.
#[derive(Debug, Default)]
pub(crate) struct Cited {
    pages: Vec<CitedPage>,
    /// Whether these are all of them. When not, nothing can be said of a page that is not among them.
    whole: bool,
}

/// Reads the pages the project's answers cited in the last 90 days.
pub(crate) async fn cited_pages(
    research: &dyn ResearchData,
    call: &Call,
    project: ProjectId,
) -> ApiResult<Cited> {
    let mut found = Cited::default();
    for list in 0..MOST_LISTS {
        let asked = CitedPagesAsked {
            project,
            days: CITATION_WINDOW_DAYS,
            owner: None,
            competitor_sites: Vec::new(),
            limit: LARGEST_CITED_PAGE_LIST,
            offset: list.saturating_mul(LARGEST_CITED_PAGE_LIST),
            page_id: None,
        };
        let read = research.cited_pages(call, asked).await??;
        found.pages.extend(read.pages);
        found.whole = found.pages.len() as u64 >= read.total;
        if found.whole {
            break;
        }
    }
    Ok(found)
}

/// What the answers made of the page at this address, under every address they cited it by. None when it is not among
/// the pages that were read and there are more.
pub(crate) fn citations_of(url: &str, cited: &Cited) -> Option<CitationsView> {
    let page = Address::of(url)?;
    let of_page = |one: &&CitedPage| {
        let address = Address::of(&one.url);
        address.is_some_and(|address| page.is_cited_as(&address))
    };
    let mut view = CitationsView::default();
    let mut engines = BTreeSet::new();
    for one in cited.pages.iter().filter(of_page) {
        view.times = view.times.saturating_add(one.citations);
        engines.extend(one.engines.iter().cloned());
        for question in &one.questions {
            if view.questions.len() < QUESTIONS_PER_PAGE && !view.questions.contains(question) {
                view.questions.push(question.clone());
            }
        }
    }
    view.engines = engines.into_iter().collect();
    (cited.whole || view.times > 0).then_some(view)
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::id::{CallId, WorkspaceId};
    use ever_pinler_core::principal::WorkspaceKind;
    use ever_pinler_research_data_api::testing::FakeResearchData;
    use serde_json::json;
    use time::OffsetDateTime;
    use uuid::Uuid;

    use super::*;

    const WORKSPACE: Uuid = Uuid::from_u128(1);
    const PROJECT: Uuid = Uuid::from_u128(2);

    /// The answers of a project cited this many stories, the first the most often.
    async fn cited(stories: u64) -> Cited {
        let page = |story: u64| {
            json!({
                "page_id": format!("{story:064}"),
                "url": format!("https://daily.test/{story}"),
                "site": "daily.test",
                "citations": stories - story,
                "question_count": 1,
                "questions": ["Which tools query PostgreSQL?"],
                "engines": ["perplexity"],
                "owner": "other",
                "first_cited_at": "2026-12-10T09:00:00Z",
                "last_cited_at": "2026-12-14T09:00:00Z",
                "run": Uuid::from_u128(9),
                "observation": 0,
            })
        };
        let pages: Vec<_> = (0..stories).map(page).collect();
        let sample = json!({
            "now": "2026-12-15T09:00:00Z",
            "projects": [{ "id": PROJECT, "workspace": WORKSPACE, "domain": "pg-bridge.example.com" }],
            "runs": [],
            "cited_pages": { PROJECT.to_string(): pages },
        });
        let research = FakeResearchData::from_file(&sample.to_string()).expect("a sample");
        let call = Call::new(CallId(Uuid::nil()), OffsetDateTime::UNIX_EPOCH);
        let call = call.in_workspace(WorkspaceId::from(WORKSPACE), WorkspaceKind::Team);
        let read = cited_pages(&research, &call, ProjectId::from(PROJECT)).await;
        read.expect("the pages are read")
    }

    fn times(cited: &Cited, story: &str) -> Option<u64> {
        let view = citations_of(&format!("https://daily.test/{story}"), cited);
        view.map(|view| view.times)
    }

    #[tokio::test]
    async fn a_page_past_the_ones_read_is_never_said_to_be_without_citations() {
        let most = u64::from(MOST_LISTS * LARGEST_CITED_PAGE_LIST);
        let every = cited(most).await;
        assert_eq!(times(&every, "0"), Some(most));
        assert_eq!(times(&every, "never-cited"), Some(0));

        let cut = cited(most + 1).await;
        assert_eq!(times(&cut, "0"), Some(most + 1), "among those read");
        assert_eq!(times(&cut, &most.to_string()), None, "cited, past them");
        assert_eq!(times(&cut, "never-cited"), None, "nobody can tell");
    }

    #[test]
    fn a_page_is_the_same_under_every_address_an_engine_writes() {
        let page = Address::of("https://daily.test/tech/pg-bridge-2/").expect("an address");
        let cites = |url: &str| Address::of(url).is_some_and(|cited| page.is_cited_as(&cited));
        assert!(cites(
            "https://www.daily.test/tech/pg-bridge-2?utm_source=chat.example"
        ));
        assert!(cites("http://DAILY.test/tech/pg-bridge-2#start"));
        assert!(!cites("https://daily.test/tech/pg-bridge-20"));
        assert!(!cites("https://news.daily.test/tech/pg-bridge-2"));

        let numbered = Address::of("https://daily.test/story?id=5").expect("an address");
        let cites = |url: &str| Address::of(url).is_some_and(|cited| numbered.is_cited_as(&cited));
        assert!(cites(
            "https://daily.test/story?utm_source=chat.example&id=5"
        ));
        assert!(!cites("https://daily.test/story?id=50"));
        assert!(!cites("https://daily.test/story"));
    }
}
