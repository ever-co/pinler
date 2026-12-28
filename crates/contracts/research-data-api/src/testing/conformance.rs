// SPDX-License-Identifier: Apache-2.0
//! What every implementation of `research.data@1` holds to, one function per operation. The module and the fake run the
//! same suite:
//!
//! ```ignore
//! #[tokio::test]
//! async fn cited_sites_of_the_module() {
//!     conformance::cited_sites(&ModuleBench::new().await).await;
//! }
//! ```
//!
//! Each function wants a bench of its own. The bench stores the projects and runs of [`Sample::built_in`] with their
//! ids, Acme's project and Birch's, on a clock that stands at its `now`; the answers expected here are what those runs
//! give by the rules of the module.

use std::fmt::Debug;
use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::span::Span;
use ever_pinler_test_utils::{CountedIds, call_in, two_workspaces};
use serde_json::{Number, json};
use time::OffsetDateTime;
use time::macros::{date, datetime};

use super::Sample;
use crate::{
    AnswerScope, AnswersAfterAsked, AuditDays, AuditEvidenceAsked, AuditHeadersAsked,
    AuditPageAsked, AuditScope, Bucket, BucketCount, CapturedBy, CitedPageAsked, CitedPages,
    CitedPagesAsked, CitedSite, ClassifiedAnswer, ClassifiedAsked, CompletedRunsAsked,
    DAYS_BACKWARDS, PageOwner, ProjectId, ProjectRanks, RankCounts, RankSpansAsked, ResearchData,
    Run, RunAsked, RunId, RunOrder, RunStatus, SiteReading, SiteReadings, SiteReadingsAsked,
    TOO_MANY_AUDITS, WRONG_CITED_PAGE_DAYS,
};

/// Acme's project, on `acme.example.com`.
pub const PROJECT: ProjectId = ProjectId(CountedIds::nth(0xD001));
/// Birch's project.
pub const OTHER_PROJECT: ProjectId = ProjectId(CountedIds::nth(0xD002));
/// An answer that cited an own page and a page of another site.
pub const ANSWERED: RunId = RunId(CountedIds::nth(0xE001));
/// The referring domains of `partner.example.org`.
pub const BACKLINKS: RunId = RunId(CountedIds::nth(0xE002));
/// The monthly visits of a run typed without a target.
pub const VISITS: RunId = RunId(CountedIds::nth(0xE003));
/// A completed page audit.
pub const AUDIT: RunId = RunId(CountedIds::nth(0xE004));
/// A failed page audit of a sitemap.
pub const FAILED_AUDIT: RunId = RunId(CountedIds::nth(0xE005));
/// A run of `keywords`.
pub const KEYWORDS: RunId = RunId(CountedIds::nth(0xE006));
/// An engine that returned no answer.
pub const NO_ANSWER: RunId = RunId(CountedIds::nth(0xE007));
/// The answer of Birch's project.
pub const OTHER_ANSWER: RunId = RunId(CountedIds::nth(0xE008));

/// The question of Acme's answers.
pub const QUESTION: &str = "best salon booking app";

/// The own page of Acme that an answer cited.
pub const OWN_PAGE: &str = "https://acme.example.com/booking";

/// The id of [`OWN_PAGE`].
pub const OWN_PAGE_ID: &str = "5f5968248b3ef2b78b4d17419c96a456b14b39e7b733ed812b933b841e2b1816";

/// What a suite needs of the thing it tests.
#[async_trait]
pub trait Bench: Send + Sync {
    /// The service under test.
    fn data(&self) -> Arc<dyn ResearchData>;

    /// Stores the projects and runs of [`Sample::built_in`] with their ids, its `now` on the clock. A fake that read
    /// them from its file does nothing.
    async fn seed(&self);
}

fn acme() -> Call {
    call_in(&two_workspaces()[0])
}

fn birch() -> Call {
    call_in(&two_workspaces()[1])
}

fn scope(project: ProjectId, domain: &str) -> AnswerScope {
    AnswerScope {
        project,
        domain: domain.to_owned(),
    }
}

