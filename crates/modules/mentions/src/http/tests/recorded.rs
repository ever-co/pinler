// SPDX-License-Identifier: Apache-2.0
//! The recorded answers of the old server (`tests/golden/mentions/api-*.json`), asked again one after the other. What the
//! old server got from its research tables comes from the fakes of the research contracts, filled from the recording.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::Arc;

use axum::http::{Method, StatusCode};
use ever_pinler_auth::Grants;
use ever_pinler_core::principal::{Principal, Workspace};
use ever_pinler_db::Db;
use ever_pinler_db::testing::{NamedWorkspaces, TestDatabase};
use ever_pinler_module_api::Module as _;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_projects_api::testing::FakeProjects;
use ever_pinler_projects_api::{Project, ProjectId, Projects};
use ever_pinler_research_api::Research;
use ever_pinler_research_api::testing::FakeResearch;
use ever_pinler_research_data_api::ResearchData;
use ever_pinler_research_data_api::testing::FakeResearchData;
use ever_pinler_submissions_api::Submissions;
use ever_pinler_submissions_api::testing::{FakeSubmissions, made_up_profile};
use ever_pinler_test_utils::{CountedIds, TEST_NOW, operator_of, two_workspaces};
use serde_json::{Map, Value, json};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use url::Url;

use super::{project_id, projects, read, request};
use crate::MentionsModule;

/// The live answer route of the recording.
const LIVE_ROUTE: &str = "brave-answers";

/// Requests the research module answers: what a supplier takes, needs or refuses is its business.
const OF_THE_RESEARCH_MODULE: [&str; 5] = [
    "an answer route without its key",
    "an import route",
    "a provider without answers",
    "a disabled answer route",
    "tracking on a live answer route",
];

pub(super) fn recording(name: &str) -> Vec<Value> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/golden/mentions");
    let text = std::fs::read_to_string(folder.join(name)).expect("the recording");
    let file: Value = serde_json::from_str(&text).expect("the recording is JSON");
    file["cases"].as_array().cloned().expect("its cases")
}

fn moment(value: &Value) -> OffsetDateTime {
    let text = value.as_str().expect("a moment");
    OffsetDateTime::parse(text, &Rfc3339).expect("a moment")
}

/// The number in `<id:N>`.
fn placeholder(text: &str) -> Option<u64> {
    text.strip_prefix("<id:")?.strip_suffix('>')?.parse().ok()
}

/// Ids of the recording and what they are here. One that is not known yet is learned where it is first answered.
#[derive(Default)]
struct Ids(HashMap<u64, String>);

impl Ids {
    fn here(&self, count: u64) -> String {
        let known = self.0.get(&count).cloned();
        known.unwrap_or_else(|| project_id(count).uuid().to_string())
    }

    /// A text of the recording with every id as it is here.
    fn filled(&self, text: &str) -> String {
        let mut filled = String::new();
        let mut rest = text;
        while let Some(start) = rest.find("<id:") {
            let length = rest[start..].find('>').expect("the end of an id") + 1;
            let id = &rest[start..start + length];
            filled.push_str(&rest[..start]);
            filled.push_str(&self.here(placeholder(id).expect("a number")));
            rest = &rest[start + length..];
        }
        filled + rest
    }

    fn compare(&mut self, was: &Value, is: &Value, place: &str) -> Result<(), String> {
        let differs = || Err(format!("{place}: {was} was answered, now {is}"));
        match (was, is) {
            (Value::String(was), Value::String(is)) => {
                let Some(count) = placeholder(was) else {
                    return if was == is { Ok(()) } else { differs() };
                };
                let known = self.0.entry(count).or_insert_with(|| is.clone());
                if known == is { Ok(()) } else { differs() }
            }
            (Value::Number(was), Value::Number(is)) if was.as_f64() == is.as_f64() => Ok(()),
            (Value::Array(was), Value::Array(is)) if was.len() == is.len() => {
                for (index, (was, is)) in was.iter().zip(is).enumerate() {
                    self.compare(was, is, &format!("{place}[{index}]"))?;
                }
                Ok(())
            }
            (Value::Object(was), Value::Object(is)) if was.keys().eq(sorted_like(is, was)) => {
                for (name, was) in was {
                    self.compare(was, &is[name], &format!("{place}.{name}"))?;
                }
                Ok(())
            }
            _ if was == is => Ok(()),
            _ => differs(),
        }
    }
}

