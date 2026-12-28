// SPDX-License-Identifier: Apache-2.0
//! `research.data@1` of the module: the suite of the contract, and what the old app answered from the same runs
//! (`tests/golden/research/`).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::Call;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::testing::{NamedWorkspaces, TestDatabase};
use ever_pinler_identity_api::testing::FakeIdentity;
use ever_pinler_module_api::Module as _;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_projects_api::testing::FakeProjects;
use ever_pinler_projects_api::{Project, ProjectId, Projects};
use ever_pinler_research_data_api::testing::Sample;
use ever_pinler_research_data_api::testing::conformance::{self, Bench};
use ever_pinler_research_data_api::{
    AnswerScope, AnswersAfterAsked, Bucket, CitedPage, CitedPageAsked, CitedPagesAsked,
    ClassifiedAnswer, ClassifiedAsked, PageOwner, ResearchData, Run, RunId, RunStatus, SiteReading,
    SiteReadings, SiteReadingsAsked,
};
use ever_pinler_test_utils::{TEST_NOW, call_in};
use sea_orm::{ActiveModelTrait as _, EntityTrait as _};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::ResearchModule;
use crate::figures::tests::{Recorded, TENANT, id, moment, moment_or_none, recorded, text};
use crate::tables::run::{self, Status};

struct ModuleBench {
    _database: TestDatabase,
    _statements: NamedWorkspaces,
    host: TestHost,
    projects: FakeProjects,
}

impl ModuleBench {
    async fn new() -> Self {
        let database = TestDatabase::migrated(ResearchModule.migrations()).await;
        let projects = FakeProjects::new(Arc::new(FakeIdentity::new()));
        let (app, statements) = database.app_naming_workspaces().await;
        let host = TestHost::new(app).offer::<dyn Projects>(Arc::new(projects.clone()));
        Self {
            _database: database,
            _statements: statements,
            host,
            projects,
        }
    }
}

pub(crate) fn row_of(workspace: Uuid, stored: Run) -> run::Model {
    let status = match stored.status {
        RunStatus::Queued => Status::Queued,
        RunStatus::Running => Status::Running,
        RunStatus::Completed => Status::Completed,
        RunStatus::Failed => Status::Failed,
    };
    run::Model {
        workspace_id: workspace,
        id: stored.id.0,
        project_id: stored.project.0,
        schedule_id: stored.schedule.map(|schedule| schedule.0),
        request_key: None,
        provider_id: stored.provider,
        capability: stored.capability,
        input: Value::Object(stored.input),
        series: stored.series,
        status,
        error: stored.error,
        observations: json!(stored.observations),
        recommendations: json!(stored.recommendations),
        cost: stored.cost.map(|cost| json!(cost)),
        created_at: stored.created_at,
        started_at: stored.started_at,
        completed_at: stored.completed_at,
        figures: 0,
        answers_order: None,
    }
}

#[async_trait]
impl Bench for ModuleBench {
    fn data(&self) -> Arc<dyn ResearchData> {
        self.host.service::<dyn ResearchData>(&ResearchModule)
    }

    async fn seed(&self) {
        let sample = Sample::built_in();
        self.host.clock().advance(sample.now - TEST_NOW);
        for project in &sample.projects {
            self.projects.add(Project {
                id: project.id,
                workspace_id: project.workspace,
                name: project.domain.clone(),
                domain: project.domain.clone(),
                market: "GB".to_owned(),
                language: "en".to_owned(),
                created_at: TEST_NOW,
            });
            let own = sample.runs.iter().filter(|run| run.project == project.id);
            let rows = own.map(|run| row_of(project.workspace.0, run.clone()));
            let rows = rows.map(|row| run::ActiveModel::from(row).reset_all());
            let scope = TenantScope::for_workspace(project.workspace);
            let txn = self.host.context(&ResearchModule).txn(&scope).await;
            let txn = txn.expect("a transaction");
            let insert = run::Entity::insert_many(rows);
            let stored = insert.exec_without_returning(txn.conn()).await;
            stored.expect("the runs are stored");
            txn.commit().await.expect("the runs are kept");
        }
    }
}

macro_rules! holds_the_contract {
    ($($test:ident => $operation:ident,)+) => {$(
        #[tokio::test]
        async fn $test() {
            conformance::$operation(&ModuleBench::new().await).await;
        }
    )+};
}