fn both_projects() -> Vec<AnswerScope> {
    vec![
        scope(PROJECT, "acme.example.com"),
        scope(OTHER_PROJECT, "birch.example.net"),
    ]
}

/// The refusal of an answer that must be refused.
fn refused<T: Debug>(answer: Answer<Result<T, Problem>>) -> Problem {
    answer.expect("an answer").expect_err("refused")
}

fn assert_not_found<T: Debug>(answer: Answer<Result<T, Problem>>) {
    let problem = refused(answer);
    assert_eq!(
        (problem.status, problem.message.as_str()),
        (404, "Project was not found."),
        "another workspace's project is not found"
    );
}

fn stored(run: RunId) -> Run {
    let sample = Sample::built_in();
    let found = sample.runs.into_iter().find(|one| one.id == run);
    found.expect("a run of the file")
}

/// The sites, `www.` dropped, the most cited first, then by site; not another workspace's.
pub async fn cited_sites(bench: &impl Bench) {
    bench.seed().await;
    let data = bench.data();
    let sites = data.cited_sites(&acme(), PROJECT).await;
    let sites = sites.expect("an answer").expect("the sites");
    let site = |site: &str| CitedSite {
        site: site.to_owned(),
        citations: 1,
    };
    assert_eq!(
        sites,
        [site("acme.example.com"), site("reviews.example.com")]
    );
    assert_not_found(data.cited_sites(&birch(), PROJECT).await);
}

/// The newest reading of each site asked, a run without a target for the own site, in the order asked.
pub async fn site_readings(bench: &impl Bench) {
    bench.seed().await;
    let data = bench.data();
    let sites = [
        "partner.example.org",
        "acme.example.com",
        "nobody.example.net",
    ];
    let asked = SiteReadingsAsked {
        project: PROJECT,
        sites: sites.map(str::to_owned).to_vec(),
        until: None,
        own_site: Some("acme.example.com".to_owned()),
    };
    let readings = data.site_readings(&acme(), asked.clone()).await;
    let readings = readings.expect("an answer").expect("the readings");
    let reading = |value: u64, read_at, run| SiteReading {
        value: Number::from(value),
        read_at,
        run,
    };
    let partner = SiteReadings {
        site: "partner.example.org".to_owned(),
        referring_domains: Some(reading(120, date!(2026 - 02 - 25), BACKLINKS)),
        monthly_visits: None,
    };
    let own = SiteReadings {
        site: "acme.example.com".to_owned(),
        referring_domains: None,
        monthly_visits: Some(reading(5400, date!(2026 - 02 - 26), VISITS)),
    };
    assert_eq!(readings, [partner, own], "a site never read is left out");
    assert_not_found(data.site_readings(&birch(), asked).await);
}

/// The first captures of several projects, which the caller checked, each with its bucket and evidence.
pub async fn classified_answers(bench: &impl Bench) {
    bench.seed().await;
    let data = bench.data();
    let every = ClassifiedAsked {
        scopes: both_projects(),
        buckets: None,
    };
    let answers = data.classified_answers(&acme(), every).await;
    let answers = answers.expect("an answer");
    let runs: Vec<(RunId, Bucket)> = answers.iter().map(|one| (one.run, one.bucket)).collect();
    let expected = [
        (NO_ANSWER, Bucket::NoAnswer),
        (ANSWERED, Bucket::OwnedCited),
        (OTHER_ANSWER, Bucket::MissingList),
    ];
    assert_eq!(runs, expected, "by project, then the newest run first");

    let cited = ClassifiedAsked {
        scopes: both_projects(),
        buckets: Some(vec![Bucket::OwnedCited]),
    };
    let cited = data.classified_answers(&birch(), cited).await;
    let cited = cited.expect("an answer");
    let expected = ClassifiedAnswer {
        run: ANSWERED,
        project: PROJECT,
        provider: "made-up-answers".to_owned(),
        recorded_at: datetime!(2026-02-20 08:00:00.123456 UTC),
        position: 0,
        question: QUESTION.to_owned(),
        engine: Some("engine-a".to_owned()),
        bucket: Bucket::OwnedCited,
        coverage_position: Some(3),
        competing_position: None,
        competing_host: None,
    };
    assert_eq!(cited, [expected], "the time to the microsecond");
}