/// The names of an object in the order another object has them, so that only the names are compared.
fn sorted_like<'a>(is: &'a Map<String, Value>, was: &Map<String, Value>) -> Vec<&'a String> {
    let mut names: Vec<&String> = is.keys().collect();
    names.sort_by_key(|name| was.keys().position(|one| one == *name));
    names
}

/// A refusal says the same sentence. A body with several mistakes was refused with every rule of a member; now a member
/// is refused with the first rule it breaks, in the same words.
fn compare_refusal(was: &Value, is: &Value, place: &str) -> Result<(), String> {
    let said = is["message"].as_str().unwrap_or_default();
    let (fits, was) = match &was["message"] {
        Value::Array(sentences) => {
            let sentences: Vec<&str> = sentences.iter().filter_map(Value::as_str).collect();
            let all = sentences.join(", ");
            let several = sentences.len() > 1;
            (said == all || several && all.contains(said), all)
        }
        other => (Some(said) == other.as_str(), other.to_string()),
    };
    if fits && !said.is_empty() {
        return Ok(());
    }
    Err(format!("{place}: {was} was said, now {is}"))
}

/// The old server with its parts, as far as the recording needs them.
struct World {
    app: Db,
    /// Fails the test when a statement names no workspace.
    _statements: NamedWorkspaces,
    /// It stays until the test ends.
    _database: TestDatabase,
    people: [Workspace; 2],
    projects: Arc<FakeProjects>,
    submissions: Arc<FakeSubmissions>,
    research: Arc<FakeResearch>,
    /// The completed runs of keyword research.
    keyword_runs: Vec<Value>,
    /// The cited pages of project 1, by the days asked for.
    cited: BTreeMap<u64, Vec<Value>>,
    ids: Ids,
}

impl World {
    async fn new(cases: &[Value]) -> Self {
        let people = two_workspaces();
        let owners = [&people[0], &people[0], &people[0], &people[1]];
        let own: Vec<Value> = (1..)
            .zip(owners)
            .map(|(count, workspace)| json!({ "id": project_id(count), "workspace": workspace.id }))
            .collect();
        let research = json!({
            "now": "2026-01-05T09:00:00Z", "projects": own, "operations": [], "runs": [],
            "watches": [], "schedules": [], "actions": [], "briefs": [], "figures": {},
            "estimates": { LIVE_ROUTE: { "series": "0".repeat(64), "metered_runs": 1 } },
        });
        let research = FakeResearch::from_file(&research.to_string()).expect("the research");
        let database = TestDatabase::migrated(MentionsModule.migrations()).await;
        let (app, statements) = database.app_naming_workspaces().await;
        Self {
            app,
            _statements: statements,
            _database: database,
            people,
            projects: projects(),
            submissions: Arc::default(),
            research: Arc::new(research),
            keyword_runs: Vec::new(),
            cited: cited_pages(cases),
            ids: Ids::default(),
        }
    }

    fn workspace(&self, name: &str) -> &Workspace {
        match name {
            "alpha" => &self.people[0],
            _ => &self.people[1],
        }
    }