holds_the_contract! {
    cited_sites_of_the_module => cited_sites,
    site_readings_of_the_module => site_readings,
    classified_answers_of_the_module => classified_answers,
    bucket_counts_of_the_module => bucket_counts,
    cited_pages_of_the_module => cited_pages,
    the_address_of_a_cited_page_of_the_module => cited_page,
    completed_runs_of_the_module => completed_runs,
    one_run_of_the_module => run,
    audit_headers_of_the_module => audit_headers,
    a_page_of_audits_of_the_module => audit_page,
    audits_by_id_of_the_module => audit_evidence,
    answers_after_a_cursor_of_the_module => answers_after,
    ranks_over_spans_of_the_module => rank_spans,
}

/// The recorded projects, and the contract as another module asks it.
struct Asked {
    place: Recorded,
    data: Arc<dyn ResearchData>,
    /// The domain of each project, as a caller that checked it names it.
    domains: HashMap<ProjectId, String>,
}

impl Asked {
    async fn new() -> Self {
        let place = Recorded::new().await;
        let data = place.host.service::<dyn ResearchData>(&ResearchModule);
        Self {
            place,
            data,
            domains: HashMap::new(),
        }
    }

    /// Stores what a step names, or says that it is a question.
    async fn stored(&mut self, step: &Value) -> bool {
        for project in step["projects"].as_array().into_iter().flatten() {
            let domain = text(&project["domain"]);
            self.domains.insert(ProjectId(id(&project["id"])), domain);
        }
        self.place.stored(step).await
    }

    fn call(&self, input: &Value) -> Call {
        let tenant = input["tenant"].as_str().unwrap_or(TENANT);
        call_in(self.place.workspace(tenant))
    }
}

fn project(input: &Value) -> ProjectId {
    ProjectId(id(&input["projectId"]))
}

fn listed<T: DeserializeOwned>(value: &Value) -> Vec<T> {
    let listed = Some(value).filter(|value| !value.is_null());
    let listed = listed.map(|value| serde_json::from_value(value.clone()).expect("a list"));
    listed.unwrap_or_default()
}

/// Asks what the steps of a file ask and compares each answer.
async fn holds(file: &str, reads: &[&str]) {
    let mut asked = Asked::new().await;
    let mut compared = BTreeSet::new();
    for step in recorded(file) {
        if asked.stored(&step).await {
            continue;
        }
        let kind = text(&step["read"]);
        if !reads.contains(&kind.as_str()) {
            continue;
        }
        let name = format!("{file}: {kind} {} {}", step["name"], step["input"]);
        match kind.as_str() {
            "questions" => questions_hold(&asked, &step, &name).await,
            "cited-sites" => cited_sites_hold(&asked, &step, &name).await,
            "site-readings" => site_readings_hold(&asked, &step, &name).await,
            "cited-pages" | "other-site-pages" => cited_pages_hold(&asked, &step, &name).await,
            _ => cited_page_holds(&asked, &step, &name).await,
        }
        compared.insert(kind);
    }
    let expected: BTreeSet<String> = reads.iter().map(|kind| (*kind).to_owned()).collect();
    assert_eq!(compared, expected, "{file} asks nothing of these");
}

/// The name of an engine as this server writes it. A supplier that sends no text gets its JSON, without the blanks the
/// old database put into it.
fn compact(engine: &str) -> String {
    let parsed: Result<Value, _> = serde_json::from_str(engine);
    parsed.map_or_else(|_| engine.to_owned(), |value| value.to_string())
}

/// An answer the old query kept, as the contract gives it. What shows the bucket is only named where one finding
/// belongs to the answer alone.
fn classified(
    project: ProjectId,
    one: &Value,
    runs: &HashMap<Uuid, run::Model>,
) -> ClassifiedAnswer {
    let run = &runs[&id(&one["runId"])];
    let count = |name: &str| {
        one[name]
            .as_u64()
            .and_then(|count| u32::try_from(count).ok())
    };
    let bucket: Bucket = serde_json::from_value(one["bucket"].clone()).expect("a bucket");
    let is_alone =
        one["answersInRun"] == 1 && one["metricCount"] == 1 && one["mixedContext"] != json!(true);
    let is_competing = bucket == Bucket::CompetingNoOwned;
    let host = one["competingHost"].as_str().map(str::to_owned);
    ClassifiedAnswer {
        run: RunId(run.id),
        project,
        provider: run.provider_id.clone(),
        recorded_at: run.created_at,
        position: count("answerIndex").expect("a place"),
        question: text(&one["question"]),
        engine: one["engine"].as_str().map(compact),
        bucket,
        coverage_position: count("coverageIndex").filter(|_| is_alone),
        competing_position: count("competingIndex").filter(|_| is_competing),
        competing_host: host.filter(|_| is_competing),
    }
}