/// The counts per bucket of several projects, without the empty buckets.
pub async fn bucket_counts(bench: &impl Bench) {
    bench.seed().await;
    let data = bench.data();
    let counts = data.bucket_counts(&acme(), both_projects()).await;
    let counts = counts.expect("an answer");
    let count = |project, bucket| BucketCount {
        project,
        bucket,
        count: 1,
    };
    let expected = [
        count(PROJECT, Bucket::OwnedCited),
        count(PROJECT, Bucket::NoAnswer),
        count(OTHER_PROJECT, Bucket::MissingList),
    ];
    assert_eq!(
        counts, expected,
        "by project, then in the order of the buckets"
    );
    let none = data.bucket_counts(&acme(), Vec::new()).await;
    assert_eq!(none.expect("an answer"), []);
}

/// A page of the cited pages with their owners, a saved competitor site, the days and the order.
pub async fn cited_pages(bench: &impl Bench) {
    bench.seed().await;
    let data = bench.data();
    let asked = CitedPagesAsked {
        project: PROJECT,
        days: 365,
        owner: None,
        competitor_sites: Vec::new(),
        limit: 20,
        offset: 0,
        page_id: None,
    };
    let every = data.cited_pages(&acme(), asked.clone()).await;
    let every = every.expect("an answer").expect("the pages");
    assert_eq!(every.total, 2);
    let urls: Vec<&str> = every.pages.iter().map(|page| page.url.as_str()).collect();
    let other = "https://www.reviews.example.com/salon-apps";
    assert_eq!(urls, [OWN_PAGE, other], "the part after # is dropped");
    let own = &every.pages[0];
    assert_eq!(own.page_id, OWN_PAGE_ID);
    assert_eq!(
        (own.site.as_str(), own.title.as_deref()),
        ("acme.example.com", Some("Booking"))
    );
    assert_eq!((own.citations, own.question_count), (1, 1));
    assert_eq!(
        (own.questions.as_slice(), own.engines.as_slice()),
        (
            [QUESTION.to_owned()].as_slice(),
            ["engine-a".to_owned()].as_slice()
        )
    );
    assert_eq!(
        (own.owner, own.competitor.as_deref()),
        (PageOwner::Project, None)
    );
    let cited_at = datetime!(2026-02-20 08:00:00.123456 UTC);
    assert_eq!(
        (own.first_cited_at, own.last_cited_at),
        (cited_at, cited_at)
    );
    assert_eq!((own.run, own.observation), (ANSWERED, 1));
    assert_eq!(every.pages[1].site, "reviews.example.com");
    assert_eq!(every.pages[1].owner, PageOwner::Other);

    let theirs = CitedPagesAsked {
        owner: Some(PageOwner::Competitor),
        competitor_sites: vec!["reviews.example.com".to_owned()],
        ..asked.clone()
    };
    let theirs = data.cited_pages(&acme(), theirs).await;
    let theirs = theirs.expect("an answer").expect("the pages");
    assert_eq!(
        theirs.total, 1,
        "a saved competitor site makes the page theirs"
    );
    let competitor = theirs.pages[0].competitor.as_deref();
    assert_eq!(competitor, Some("reviews.example.com"));

    let second = CitedPagesAsked {
        limit: 1,
        offset: 1,
        ..asked.clone()
    };
    let second = data.cited_pages(&acme(), second).await;
    let second = second.expect("an answer").expect("the pages");
    assert_eq!((second.total, second.pages.len()), (2, 1));
    assert_eq!(second.pages[0].url, other);

    let last_week = CitedPagesAsked {
        days: 7,
        ..asked.clone()
    };
    let last_week = data.cited_pages(&acme(), last_week).await;
    let last_week = last_week.expect("an answer").expect("the pages");
    assert_eq!((last_week.total, last_week.pages.len()), (0, 0));

    let one = |id: &str| CitedPagesAsked {
        days: 7,
        owner: Some(PageOwner::Competitor),
        offset: 5,
        page_id: Some(id.to_owned()),
        ..asked.clone()
    };
    let own = data.cited_pages(&acme(), one(OWN_PAGE_ID)).await;
    let own = own.expect("an answer").expect("the page");
    let first = CitedPages {
        total: 1,
        pages: every.pages[..1].to_vec(),
    };
    assert_eq!(own, first, "asked by its id, whatever else is asked");
    for unknown in ["0".repeat(64).as_str(), "not an id"] {
        let nobody = data.cited_pages(&acme(), one(unknown)).await;
        let nobody = nobody.expect("an answer").expect("no page");
        assert_eq!((nobody.total, nobody.pages.len()), (0, 0), "{unknown}");
    }

    let no_days = CitedPagesAsked {
        days: 0,
        ..asked.clone()
    };
    let problem = refused(data.cited_pages(&acme(), no_days).await);
    assert_eq!(problem, Problem::bad_request(WRONG_CITED_PAGE_DAYS));
    assert_not_found(data.cited_pages(&birch(), asked).await);
}