    /// Every other module as it was at a moment, for a question about the cited pages of so many days.
    fn host(&self, now: OffsetDateTime, days: u64) -> TestHost {
        let own = [1, 2, 3].map(|count| {
            json!({ "id": project_id(count), "workspace": self.people[0].id, "domain": "chairbook.example.com" })
        });
        let pages = self.cited.get(&days).cloned().unwrap_or_default();
        let data = json!({
            "now": now.format(&Rfc3339).expect("a moment"), "projects": own,
            "runs": self.keyword_runs,
            "cited_pages": { (project_id(1).uuid().to_string()): pages },
        });
        let data = FakeResearchData::from_file(&data.to_string()).expect("the research data");
        self.research.set_now(now);
        let pages =
            include_str!("../../../../../../tests/golden/mentions/api-pages.exchanges.json");
        let host = TestHost::new(self.app.clone())
            .offer::<dyn Projects>(self.projects.clone())
            .offer::<dyn Submissions>(self.submissions.clone())
            .offer::<dyn Research>(self.research.clone())
            .offer::<dyn ResearchData>(Arc::new(data))
            .outbound(Arc::new(Recorded::from_files(&[pages]).refuse_unfitted()));
        host.clock().advance(now - TEST_NOW);
        host
    }

    fn add_project(&mut self, input: &Value, answer: &Value) {
        let count = answer["id"].as_str().and_then(placeholder).expect("its id");
        let text = |name: &str| answer[name].as_str().expect("a text").to_owned();
        let workspace = self
            .workspace(input["as"].as_str().expect("a workspace"))
            .id;
        let id = project_id(count);
        self.projects.add(Project {
            id,
            workspace_id: workspace,
            name: text("name"),
            domain: text("domain"),
            market: text("market"),
            language: text("language"),
            created_at: moment(&answer["createdAt"]),
        });
        self.submissions.add_project(workspace, id);
    }

    fn add_profile(&self, answer: &Value) {
        let count = answer["projectId"].as_str().and_then(placeholder);
        let project = project_id(count.expect("its project"));
        let mut profile = made_up_profile(project);
        profile.name = answer["name"].as_str().expect("a name").to_owned();
        profile.kind = serde_json::from_value(answer["kind"].clone()).expect("a kind");
        profile.website_url = None;
        profile.repository_url = None;
        profile.categories =
            serde_json::from_value(answer["categories"].clone()).expect("categories");
        self.submissions.add_profile(self.people[0].id, profile);
    }

    /// The keywords of `tests/record/mentions/api-questions.mjs`, which writes them straight into the old tables.
    fn add_keywords(&mut self, case: &Value) {
        let count = case["output"]["id"].as_str().and_then(placeholder);
        let count = count.expect("the id of the run");
        let is_french = case["input"][0]["name"] == "keyword research in French";
        let (project, found): (u64, &[(&str, u32, u32)]) = if is_french {
            let found = &[
                ("logiciel de réservation salon", 300, 20),
                ("comment réduire les absences", 120, 10),
            ];
            (2, found)
        } else {
            let found = &[
                ("salon booking software", 1300, 40),
                ("how to reduce salon no-shows", 480, 10),
                ("chairbook pricing", 90, 5),
                ("best barber POS", 210, 30),
                ("  salon   booking software ", 900, 20),
                ("top 10 nail apps", 140, 25),
            ];
            (1, found)
        };
        let at = &case["input"][0]["at"];
        let findings = found.iter().map(|(label, volume, difficulty)| {
            let details = json!({ "difficulty": difficulty, "intent": "commercial" });
            json!({ "kind": "keyword", "label": label, "value": volume, "details": details })
        });
        let mut run = serde_json::to_value(a_run(project_id(project), count)).expect("a run");
        run["observations"] = findings.collect();
        run["created_at"] = at.clone();
        run["completed_at"] = at.clone();
        self.keyword_runs.push(run);
    }