async fn questions_hold(asked: &Asked, step: &Value, name: &str) {
    let input = &step["input"];
    let project = project(input);
    let scope = AnswerScope {
        project,
        domain: asked.domains[&project].clone(),
    };
    let every = ClassifiedAsked {
        scopes: vec![scope.clone()],
        buckets: None,
    };
    let found = asked
        .data
        .classified_answers(&asked.call(input), every)
        .await;
    let found = found.expect("an answer");
    let runs = asked.place.runs(project.0).await;
    let place = |one: &ClassifiedAnswer| (one.run, one.position);
    let kept = step["output"].as_array().expect("answers").iter();
    let kept = kept.filter(|one| one["kept"] == json!(true) && !one["question"].is_null());
    let kept = kept.map(|one| classified(project, one, &runs));
    let expected: BTreeMap<_, _> = kept.map(|one| (place(&one), one)).collect();
    let by_place: BTreeMap<_, _> = found.iter().map(|one| (place(one), one.clone())).collect();
    for (place, one) in &expected {
        assert_eq!(by_place.get(place), Some(one), "{name}, {place:?}");
    }
    assert_eq!(
        by_place.len(),
        expected.len(),
        "{name}: no other answer counts"
    );
    assert!(
        found.is_sorted_by_key(|one| (std::cmp::Reverse(one.recorded_at), one.run, one.position)),
        "{name}: the newest run first"
    );
    let counts = asked
        .data
        .bucket_counts(&asked.call(input), vec![scope])
        .await;
    for count in counts.expect("an answer") {
        let same = found.iter().filter(|one| one.bucket == count.bucket);
        assert_eq!(count.count, same.count() as u64, "{name}, {count:?}");
    }
}

async fn cited_sites_hold(asked: &Asked, step: &Value, name: &str) {
    let input = &step["input"];
    let sites = asked
        .data
        .cited_sites(&asked.call(input), project(input))
        .await;
    let sites = sites.expect("an answer").expect("the sites");
    let sites: BTreeMap<String, u64> = sites
        .into_iter()
        .map(|site| (site.site, site.citations))
        .collect();
    let expected = listed::<(String, u64)>(&step["output"])
        .into_iter()
        .collect();
    assert_eq!(sites, expected, "{name}");
}

fn reading(value: &Value) -> Option<SiteReading> {
    let value = Some(value).filter(|value| !value.is_null())?;
    let form = json!({
        "value": value["value"], "read_at": value["readAt"], "run": value["runId"],
    });
    Some(serde_json::from_value(form).expect("a reading"))
}

async fn site_readings_hold(asked: &Asked, step: &Value, name: &str) {
    let input = &step["input"];
    let sites: Vec<String> = listed(&input["sites"]);
    let question = SiteReadingsAsked {
        project: project(input),
        sites: sites.clone(),
        until: moment_or_none(input.get("until")),
        own_site: input["projectSite"].as_str().map(str::to_owned),
    };
    let found = asked.data.site_readings(&asked.call(input), question).await;
    let found = found.expect("an answer").expect("the readings");
    let read: HashMap<String, Value> = listed::<(String, Value)>(&step["output"])
        .into_iter()
        .collect();
    // The old map held the sites in the order they were met. The contract gives them in the order asked.
    let expected = sites.iter().filter_map(|site| {
        let read = read.get(site)?;
        Some(SiteReadings {
            site: site.clone(),
            referring_domains: reading(&read["referringDomains"]),
            monthly_visits: reading(&read["monthlyVisits"]),
        })
    });
    let same = |one: &SiteReading| (one.value.as_f64(), one.read_at, one.run);
    let numbers = |one: &SiteReadings| {
        let domains = one.referring_domains.as_ref().map(same);
        (
            one.site.clone(),
            domains,
            one.monthly_visits.as_ref().map(same),
        )
    };
    let expected: Vec<_> = expected.map(|one| numbers(&one)).collect();
    let found: Vec<_> = found.iter().map(numbers).collect();
    assert_eq!(found, expected, "{name}");
}

