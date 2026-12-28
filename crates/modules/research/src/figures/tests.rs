// SPDX-License-Identifier: Apache-2.0
//! The figures against what the old app answered from the same runs (`tests/golden/research/`), and what a new version
//! of the rules does with rows of an older one.
//!
//! The old database computed every figure from the findings when it was asked. The recorded answers name the key a
//! capture is recognized by; the rows keep a hash of it, so the tests compare which readings share one.

mod speed;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use ever_pinler_core::clock::Clock as _;
use ever_pinler_core::principal::{Principal, Workspace};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_db::testing::{NamedWorkspaces, TestDatabase};
use ever_pinler_identity_api::testing::FakeIdentity;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_module_api::{Module as _, ModuleContext};
use ever_pinler_projects_api::testing::FakeProjects;
use ever_pinler_projects_api::{Project, ProjectId, Projects};
use ever_pinler_test_utils::{TEST_NOW, operator_of, two_workspaces};
use sea_orm::ActiveValue::Set;
use sea_orm::sea_query::Expr;
use sea_orm::{
    ActiveModelTrait as _, ColumnTrait as _, EntityTrait as _, QueryFilter as _, QuerySelect as _,
};
use serde::Deserialize;
use serde_json::{Value, json};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use time::macros::datetime;
use uuid::Uuid;

use super::answers::{Answer, answers_of};
use super::authority::{self, Change};
use super::{Of, Window, catch_up, overview, remove};
use crate::ResearchModule;
use crate::tables::run::{self, Status};
use crate::tables::{action, answer, answer_source, authority_reading};

/// The moment the recorded answers were made at.
const RECORDED: OffsetDateTime = datetime!(2026-06-15 12:00 UTC);
/// The workspace of the recorded projects.
pub(crate) const TENANT: &str = "g24";
/// A domain for rows whose figures ask nothing of it.
const DOMAIN: &str = "example.com";

pub(crate) fn recorded(name: &str) -> Vec<Value> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/golden/research");
    let text = std::fs::read_to_string(folder.join(format!("{name}.json"))).expect("a file");
    let file: Value = serde_json::from_str(&text).expect("json");
    file["steps"].as_array().expect("steps").clone()
}

pub(crate) fn moment(value: &Value) -> OffsetDateTime {
    let written = value.as_str().expect("a moment");
    let Some(before) = written.strip_suffix(" BC") else {
        return OffsetDateTime::parse(written, &Rfc3339).expect("a moment");
    };
    // The old database counted no year zero: 1 BC is the year before 1.
    let moment = OffsetDateTime::parse(before, &Rfc3339).expect("a moment");
    moment.replace_year(1 - moment.year()).expect("a year")
}

pub(crate) fn moment_or_none(value: Option<&Value>) -> Option<OffsetDateTime> {
    value.filter(|value| !value.is_null()).map(moment)
}

pub(crate) fn id(value: &Value) -> Uuid {
    value.as_str().expect("an id").parse().expect("an id")
}

pub(crate) fn text(value: &Value) -> String {
    value.as_str().expect("a text").to_owned()
}

fn run_of(workspace: &Workspace, stored: &Value) -> run::Model {
    let observations = match stored["observationsText"].as_str() {
        Some(written) => serde_json::from_str(written).expect("json"),
        None => stored["observations"].clone(),
    };
    let status = match stored["status"].as_str() {
        Some("queued") => Status::Queued,
        Some("running") => Status::Running,
        Some("failed") => Status::Failed,
        _ => Status::Completed,
    };
    run::Model {
        workspace_id: workspace.id.0,
        id: id(&stored["id"]),
        project_id: id(&stored["projectId"]),
        schedule_id: None,
        request_key: None,
        provider_id: text(&stored["providerId"]),
        capability: text(&stored["capability"]),
        input: stored["input"].clone(),
        series: text(&stored["series"]),
        status,
        error: None,
        observations,
        recommendations: json!([]),
        cost: None,
        created_at: moment(&stored["createdAt"]),
        started_at: None,
        completed_at: moment_or_none(stored.get("completedAt")),
        figures: 0,
        answers_order: None,
    }
}

/// A made-up workspace with the projects and runs a recorded file stores.
pub(crate) struct Recorded {
    database: TestDatabase,
    _statements: NamedWorkspaces,
    pub(crate) host: TestHost,
    projects: FakeProjects,
    workspaces: [Workspace; 2],
}