/// The address behind the id of a page, or nothing for an id of no page.
pub async fn cited_page(bench: &impl Bench) {
    bench.seed().await;
    let data = bench.data();
    let ask = |page_id: &str| CitedPageAsked {
        project: PROJECT,
        page_id: page_id.to_owned(),
    };
    let found = data.cited_page(&acme(), ask(OWN_PAGE_ID)).await;
    let found = found
        .expect("an answer")
        .expect("an answer for the project");
    assert_eq!(found.as_deref(), Some(OWN_PAGE));
    for unknown in ["0".repeat(64).as_str(), "not an id"] {
        let nothing = data.cited_page(&acme(), ask(unknown)).await;
        let nothing = nothing
            .expect("an answer")
            .expect("an answer for the project");
        assert_eq!(nothing, None, "{unknown}");
    }
    assert_not_found(data.cited_page(&birch(), ask(OWN_PAGE_ID)).await);
}

/// The newest completed runs of some operations, complete, in either order.
pub async fn completed_runs(bench: &impl Bench) {
    bench.seed().await;
    let data = bench.data();
    let ask = |capabilities: &[&str], order, limit| CompletedRunsAsked {
        project: PROJECT,
        capabilities: capabilities.iter().map(|one| (*one).to_owned()).collect(),
        order,
        limit,
    };
    let ids = |runs: &[Run]| runs.iter().map(|run| run.id).collect::<Vec<RunId>>();

    let keywords = ask(&["keywords", "keyword-gap"], RunOrder::Completion, 10);
    let keywords = data.completed_runs(&acme(), keywords).await;
    let keywords = keywords.expect("an answer").expect("the runs");
    assert_eq!(keywords, [stored(KEYWORDS)], "with input and findings");

    let answers = ask(&["answers"], RunOrder::Creation, 10);
    let answers = data.completed_runs(&acme(), answers).await;
    let answers = answers.expect("an answer").expect("the runs");
    assert_eq!(ids(&answers), [NO_ANSWER, ANSWERED], "the newest first");
    let newest = ask(&["answers"], RunOrder::Completion, 1);
    let newest = data.completed_runs(&acme(), newest).await;
    let newest = newest.expect("an answer").expect("the runs");
    assert_eq!(ids(&newest), [NO_ANSWER]);

    let audits = ask(&["audit"], RunOrder::Completion, 10);
    let audits = data.completed_runs(&acme(), audits).await;
    let audits = audits.expect("an answer").expect("the runs");
    assert_eq!(ids(&audits), [AUDIT], "a failed run is left out");

    let none = ask(&["answers"], RunOrder::Creation, 0);
    let none = data.completed_runs(&acme(), none).await;
    assert_eq!(none.expect_err("out of range").code, "out_of_range");
    let theirs = ask(&["answers"], RunOrder::Creation, 10);
    assert_not_found(data.completed_runs(&birch(), theirs).await);
}