fn page_of(stored: &Value) -> CitedPage {
    let owner = match stored["owner"].as_str() {
        Some("project") => PageOwner::Project,
        Some("competitor") => PageOwner::Competitor,
        _ => PageOwner::Other,
    };
    let host = text(&stored["host"]);
    let evidence = &stored["evidence"];
    let position = evidence["observation"].as_u64().expect("a place");
    CitedPage {
        page_id: text(&stored["pageId"]),
        url: text(&stored["url"]),
        site: host.strip_prefix("www.").unwrap_or(&host).to_owned(),
        title: stored["title"].as_str().map(str::to_owned),
        citations: stored["citations"].as_u64().expect("a count"),
        question_count: stored["questionCount"].as_u64().expect("a count"),
        questions: listed(&stored["questions"]),
        engines: listed(&stored["engines"]),
        owner,
        competitor: stored["competitor"].as_str().map(str::to_owned),
        first_cited_at: moment(&stored["firstCitedAt"]),
        last_cited_at: moment(&stored["lastCitedAt"]),
        run: RunId(id(&evidence["runId"])),
        observation: u32::try_from(position).expect("a place"),
    }
}

/// The question of a step, or nothing when its values are refused before anything is asked of the runs. Reading them
/// is the work of the module that has the page.
fn pages_asked(step: &Value) -> Option<CitedPagesAsked> {
    let input = &step["input"];
    let of_others = step["read"] == "other-site-pages";
    let number = |name: &str, usual: u32| match input[name].as_str() {
        Some(written) => written.parse().ok(),
        None => Some(usual),
    };
    let owner = match input["owner"].as_str() {
        _ if of_others => Some(PageOwner::Other),
        Some("project") => Some(PageOwner::Project),
        Some("competitor") => Some(PageOwner::Competitor),
        Some("other") => Some(PageOwner::Other),
        Some(_) => return None,
        None => None,
    };
    let (days, limit) = if of_others { (365, 500) } else { (90, 50) };
    let asked = CitedPagesAsked {
        project: project(input),
        days: number("days", days)?,
        owner,
        competitor_sites: listed(&input["competitors"]),
        limit: number("limit", limit)?,
        offset: number("offset", 0)?,
        page_id: None,
    };
    Some(asked).filter(|asked| asked.limit > 0)
}

async fn cited_pages_hold(asked: &Asked, step: &Value, name: &str) {
    // A session of the old app in another time zone counted days by its own clock. Every session here is in UTC, which
    // the other steps record.
    if step["input"].get("zone").is_some() {
        return;
    }
    let Some(question) = pages_asked(step) else {
        assert!(
            step.get("error").is_some(),
            "{name}: only a refused step is passed over"
        );
        return;
    };
    let found = asked
        .data
        .cited_pages(&asked.call(&step["input"]), question)
        .await;
    let found = found.expect("an answer");
    if let Some(refusal) = step.get("error") {
        let problem = found.expect_err("refused");
        assert_eq!(
            json!([problem.status, problem.message]),
            json!([step["status"], refusal])
        );
        return;
    }
    let output = &step["output"];
    let of_others = output.is_array();
    let pages = if of_others { output } else { &output["pages"] };
    let expected: Vec<CitedPage> = pages
        .as_array()
        .expect("pages")
        .iter()
        .map(page_of)
        .collect();
    let found = match found {
        Ok(found) => found,
        // The old list of other sites answered nothing for a project of another workspace.
        Err(problem) => {
            assert_eq!((problem.status, expected.len()), (404, 0), "{name}");
            return;
        }
    };
    let runs = asked.place.runs(project(&step["input"]).0).await;
    for (place, (one, other)) in found.pages.iter().zip(&expected).enumerate() {
        let mut one = one.clone();
        if one.run != other.run {
            // Of two runs of one moment the old query named either.
            let at = |run: RunId| runs[&run.0].created_at;
            assert_eq!(at(one.run), at(other.run), "{name}, at {place}");
            one.run = other.run;
        }
        assert_eq!(&one, other, "{name}, at {place}");
    }
    assert_eq!(found.pages.len(), expected.len(), "{name}, the length");
    if !of_others {
        assert_eq!(json!(found.total), output["total"], "{name}, the total");
    }
}

async fn cited_page_holds(asked: &Asked, step: &Value, name: &str) {
    let input = &step["input"];
    let question = CitedPageAsked {
        project: project(input),
        page_id: text(&input["pageId"]),
    };
    let found = asked.data.cited_page(&asked.call(input), question).await;
    let found = found.expect("an answer");
    if step["error"] == "Project was not found." {
        assert_eq!(
            found,
            Err(Problem::not_found("Project was not found.")),
            "{name}"
        );
        return;
    }
    let expected = step["output"]["url"].as_str().map(str::to_owned);
    assert_eq!(found, Ok(expected), "{name}");
}