impl Recorded {
    pub(crate) async fn new() -> Self {
        let database = TestDatabase::migrated(ResearchModule.migrations()).await;
        let projects = FakeProjects::new(Arc::new(FakeIdentity::new()));
        let (app, statements) = database.app_naming_workspaces().await;
        let host = TestHost::new(app).offer::<dyn Projects>(Arc::new(projects.clone()));
        host.clock().advance(RECORDED - TEST_NOW);
        Self {
            database,
            _statements: statements,
            host,
            projects,
            workspaces: two_workspaces(),
        }
    }

    pub(crate) fn workspace(&self, tenant: &str) -> &Workspace {
        let [own, other] = &self.workspaces;
        if tenant == TENANT { own } else { other }
    }

    fn owner(&self) -> Principal {
        operator_of(self.workspace(TENANT))
    }

    fn context(&self) -> ModuleContext {
        self.host.context(&ResearchModule)
    }

    pub(crate) async fn txn(&self) -> TenantTxn {
        let scope = TenantScope::of(&self.owner());
        self.context().txn(&scope).await.expect("a transaction")
    }

    /// Stores what a step names, or says that it is a question.
    pub(crate) async fn stored(&self, step: &Value) -> bool {
        let listed = |name: &str| step[name].as_array().cloned().unwrap_or_default();
        for project in listed("projects") {
            self.projects.add(Project {
                id: ProjectId(id(&project["id"])),
                workspace_id: self.workspace(&text(&project["tenant"])).id,
                name: text(&project["name"]),
                domain: text(&project["domain"]),
                market: text(&project["market"]),
                language: text(&project["language"]),
                created_at: RECORDED,
            });
        }
        let txn = self.txn().await;
        let runs = listed("runs");
        for batch in runs.chunks(500) {
            let rows = batch.iter().map(|one| run_of(self.workspace(TENANT), one));
            let rows = rows.map(|row| run::ActiveModel::from(row).reset_all());
            let insert = run::Entity::insert_many(rows);
            insert
                .exec_without_returning(txn.conn())
                .await
                .expect("runs are stored");
        }
        for one in listed("actions") {
            self.store_action(&txn, &one).await;
        }
        // No operation removes a run alone. The old test did, to see the figures counted again.
        let removed: Vec<Uuid> = listed("remove").iter().map(id).collect();
        if !removed.is_empty() {
            remove(&txn, &removed).await.expect("its rows are removed");
            let runs = run::Entity::delete_many()
                .filter(run::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
                .filter(run::Column::Id.is_in(removed));
            runs.exec(txn.conn()).await.expect("a run is removed");
        }
        txn.commit().await.expect("the step is kept");
        step.get("read").is_none()
    }

    async fn store_action(&self, txn: &TenantTxn, one: &Value) {
        let row = action::ActiveModel {
            workspace_id: Set(self.workspace(TENANT).id.0),
            id: Set(id(&one["id"])),
            project_id: Set(id(&one["projectId"])),
            run_id: Set(id(&one["runId"])),
            ordinal: Set(one["ordinal"]
                .as_i64()
                .expect("a place")
                .try_into()
                .expect("a place")),
            title: Set(text(&one["title"])),
            reason: Set(text(&one["reason"])),
            evidence: Set(one["evidence"].clone()),
            status: Set(text(&one["status"])),
            priority: Set("medium".to_owned()),
            created_at: Set(moment(&one["createdAt"])),
            updated_at: Set(moment(&one["createdAt"])),
            ..Default::default()
        };
        let insert = action::Entity::insert(row);
        insert
            .exec_without_returning(txn.conn())
            .await
            .expect("an action is stored");
    }

    /// What the operation answers for the workspace and the days of a step.
    async fn dashboard(&self, input: &Value) -> (StatusCode, Value) {
        let days = input["days"].as_str().map(encoded);
        let days = days.map_or_default(|days| format!("?days={days}"));
        self.reads(input, &format!("dashboard{days}")).await
    }

    /// What the comparison answers for the workspace and the windows of a step.
    async fn cohorts(&self, input: &Value) -> (StatusCode, Value) {
        let query = input["query"].as_object().expect("a query").iter();
        let query = query.map(|(name, value)| format!("{name}={}", encoded(&text(value))));
        let query: Vec<String> = query.collect();
        let path = format!("answer-cohorts?{}", query.join("&"));
        self.reads(input, &path).await
    }

    /// What a page of the project of a step answers its workspace.
    async fn reads(&self, input: &Value, page: &str) -> (StatusCode, Value) {
        let project = text(&input["projectId"]);
        let path = format!("/v1/projects/{project}/{page}");
        let request = Request::builder()
            .uri(path)
            .body(Body::empty())
            .expect("a request");
        let caller = operator_of(self.workspace(&text(&input["tenant"])));
        let answer = self
            .host
            .send(&ResearchModule, Some(&caller), request)
            .await;
        let status = answer.status();
        let body = to_bytes(answer.into_body(), 10_000_000)
            .await
            .expect("a body");
        (status, serde_json::from_slice(&body).expect("json"))
    }

    /// The figures of a project, read as the operation reads them.
    async fn figures(&self, project: Uuid, domain: &str, days: i32) -> Value {
        let txn = self.txn().await;
        let of = Of { project, domain };
        catch_up(&self.context(), &txn, of)
            .await
            .expect("the rows are made");
        let window = Window::of(days, self.host.clock().now());
        let view = overview::read(&txn, project, domain, window)
            .await
            .expect("figures");
        txn.commit().await.expect("the rows are kept");
        serde_json::to_value(view).expect("json")
    }

    /// The completed runs of a project, by id.
    pub(crate) async fn runs(&self, project: Uuid) -> HashMap<Uuid, run::Model> {
        let txn = self.txn().await;
        let runs = run::Entity::find()
            .filter(run::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
            .filter(run::Column::ProjectId.eq(project))
            .filter(run::Column::Status.eq(Status::Completed));
        let runs = runs.all(txn.conn()).await.expect("runs");
        runs.into_iter().map(|run| (run.id, run)).collect()
    }

    /// The answers that are the first reading of their capture.
    async fn firsts(&self, project: Uuid) -> BTreeSet<(Uuid, i32)> {
        let txn = self.txn().await;
        let of = Of {
            project,
            domain: DOMAIN,
        };
        catch_up(&self.context(), &txn, of)
            .await
            .expect("the rows are made");
        let firsts = overview::first_answers(&txn, project).select_only();
        let firsts = firsts
            .column(answer::Column::RunId)
            .column(answer::Column::Position);
        let rows = firsts.into_tuple().all(txn.conn()).await.expect("answers");
        txn.commit().await.expect("the rows are kept");
        rows.into_iter().collect()
    }
}

fn encoded(text: &str) -> String {
    url::form_urlencoded::byte_serialize(text.as_bytes()).collect()
}

/// Asks what the steps of a file ask and compares each answer.
async fn holds(file: &str, reads: &[&str]) {
    let place = Recorded::new().await;
    let mut asked = 0;
    for step in recorded(file) {
        if place.stored(&step).await {
            continue;
        }
        let kind = text(&step["read"]);
        if !reads.contains(&kind.as_str()) {
            continue;
        }
        asked += 1;
        let name = format!("{file}: {kind} {} {}", step["name"], step["input"]);
        let input = &step["input"];
        match kind.as_str() {
            "dashboard" => {
                let answer = place.dashboard(input).await;
                answer_holds(answer, &step, &name);
            }
            "cohorts" => {
                let answer = place.cohorts(input).await;
                answer_holds(answer, &step, &name);
            }
            "ranks" => {
                let days = input["days"]
                    .as_i64()
                    .expect("days")
                    .try_into()
                    .expect("days");
                let figures = place
                    .figures(id(&input["projectId"]), "example.com", days)
                    .await;
                same(&figures["organicRanks"], &step["output"], &name);
            }
            "authority" => {
                let domain = text(&input["domain"]);
                let figures = place.figures(id(&input["projectId"]), &domain, 30).await;
                same(&figures["authority"], &step["output"], &name);
            }
            _ => answers_hold(&place, &step, &name).await,
        }
    }
    assert!(asked > 0, "{file} asks nothing of these");
}

/// The first part of two answers that differs, so a failure names it and not a page of JSON.
fn same(found: &Value, expected: &Value, name: &str) {
    if let (Value::Array(found), Value::Array(expected)) = (found, expected) {
        for (place, (one, other)) in found.iter().zip(expected).enumerate() {
            assert_eq!(one, other, "{name}, at {place}");
        }
        assert_eq!(found.len(), expected.len(), "{name}, the length");
    }
    assert_eq!(found, expected, "{name}");
}

fn answer_holds((status, answer): (StatusCode, Value), step: &Value, name: &str) {
    if let Some(refusal) = step.get("error") {
        assert_eq!(answer["message"], *refusal, "{name}");
        assert_eq!(json!(status.as_u16()), step["status"], "{name}");
        return;
    }
    assert_eq!(status, StatusCode::OK, "{name}: {answer}");
    for (part, expected) in step["output"].as_object().expect("an answer") {
        same(&answer[part], expected, &format!("{name}, {part}"));
    }
    let parts = |value: &Value| value.as_object().map(serde_json::Map::len);
    assert_eq!(parts(&answer), parts(&step["output"]), "{name}");
}

/// An answer as the old app measured it.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Measured {
    run_id: Uuid,
    ordinal: i32,
    returned: bool,
    selectors: BTreeMap<String, Value>,
    sample_key: String,
    occurrence: i64,
    captured: Option<String>,
    first: bool,
    mentioned: Option<bool>,
    cited: Option<bool>,
    source_hosts: Option<Vec<String>>,
}

/// Times the old database read in its own way: a zone or a clock that is no clock, and an era. They have no meaning a
/// person would give them, so the figures take the start of the run instead.
const READ_BY_CHANCE: [&str; 6] = [
    "2026-06-10T-00:00",
    "2026-06-10T-05:30",
    "2026-06-10T-12:00",
    "2026-06-10T08:00:00 BC Z",
    "2026-06-10T08:00:00 GMT+01:00",
    "2026-06-10TT08:00:00Z",
];

async fn answers_hold(place: &Recorded, step: &Value, name: &str) {
    let project = id(&step["input"]["projectId"]);
    let (runs, firsts) = (place.runs(project).await, place.firsts(project).await);
    let expected: Vec<Measured> = serde_json::from_value(step["output"].clone()).expect("answers");
    let mut found: HashMap<(Uuid, i32), Answer> = HashMap::new();
    for run in runs.values() {
        let answers = answers_of(run, DOMAIN).into_iter();
        found.extend(answers.map(|answer| ((run.id, answer.position + 1), answer)));
    }
    let mut keys = HashMap::new();
    let mut by_chance = BTreeSet::new();
    for one in &expected {
        let place = (one.run_id, one.ordinal);
        let answer = found.remove(&place);
        let answer = answer.unwrap_or_else(|| panic!("{name}: {place:?} is no answer"));
        let run = &runs[&one.run_id];
        let details =
            &run.observations[usize::try_from(answer.position).expect("a place")]["details"];
        let what = format!("{name}, {place:?}, {details}");
        if one.captured.is_some() && answer.captured_at.is_none() {
            by_chance.insert(details["observedAt"].to_string());
            continue;
        }
        let captured = one.captured.as_deref().map(|text| moment(&json!(text)));
        assert_eq!(answer.captured_at, captured, "{what}");
        assert_eq!(answer.returned, one.returned, "{what}");
        let mut asked = serde_json::to_value(&answer.asked).expect("json");
        asked["providerId"] = json!(run.provider_id);
        asked["series"] = json!(run.series);
        assert_eq!(asked, json!(one.selectors), "{what}");
        let is_first = firsts.contains(&(run.id, answer.position));
        assert_eq!(is_first, one.first, "{what}");
        let capture = json!([one.selectors, one.sample_key, one.occurrence]).to_string();
        let key = keys
            .entry(capture)
            .or_insert_with(|| answer.capture_key.clone());
        assert_eq!(*key, answer.capture_key, "{what}");
        // The old database measured a capture at its first reading alone.
        if !one.first {
            continue;
        }
        assert_eq!(answer.mentioned, one.mentioned, "{what}");
        assert_eq!(answer.cited, one.cited, "{what}");
        let sorted = |mut hosts: Vec<String>| {
            hosts.sort_unstable();
            hosts
        };
        let hosts = one.source_hosts.clone().unwrap_or_default();
        assert_eq!(sorted(answer.hosts), sorted(hosts), "{what}");
    }
    assert!(
        found.is_empty(),
        "{name}: these are no answers: {:?}",
        found.keys()
    );
    let distinct: BTreeSet<_> = keys.values().collect();
    assert_eq!(
        distinct.len(),
        keys.len(),
        "{name}: two captures share a key"
    );
    let known = READ_BY_CHANCE.map(|text| json!(text).to_string());
    let unknown: Vec<_> = by_chance
        .iter()
        .filter(|text| !known.contains(text))
        .collect();
    assert!(unknown.is_empty(), "{name}: {unknown:?} are times");
}

/// The cases of a file, as they were recorded.
pub(crate) fn cases_of(file: &str) -> Vec<Value> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/golden/research");
    let text = std::fs::read_to_string(folder.join(format!("{file}.json"))).expect("a file");
    let file: Value = serde_json::from_str(&text).expect("json");
    file["cases"].as_array().expect("cases").clone()
}