/// One run in any state with everything as stored, or not found.
pub async fn run(bench: &impl Bench) {
    bench.seed().await;
    let data = bench.data();
    let ask = |project, run| RunAsked { project, run };
    let answered = data.run(&acme(), ask(PROJECT, ANSWERED)).await;
    let answered = answered.expect("an answer").expect("the run");
    assert_eq!(
        answered,
        stored(ANSWERED),
        "findings complete and unchanged"
    );
    let details = answered.observations[0].details.as_ref();
    let searches = details.and_then(|details| details.get("searches"));
    assert_eq!(searches, Some(&json!(["salon booking app"])));

    let failed = data.run(&acme(), ask(PROJECT, FAILED_AUDIT)).await;
    let failed = failed.expect("an answer").expect("the run");
    assert_eq!(failed.status, RunStatus::Failed);
    assert!(failed.error.is_some(), "a failed run keeps its sentence");

    let elsewhere = data.run(&acme(), ask(PROJECT, OTHER_ANSWER)).await;
    let problem = refused(elsewhere);
    assert_eq!(
        (problem.status, problem.message.as_str()),
        (404, "Run was not found.")
    );
    assert_not_found(data.run(&birch(), ask(PROJECT, ANSWERED)).await);
}

/// Every page audit in any state, with its scope, the newest first, by series and days.
pub async fn audit_headers(bench: &impl Bench) {
    bench.seed().await;
    let data = bench.data();
    let ask = |series: Option<&str>, from, to| AuditHeadersAsked {
        project: PROJECT,
        series: series.map(str::to_owned),
        days: AuditDays { from, to },
    };
    let every = data.audit_headers(&acme(), ask(None, None, None)).await;
    let every = every.expect("an answer").expect("the headers");
    let runs: Vec<RunId> = every.iter().map(|one| one.run).collect();
    assert_eq!(
        runs,
        [FAILED_AUDIT, AUDIT],
        "in any state, the newest first"
    );
    let failed = &every[0];
    let failed_scope = AuditScope {
        snapshot: false,
        start: Some("https://acme.example.com/".to_owned()),
        discovery: Some("sitemap".to_owned()),
        sitemap_url: Some("https://acme.example.com/sitemap.xml".to_owned()),
        page_limit: Some("25".to_owned()),
    };
    assert_eq!(
        (failed.status, &failed.scope),
        (RunStatus::Failed, &failed_scope)
    );
    assert!(failed.valid_types);
    let completed = &every[1];
    let scope = AuditScope {
        snapshot: false,
        start: Some("https://acme.example.com/".to_owned()),
        discovery: None,
        sitemap_url: None,
        page_limit: Some("10".to_owned()),
    };
    assert_eq!(completed.scope, scope, "a number of pages written as text");
    assert_eq!(
        completed.created_at,
        datetime!(2026-02-10 09:00:00.250001 UTC)
    );
    assert_eq!(
        completed.completed_at,
        Some(datetime!(2026-02-10 09:00:30 UTC))
    );

    let series = completed.series.clone();
    let one_series = data
        .audit_headers(&acme(), ask(Some(&series), None, None))
        .await;
    let one_series = one_series.expect("an answer").expect("the headers");
    assert_eq!(one_series, std::slice::from_ref(completed));
    let later = ask(None, Some(date!(2026 - 02 - 11)), None);
    let later = data.audit_headers(&acme(), later).await;
    let later = later.expect("an answer").expect("the headers");
    assert_eq!(later, std::slice::from_ref(failed));
    let first_day = ask(None, None, Some(date!(2026 - 02 - 10)));
    let first_day = data.audit_headers(&acme(), first_day).await;
    let first_day = first_day.expect("an answer").expect("the headers");
    assert_eq!(
        first_day,
        std::slice::from_ref(completed),
        "the last day counts whole"
    );

    let backwards = ask(
        None,
        Some(date!(2026 - 02 - 11)),
        Some(date!(2026 - 02 - 10)),
    );
    let problem = refused(data.audit_headers(&acme(), backwards).await);
    assert_eq!(problem, Problem::bad_request(DAYS_BACKWARDS));
    assert_not_found(data.audit_headers(&birch(), ask(None, None, None)).await);
}