    /// Brings about what a case of the recording only set up.
    async fn set_up(&mut self, case: &Value) {
        let input = &case["input"][0];
        let answer = &case["output"]["body"];
        match case["setup"].as_str().unwrap_or_default() {
            "a project" => self.add_project(input, answer),
            "a product profile" => self.add_profile(answer),
            "a completed keyword run" => self.add_keywords(case),
            "a watch" => {
                let values = input["body"]["input"].as_object().cloned();
                let project = project_id(1);
                let values = values.expect("its values");
                let watch = self.research.add_watch(project, LIVE_ROUTE, values);
                let count = answer["id"].as_str().and_then(placeholder).expect("an id");
                self.ids.0.insert(count, watch.uuid().to_string());
            }
            "two confirms sent together" => self.confirm_twice(input, &case["output"]).await,
            _ if input["path"]
                .as_str()
                .is_some_and(|path| path.contains("buyer-questions")) =>
            {
                self.ask(case).await.expect("the setup");
            }
            // The key and the switch of a supplier and the captured answers are the research module's.
            _ => {}
        }
    }

    async fn confirm_twice(&self, input: &Value, was: &Value) {
        let host = self.host(moment(&input["at"]), 90);
        let caller = operator_of(&self.people[0]);
        let path = format!(
            "/v1/projects/{}/buyer-questions/track",
            project_id(2).uuid()
        );
        let body = json!({
            "providerId": LIVE_ROUTE, "intervalMinutes": 20160, "confirm": true, "revision": 2
        });
        let confirm = async || {
            let request = request(Method::POST, &path, Some(body.to_string()));
            let (status, answer) =
                read(host.send(&MentionsModule, Some(&caller), request).await).await;
            assert_eq!(status, StatusCode::OK, "{answer}");
            [
                answer["tracked"].as_array().map_or_default(Vec::len),
                usize::try_from(answer["alreadyTracked"].as_u64().unwrap_or_default())
                    .expect("a count"),
            ]
        };
        let (one, other) = tokio::join!(confirm(), confirm());
        let mut both = [one, other];
        both.sort_unstable();
        assert_eq!(
            json!({ "tracked": [both[0][0], both[1][0]], "alreadyTracked": [both[1][1], both[0][1]] }),
            *was,
            "one of the two schedules, the other finds it done"
        );
    }

    /// Asks what a case asked and compares the answer.
    async fn ask(&mut self, case: &Value) -> Result<(), String> {
        let input = &case["input"][0];
        let mut path = self.ids.filled(input["path"].as_str().expect("a path"));
        let query = query_of(&input["query"]);
        if !query.is_empty() {
            path = format!("{path}?{query}");
        }
        let body = match (&input["bodyText"], &input["body"]) {
            (Value::String(text), _) => Some(text.clone()),
            (_, Value::Null) => None,
            (_, body) => Some(self.ids.filled(&body.to_string())),
        };
        let method: Method = input["method"]
            .as_str()
            .unwrap_or("GET")
            .parse()
            .expect("one");
        let host = self.host(moment(&input["at"]), days_of(&path));
        let caller = input["as"]
            .as_str()
            .map(|name| operator_of(self.workspace(name)));
        let asked = request(method, &path, body);
        let (status, answer) = ask(&host, caller.as_ref(), asked).await;
        let place = input["name"].as_str().expect("a name");
        let was = &case["output"];
        if was["status"].as_u64() != Some(status.as_u16().into()) {
            return Err(format!(
                "{place}: {was} was answered, now {status} {answer}"
            ));
        }
        if status == StatusCode::UNAUTHORIZED {
            return Ok(());
        }
        if status.is_success() {
            return self.ids.compare(&was["body"], &answer, place);
        }
        compare_refusal(&was["body"], &answer, place)
    }

    async fn replay(&mut self, cases: &[Value]) -> Vec<String> {
        let mut differences = Vec::new();
        for case in cases {
            if case["setup"].is_string() {
                self.set_up(case).await;
                continue;
            }
            let name = case["input"][0]["name"].as_str().unwrap_or_default();
            if OF_THE_RESEARCH_MODULE.contains(&name) {
                continue;
            }
            if let Err(difference) = self.ask(case).await {
                differences.push(difference);
            }
        }
        differences
    }
}