/// The cases of a file with the values a function got and what it answered.
fn cases(file: &str) -> Vec<(String, Vec<Value>, Value)> {
    cases_of(file)
        .iter()
        .map(|case| {
            let input = case["input"].as_array().expect("an input").clone();
            (text_or_none(&case["name"]), input, case["output"].clone())
        })
        .collect()
}

fn text_or_none(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

fn reading_of(value: &Value) -> authority_reading::Model {
    let scale = |place: usize| value["rankScale"][place].as_f64();
    authority_reading::Model {
        workspace_id: Uuid::nil(),
        id: Uuid::nil(),
        project_id: Uuid::nil(),
        run_id: Uuid::nil(),
        provider_id: text_or_none(&value["providerId"]),
        site: String::new(),
        measured_at: RECORDED,
        rank: value["rank"].as_f64(),
        scale_low: scale(0),
        scale_high: scale(1),
        referring_domains: value["referringDomains"].as_f64(),
    }
}

#[test]
fn the_site_of_a_project_is_the_name_a_supplier_measures() {
    for (name, input, output) in cases("project-site") {
        let site = authority::site_of(input[0].as_str().expect("a domain"));
        assert_eq!(json!(site), output, "{name}");
    }
}

#[test]
fn a_reading_takes_the_first_finding_of_each_metric() {
    let [acme, _] = two_workspaces();
    for (name, input, output) in cases("authority-reading") {
        let [stored, site] = input.as_slice() else {
            panic!("{name}: a run and a site");
        };
        let run = run_of(
            &acme,
            &json!({
                "id": Uuid::nil(), "projectId": Uuid::nil(), "providerId": stored["providerId"],
                "capability": "backlinks", "series": "", "status": "completed", "input": {},
                "createdAt": stored["createdAt"], "observations": stored["observations"],
            }),
        );
        let mut readings = authority::readings_of(&run).into_iter();
        let reading = readings.find(|reading| json!(reading.site) == *site);
        let expected = reading_of(&output);
        let found = reading.map(|reading| (reading.rank, reading.scale, reading.referring_domains));
        let scale = expected.scale_low.zip(expected.scale_high);
        let wanted = (expected.rank, scale, expected.referring_domains);
        // The old function read a run that says nothing of the site too, as a reading of nothing. No page asked it to.
        assert_eq!(found.unwrap_or_default(), wanted, "{name}");
    }
}

#[test]
fn two_readings_differ_only_where_they_can_be_compared() {
    for (name, input, output) in cases("authority-change") {
        let change = Change::between(&reading_of(&input[0]), &reading_of(&input[1]));
        assert_eq!(change.rank, output["rank"].as_f64(), "{name}");
        assert_eq!(
            change.referring_domains,
            output["referringDomains"].as_f64(),
            "{name}"
        );
    }
}

#[tokio::test]
async fn two_windows_compare_as_the_old_app_compared_them() {
    holds("old-answer-cohorts", &["answers", "cohorts"]).await;
    holds("rule-compared-groups", &["cohorts"]).await;
    holds("rule-first-capture", &["cohorts"]).await;
}

#[tokio::test]
async fn an_overview_answers_as_the_old_one() {
    holds("rule-overview", &["dashboard"]).await;
}

#[tokio::test]
async fn a_capture_counts_once_at_its_first_reading() {
    holds("rule-first-capture", &["answers", "dashboard"]).await;
}

#[tokio::test]
async fn hosts_are_counted_by_their_links() {
    holds("rule-hosts", &["answers", "dashboard"]).await;
}

#[tokio::test]
async fn an_answer_is_mentioned_or_cited_only_when_that_was_measured() {
    holds("rule-mentioned-and-cited", &["answers", "dashboard"]).await;
}

#[tokio::test]
async fn what_counts_as_an_answer_is_what_counted_before() {
    holds("rule-what-counts-as-an-answer", &["answers"]).await;
}

#[tokio::test]
async fn an_answer_keeps_the_context_its_supplier_stated() {
    holds("rule-answer-selectors", &["answers"]).await;
}

#[tokio::test]
async fn a_context_an_older_collector_copied_is_no_statement() {
    holds("rule-older-collectors", &["answers"]).await;
}

#[tokio::test]
async fn a_capture_is_dated_by_its_supplier() {
    holds("rule-capture-times", &["answers"]).await;
}

#[tokio::test]
async fn a_number_written_another_way_is_the_same_number() {
    holds("rule-numbers", &["answers"]).await;
}

#[tokio::test]
async fn positions_answer_as_the_old_ones() {
    holds("rule-ranks", &["ranks"]).await;
    holds("old-rank-dashboard", &["ranks", "dashboard"]).await;
}

#[tokio::test]
async fn answers_measure_as_the_old_test_checked() {
    holds("old-answer-measurements", &["answers", "dashboard"]).await;
}

#[tokio::test]
async fn the_authority_of_a_site_reads_as_the_old_one() {
    holds("rule-site-authority", &["authority"]).await;
    holds("old-site-authority", &["authority", "dashboard"]).await;
}

#[tokio::test]
async fn two_thousand_runs_add_up_as_before() {
    let reads = ["answers", "authority", "cohorts", "dashboard", "ranks"];
    holds("seeded-2000-runs", &reads).await;
}

/// The old database made the figures anew each time. Rows are made once, and again when the rules change.
#[tokio::test]
async fn rows_are_made_once_and_again_by_new_rules() {
    let place = Recorded::new().await;
    for step in recorded("old-answer-measurements") {
        place.stored(&step).await;
    }
    let project = place.first_project().await;
    let before = place.figures(project, "example.com", 30).await;
    let kept = place.row_ids(project).await;
    assert!(!kept.is_empty());
    assert_eq!(place.figures(project, "example.com", 30).await, before);
    assert_eq!(
        place.row_ids(project).await,
        kept,
        "a second reader makes none"
    );
    place.forget_rules(project).await;
    assert_eq!(place.figures(project, "example.com", 30).await, before);
    let made = place.row_ids(project).await;
    assert_eq!(made.len(), kept.len(), "the rows of the old rules are gone");
    assert!(made.is_disjoint(&kept), "the rows are new");
}

impl Recorded {
    pub(crate) async fn first_project(&self) -> Uuid {
        let txn = self.txn().await;
        let run =
            run::Entity::find().filter(run::Column::WorkspaceId.eq(txn.scope().workspace().uuid()));
        let run = run.one(txn.conn()).await.expect("runs");
        run.expect("a run").project_id
    }

    async fn row_ids(&self, project: Uuid) -> BTreeSet<Uuid> {
        let txn = self.txn().await;
        let answers = answer::Entity::find()
            .filter(answer::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
            .filter(answer::Column::ProjectId.eq(project));
        let answers = answers.all(txn.conn()).await.expect("answers");
        let sources = answer_source::Entity::find()
            .filter(answer_source::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
            .filter(answer_source::Column::ProjectId.eq(project));
        let sources = sources.all(txn.conn()).await.expect("links");
        let answers = answers.into_iter().map(|row| row.id);
        answers
            .chain(sources.into_iter().map(|row| row.id))
            .collect()
    }

    /// Leaves the runs as rules older than any left them.
    pub(crate) async fn forget_rules(&self, project: Uuid) {
        let txn = self.txn().await;
        let runs = run::Entity::update_many()
            .col_expr(run::Column::Figures, Expr::value(0))
            .filter(run::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
            .filter(run::Column::ProjectId.eq(project));
        runs.exec(txn.conn()).await.expect("the runs change");
        txn.commit().await.expect("the change is kept");
    }
}