/// A page of audits with their findings, and whether more follow.
pub async fn audit_page(bench: &impl Bench) {
    bench.seed().await;
    let data = bench.data();
    let ask = |limit, offset| AuditPageAsked {
        project: PROJECT,
        days: AuditDays::default(),
        limit,
        offset,
    };
    let first = data.audit_page(&acme(), ask(1, 0)).await;
    let first = first.expect("an answer").expect("the page");
    let runs: Vec<RunId> = first.audits.iter().map(|one| one.header.run).collect();
    assert_eq!(
        (runs.as_slice(), first.has_more),
        ([FAILED_AUDIT].as_slice(), true)
    );

    let second = data.audit_page(&acme(), ask(1, 1)).await;
    let second = second.expect("an answer").expect("the page");
    assert!(!second.has_more);
    let audit = &second.audits[0];
    let kept = stored(AUDIT);
    assert_eq!(audit.header.run, AUDIT);
    assert_eq!(
        audit.observations, kept.observations,
        "a rule kept as an object"
    );
    assert_eq!(audit.recommendations, kept.recommendations);

    let problem = refused(data.audit_page(&acme(), ask(51, 0)).await);
    assert_eq!(problem, Problem::bad_request(TOO_MANY_AUDITS));
    assert_not_found(data.audit_page(&birch(), ask(1, 0)).await);
}

/// The audits with these ids, others left out, at most 128 ids.
pub async fn audit_evidence(bench: &impl Bench) {
    bench.seed().await;
    let data = bench.data();
    let ask = |runs: Vec<RunId>| AuditEvidenceAsked {
        project: PROJECT,
        runs,
    };
    let unknown = RunId(CountedIds::nth(0xE0FF));
    let found = ask(vec![unknown, ANSWERED, AUDIT, OTHER_ANSWER]);
    let found = data.audit_evidence(&acme(), found).await;
    let found = found.expect("an answer").expect("the audits");
    let runs: Vec<RunId> = found.iter().map(|one| one.header.run).collect();
    assert_eq!(runs, [AUDIT], "only audits of the project");
    assert_eq!(found[0].observations, stored(AUDIT).observations);

    let too_many = ask(vec![AUDIT; 129]);
    let too_many = data.audit_evidence(&acme(), too_many).await;
    assert_eq!(too_many.expect_err("too many").code, "too_many");
    assert_not_found(data.audit_evidence(&birch(), ask(vec![AUDIT])).await);
}

/// Every stored answer once, in the order stored, with its text, links and searches, and a cursor to go on from.
pub async fn answers_after(bench: &impl Bench) {
    bench.seed().await;
    let data = bench.data();
    let ask = |cursor: Option<String>, limit| AnswersAfterAsked {
        project: PROJECT,
        cursor,
        limit,
    };
    let first = data.answers_after(&acme(), ask(None, 1)).await;
    let first = first.expect("an answer").expect("a page");
    assert!(first.more);
    let answer = &first.answers[0];
    assert_eq!((answer.run, answer.position), (ANSWERED, 0));
    assert!(answer.returned);
    assert_eq!(
        answer.text.as_deref(),
        Some("Acme Booking is a popular choice for salons.")
    );
    let context = (
        answer.prompt.as_deref(),
        answer.engine.as_deref(),
        answer.method.as_deref(),
        answer.model.as_deref(),
        answer.market.as_deref(),
        answer.language.as_deref(),
    );
    let expected = (
        Some(QUESTION),
        Some("engine-a"),
        Some("model-api"),
        Some("model-one"),
        Some("GB"),
        Some("en"),
    );
    assert_eq!(context, expected);
    let links: Vec<(&str, u32)> = answer
        .links
        .iter()
        .map(|link| (link.url.as_str(), link.position))
        .collect();
    let other = "https://www.reviews.example.com/salon-apps#top";
    assert_eq!(
        links,
        [(OWN_PAGE, 1), (other, 2)],
        "links as the supplier gave them"
    );
    let searches = answer.searches.clone();
    assert_eq!(searches, Some(vec!["salon booking app".to_owned()]));
    let captured = (answer.captured_at, answer.captured_by);
    let expected = (datetime!(2026-02-20 08:00 UTC), CapturedBy::Supplier);
    assert_eq!(captured, expected);
    assert_eq!(answer.stored_at, datetime!(2026-02-20 08:00:05 UTC));

    let rest = data
        .answers_after(&acme(), ask(Some(first.cursor), 5))
        .await;
    let rest = rest.expect("an answer").expect("a page");
    assert!(!rest.more);
    let none = &rest.answers[0];
    assert_eq!(
        (none.run, none.returned, none.text.as_deref()),
        (NO_ANSWER, false, None)
    );
    assert_eq!(rest.answers.len(), 1, "nothing of another project");

    let later = data
        .answers_after(&acme(), ask(Some(rest.cursor.clone()), 5))
        .await;
    let later = later.expect("an answer").expect("a page");
    assert_eq!((later.answers.len(), later.more), (0, false));
    let again = data
        .answers_after(&acme(), ask(Some(later.cursor), 5))
        .await;
    let again = again.expect("an answer").expect("a page");
    assert_eq!(again.answers.len(), 0, "the cursor stays where it was");

    let none = data.answers_after(&acme(), ask(None, 0)).await;
    assert_eq!(none.expect_err("out of range").code, "out_of_range");
    assert_not_found(data.answers_after(&birch(), ask(None, 1)).await);
}