/// Through the guard of the server, which refuses a request without a credential.
async fn ask(
    host: &TestHost,
    caller: Option<&Principal>,
    request: axum::http::Request<axum::body::Body>,
) -> (StatusCode, Value) {
    let grants = Grants::default();
    read(
        host.send_guarded(&MentionsModule, grants, caller, request)
            .await,
    )
    .await
}

fn query_of(query: &Value) -> String {
    match query {
        Value::String(query) => query.trim_start_matches('?').to_owned(),
        _ => String::new(),
    }
}

/// The days a question about cited pages asks for. A page is looked for among all of them.
fn days_of(path: &str) -> u64 {
    if path.ends_with("/check") {
        return 365;
    }
    let address = Url::parse("http://pinler.test").and_then(|base| base.join(path));
    let address = address.expect("an address");
    let days = address.query_pairs().find(|(name, _)| name == "days");
    let days = days.and_then(|(_, days)| days.parse().ok());
    days.unwrap_or(90)
}

/// The recorded lists as the research module would give them: the first whole list of each number of days.
fn cited_pages(cases: &[Value]) -> BTreeMap<u64, Vec<Value>> {
    let mut lists = BTreeMap::new();
    for case in cases {
        let answer = &case["output"]["body"];
        let query = query_of(&case["input"][0]["query"]);
        let is_part = ["limit", "offset", "owner=other", "owner=competitor"];
        let is_part = is_part.iter().any(|part| query.contains(part));
        let (Some(days), Some(pages)) = (answer["days"].as_u64(), answer["pages"].as_array())
        else {
            continue;
        };
        if !is_part {
            let pages = || pages.iter().map(cited_page).collect();
            lists.entry(days).or_insert_with(pages);
        }
    }
    lists
}

fn cited_page(page: &Value) -> Value {
    let host = page["host"].as_str().unwrap_or_default().to_lowercase();
    let run = page["evidence"]["runId"].as_str().and_then(placeholder);
    let run = project_id(run.expect("its run")).uuid();
    let mut cited = json!({
        "page_id": page["pageId"], "url": page["url"],
        "site": host.strip_prefix("www.").unwrap_or(&host),
        "citations": page["citations"], "question_count": page["questionCount"],
        "questions": page["questions"], "engines": page["engines"], "owner": page["owner"],
        "first_cited_at": page["firstCitedAt"], "last_cited_at": page["lastCitedAt"],
        "run": run, "observation": page["evidence"]["observation"],
    });
    for name in ["title", "competitor"] {
        if !page[name].is_null() {
            cited[name] = page[name].clone();
        }
    }
    cited
}

/// A completed run of keyword research with the id of the recording.
fn a_run(project: ProjectId, count: u64) -> ever_pinler_research_data_api::Run {
    let sample: Value = serde_json::from_str(ever_pinler_research_data_api::testing::SAMPLE)
        .expect("the sample of the contract");
    let run = sample["runs"][0].clone();
    let mut run: ever_pinler_research_data_api::Run =
        serde_json::from_value(run).expect("a run of the sample");
    run.id = CountedIds::nth(0x9000 + count).into();
    run.project = project;
    run.capability = "keywords".to_owned();
    run.status = ever_pinler_research_data_api::RunStatus::Completed;
    run
}

#[tokio::test]
async fn buyer_questions_are_answered_as_the_old_server_answered_them() {
    let cases = recording("api-buyer-questions.json");
    let mut world = World::new(&cases).await;
    let differences = world.replay(&cases).await;
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

#[tokio::test]
async fn cited_pages_are_answered_as_the_old_server_answered_them() {
    let cases = recording("api-cited-pages.json");
    let mut world = World::new(&cases).await;
    let differences = world.replay(&cases).await;
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}