#[tokio::test]
async fn answers_fall_into_the_buckets_they_fell_into_before() {
    holds("rule-question-buckets", &["questions", "cited-pages"]).await;
}

#[tokio::test]
async fn a_question_counts_once_at_its_first_reading() {
    for file in [
        "old-answer-measurements",
        "rule-answer-selectors",
        "rule-first-capture",
        "rule-what-counts-as-an-answer",
    ] {
        holds(file, &["questions"]).await;
    }
}

#[tokio::test]
async fn cited_pages_answer_as_the_old_ones() {
    let reads = ["cited-pages", "cited-page-check", "other-site-pages"];
    holds("rule-cited-pages", &reads).await;
}

#[tokio::test]
async fn cited_sites_add_up_as_before() {
    holds("rule-cited-sites", &["cited-sites"]).await;
    let reads = ["questions", "cited-pages", "cited-sites"];
    holds("rule-hosts", &reads).await;
}

#[tokio::test]
async fn sites_read_as_they_were_read_before() {
    holds("rule-site-readings", &["site-readings"]).await;
    holds("rule-numbers", &["questions", "site-readings"]).await;
    holds(
        "old-destination-readings",
        &["site-readings", "cited-sites"],
    )
    .await;
}

#[tokio::test]
async fn the_research_of_two_thousand_runs_reads_as_before() {
    let reads = ["questions", "cited-pages", "cited-sites", "site-readings"];
    holds("seeded-2000-runs", &reads).await;
}

/// A reader that copies answers gets each of them once: also when the rows are made anew by other rules, and when a
/// run completes later than one that started after it.
#[tokio::test]
async fn an_answer_is_copied_once_whatever_happens_to_its_rows() {
    let mut asked = Asked::new().await;
    for step in recorded("old-answer-measurements") {
        asked.stored(&step).await;
    }
    let project = ProjectId(asked.place.first_project().await);
    let call = asked.call(&Value::Null);
    let after = |cursor: Option<String>| AnswersAfterAsked {
        project,
        cursor,
        limit: 3,
    };
    let mut copied = BTreeSet::new();
    let mut cursor = None;
    loop {
        let page = asked.data.answers_after(&call, after(cursor)).await;
        let page = page.expect("an answer").expect("a page");
        for answer in page.answers {
            let place = (answer.run, answer.position);
            assert!(copied.insert(place), "{place:?} is given twice");
        }
        asked.place.forget_rules(project.0).await;
        cursor = Some(page.cursor);
        if !page.more {
            break;
        }
    }
    let runs = asked.place.runs(project.0).await;
    let every = runs.values().flat_map(|run| {
        let answers = crate::figures::answers_of(run, "example.com").into_iter();
        answers.map(|answer| {
            (
                RunId(run.id),
                u32::try_from(answer.position).expect("a place"),
            )
        })
    });
    assert_eq!(
        copied,
        every.collect::<BTreeSet<_>>(),
        "every answer is copied"
    );

    let earliest = runs
        .values()
        .min_by_key(|run| run.created_at)
        .expect("a run");
    let late = run::Model {
        id: Uuid::from_u128(0xFEED),
        figures: 0,
        answers_order: None,
        ..earliest.clone()
    };
    let txn = asked.place.txn().await;
    let insert = run::Entity::insert(run::ActiveModel::from(late).reset_all());
    insert
        .exec_without_returning(txn.conn())
        .await
        .expect("the run is stored");
    txn.commit().await.expect("the run is kept");
    let page = asked.data.answers_after(&call, after(cursor)).await;
    let page = page.expect("an answer").expect("a page");
    let runs: BTreeSet<Uuid> = page.answers.iter().map(|answer| answer.run.0).collect();
    assert_eq!(runs, BTreeSet::from([Uuid::from_u128(0xFEED)]));
}

#[tokio::test]
async fn a_cursor_of_nobody_is_refused() {
    let mut asked = Asked::new().await;
    for step in recorded("rule-cited-sites") {
        asked.stored(&step).await;
    }
    let project = ProjectId(asked.place.first_project().await);
    for cursor in ["", "1", "1.", "a.b", "01.1", "1.2.3"] {
        let question = AnswersAfterAsked {
            project,
            cursor: Some(cursor.to_owned()),
            limit: 1,
        };
        let refused = asked
            .data
            .answers_after(&asked.call(&Value::Null), question)
            .await;
        assert_eq!(
            refused.expect_err("refused").code,
            "invalid_cursor",
            "{cursor}"
        );
    }
}