/// Each keyword once a span at its newest first capture, a span without one apart from a span of nothing found, and
/// nothing of another workspace.
pub async fn rank_spans(bench: &impl Bench) {
    bench.seed().await;
    let data = bench.data();
    let asked = |moments: &[OffsetDateTime]| RankSpansAsked {
        projects: vec![OTHER_PROJECT, PROJECT, PROJECT],
        spans: moments
            .windows(2)
            .map(|pair| Span::new(pair[0], pair[1]))
            .collect(),
    };
    let counts = |change: fn(&mut RankCounts)| {
        let mut counts = RankCounts::default();
        change(&mut counts);
        Some(counts)
    };
    let days = [
        datetime!(2026-02-23 00:00 UTC),
        datetime!(2026-02-24 00:00 UTC),
        datetime!(2026-02-25 00:00 UTC),
        datetime!(2026-02-26 00:00 UTC),
        datetime!(2026-02-27 00:00 UTC),
    ];
    let by_day = data.rank_spans(&acme(), asked(&days)).await;
    let first = counts(|day| (day.top10, day.not_found) = (1, 1));
    let second = counts(|day| (day.top3, day.top20) = (1, 1));
    let expected = [ProjectRanks {
        project: PROJECT,
        spans: vec![first, second, None, None],
    }];
    assert_eq!(
        by_day.expect("an answer"),
        expected,
        "a partial list says nothing of a keyword, and the capture read again on the last day counts on its first"
    );

    let whole = data.rank_spans(&acme(), asked(&[days[0], days[4]])).await;
    let whole = whole.expect("an answer").remove(0).spans;
    assert_eq!(whole, [second], "each keyword once, at its newest reading");

    let edge = datetime!(2026-02-24 08:00 UTC);
    let edges = asked(&[days[0], edge, days[2]]);
    let halves = data.rank_spans(&acme(), edges).await;
    let halves = halves.expect("an answer").remove(0).spans;
    assert_eq!(
        halves,
        [first, second],
        "a moment belongs to the later span"
    );

    let after = data.rank_spans(&acme(), asked(&days[2..])).await;
    assert_eq!(after.expect("an answer"), [], "no keyword was looked for");
    let mut foreign = asked(&days);
    foreign.projects = vec![PROJECT];
    let foreign = data.rank_spans(&birch(), foreign).await;
    assert_eq!(foreign.expect("an answer"), [], "of another workspace");
    let none = data.rank_spans(&acme(), asked(&days[..1])).await;
    assert_eq!(none.expect_err("out of range").code, "out_of_range");
}
