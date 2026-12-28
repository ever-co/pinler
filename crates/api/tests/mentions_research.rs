// SPDX-License-Identifier: Apache-2.0
//! Mentions and research as one server has them, over one database: buyer questions asked on a schedule, the pages the
//! answers cite, and the way from such a page to a mention on it. No answer route and no site outside the test is asked.
#![cfg(all(feature = "mentions", feature = "research"))]
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

mod agent;
#[path = "mentions_research/tools.rs"]
mod tools;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode, header};
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, Nothing};
use ever_pinler_core::name::PartId;
use ever_pinler_core::principal::{Caller, Principal};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_core::secret::Secret;
use ever_pinler_db::TenantTxn;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_identity_api::testing::FakeIdentity;
use ever_pinler_mod_mentions::MentionsModule;
use ever_pinler_mod_research::ResearchModule;
use ever_pinler_model_api::ModelChat;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_module_api::{Module, PartRefusal, PartView, Parts, Unavailable};
use ever_pinler_plugin_api::outbound::{
    Bytes, HttpAnswer, HttpRequest, HttpStream, Outbound, OutboundError, Reason,
};
use ever_pinler_plugin_api::plugin::Plugin as _;
use ever_pinler_plugin_model_fake::FakeModel;
use ever_pinler_plugin_research_fake::ResearchFake;
use ever_pinler_projects_api::testing::FakeProjects;
use ever_pinler_projects_api::{Project, ProjectId, Projects};
use ever_pinler_research_api::Research;
use ever_pinler_research_data_api::ResearchData;
use ever_pinler_research_provider_api::{
    KeywordOverview, KeywordOverviewRequest, Plan, ResearchProvider, RunRequest, RunResult,
    ServedRun,
};
use ever_pinler_submissions_api::Submissions;
use ever_pinler_submissions_api::testing::{FakeSubmissions, made_up_profile};
use ever_pinler_test_utils::{TEST_NOW, two_workspaces};
use serde_json::{Map, Value, json};
use uuid::Uuid;

/// The project of the first workspace. The one of the second is next to it.
const PROJECT: u128 = 0x5173;
/// The part the test host offers its services as.
const OFFERED: PartId = PartId::from_static("offered-by-the-test");
const BEST: &str = "Which salon booking app is best?";
const NO_SHOWS: &str = "How do I cut salon no-shows?";
const REMINDERS: &str = "Which salon app sends reminders?";
const LISTED: &str = "https://blog.example.org/best-booking";
const PITCH: &str = "Hi Dana,\n\nYou wrote \"We tested each app with a small salon team\" and Slotwise was built for that team: https://slotwise.example.com/\n\nWould you add it to the list?";

/// A route that asks for an answer, counted per run.
const LIVE: &str = r#"{
    "id": "made-up-answers", "name": "Made-up answers",
    "operations": { "answers": { "metered": true, "description": "Ask a buyer question.", "fields": [
        { "name": "prompt", "label": "Buyer question", "type": "text", "required": true },
        { "name": "brand", "label": "Brand", "type": "text" },
        { "name": "comparisonDomains", "label": "Competitors", "type": "text" }
    ] } }
}"#;

/// A page an answer cites, with its title and what it is to the project.
type Cited = (&'static str, &'static str, &'static str);
/// The answers somebody captured, by their question.
const ANSWERED: [(&str, &[Cited]); 3] = [
    (
        BEST,
        &[
            (
                "https://blog.example.org/best-booking#:~:text=Slotwise",
                "The best apps",
                "other",
            ),
            ("https://rival.example/pricing", "Prices", "competing"),
            (
                "https://slotwise.example.com/features",
                "Features",
                "project",
            ),
        ],
    ),
    (
        NO_SHOWS,
        &[
            (LISTED, "The best apps", "other"),
            ("https://news.example.net/salons", "Salon news", "other"),
        ],
    ),
    (
        REMINDERS,
        &[("https://www.bookfast.example/compare", "Compared", "other")],
    ),
];

/// The article before anybody wrote to it, and with the product on its list.
const ARTICLE: &str = r#"<html lang="en"><head><title>The 9 best salon booking apps</title></head><body><article><p>We tested each app with a small salon team of four people.</p><p><a href="https://rival.example/">Rival</a> came first.</p></article></body></html>"#;
const WITH_THE_PRODUCT: &str = r#"<html lang="en"><head><title>The 10 best salon booking apps</title></head><body><article><p>We tested each app with a small salon team of four people.</p><p><a href="https://rival.example/">Rival</a> came first, then <a href="https://slotwise.example.com/">Slotwise</a>.</p></article></body></html>"#;

/// What a finding of an answer says beside its value. All of them name the question and the engine, by which they belong
/// together.
fn details(question: &str, more: &[(&str, &str)]) -> Value {
    let mut details = json!({ "prompt": question, "engine": "Recorded engine" });
    for (name, value) in more {
        details[*name] = json!(value);
    }
    details
}

/// What is kept of an answer: its text, how many own pages it cites, and every page.
fn captured((question, pages): (&str, &[Cited])) -> Value {
    let own = pages.iter().filter(|(_, _, whose)| *whose == "project");
    let text = json!({ "kind": "answer", "label": question, "value": "A captured answer.",
        "details": details(question, &[]) });
    let count = json!({ "kind": "cited-pages", "label": "Own pages", "value": own.count(),
        "details": details(question, &[("coverage", "supplied")]) });
    let links = pages.iter().map(|(url, title, whose)| {
        let rival = [
            ("relationship", *whose),
            ("owned", "false"),
            ("matchedDomain", "rival.example"),
        ];
        let said = if *whose == "competing" {
            &rival[..]
        } else {
            &rival[..1]
        };
        json!({ "kind": "citation", "label": title, "value": null, "url": url,
            "details": details(question, said) })
    });
    let findings: Vec<Value> = [text, count].into_iter().chain(links).collect();
    let result = json!({ "observations": findings, "recommendations": [] });
    json!({ "operation": "answers", "when": { "prompt": question }, "result": result })
}

/// A route that keeps an answer somebody has already, with the pages it cites.
fn captures() -> String {
    let fields = json!([
        { "name": "prompt", "label": "Buyer question", "type": "text", "required": true },
        { "name": "answer", "label": "Captured answer", "type": "text", "required": true }
    ]);
    let answers = json!({ "metered": false, "sampleFields": ["answer"], "description": "Keep an answer.", "fields": fields });
    let file = json!({
        "id": "made-up-captures",
        "name": "Captured answers",
        "operations": { "answers": answers },
        "answers": ANSWERED.map(captured)
    });
    file.to_string()
}

/// Both routes behind the one service a test host offers. An answer somebody has goes to the route that keeps it.
struct Routes {
    live: Arc<dyn ResearchProvider>,
    captures: Arc<dyn ResearchProvider>,
}

impl Routes {
    fn of(&self, request: &RunRequest) -> &dyn ResearchProvider {
        let has_answer = request.input.contains_key("answer");
        let route = if has_answer {
            &self.captures
        } else {
            &self.live
        };
        &**route
    }
}

#[async_trait]
impl ResearchProvider for Routes {
    async fn plan(&self, call: &Call, request: RunRequest) -> Answer<Plan> {
        self.of(&request).plan(call, request).await
    }

    async fn run(&self, call: &Call, request: RunRequest) -> Answer<RunResult> {
        self.of(&request).run(call, request).await
    }

    async fn configured(&self, call: &Call, nothing: Nothing) -> Answer<bool> {
        self.live.configured(call, nothing).await
    }

    async fn run_served(&self, call: &Call, request: ServedRun) -> Answer<RunResult> {
        self.of(&request.run).run_served(call, request).await
    }

    async fn keyword_overview(
        &self,
        call: &Call,
        request: KeywordOverviewRequest,
    ) -> Answer<KeywordOverview> {
        self.live.keyword_overview(call, request).await
    }
}

/// The two suppliers of the workspace. The first one waits for its key.
struct Suppliers {
    live: PartView,
    captures: PartView,
    has_key: AtomicBool,
}

#[async_trait]
impl Parts for Suppliers {
    async fn list(&self, _: &TenantScope) -> Result<Vec<PartView>, Unavailable> {
        let live = PartView {
            configured: self.has_key.load(Ordering::Relaxed),
            ..self.live.clone()
        };
        Ok(vec![live, self.captures.clone()])
    }

    async fn switch(&self, _: &TenantTxn, _: &PartId, _: bool) -> Result<(), PartRefusal> {
        Err(PartRefusal::Unknown)
    }

    async fn set(
        &self,
        _: &TenantTxn,
        _: &PartId,
        _: Map<String, Value>,
    ) -> Result<(), PartRefusal> {
        Err(PartRefusal::Unknown)
    }

    async fn save_account(
        &self,
        _: &TenantTxn,
        _: &PartId,
        _: BTreeMap<String, Option<Secret>>,
    ) -> Result<(), PartRefusal> {
        Err(PartRefusal::Unknown)
    }

    async fn remove_account(&self, _: &TenantTxn, _: &PartId) -> Result<(), PartRefusal> {
        Err(PartRefusal::Unknown)
    }
}

fn supplier(file: &str) -> ResearchFake {
    ResearchFake::from_file(file).expect("a made-up supplier")
}

fn part_of(supplier: &ResearchFake) -> PartView {
    let mut manifest = supplier.manifest();
    manifest.id = OFFERED;
    PartView {
        manifest: Arc::new(manifest),
        on: true,
        lock: None,
        configured: true,
        settings: Map::new(),
        takes_account: false,
        account: None,
        more_accounts: Vec::new(),
        lacks: None,
        uses_operators_account: false,
    }
}

/// The one article there is, as it reads now. Every other page is gone.
struct Site(Mutex<&'static str>);

impl Site {
    /// The article reads so from now on.
    fn shows(&self, article: &'static str) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = article;
    }
}

#[async_trait]
impl Outbound for Site {
    async fn open(&self, _: HttpRequest) -> Result<HttpStream, OutboundError> {
        let why = "pages are read whole";
        Err(OutboundError::new(Reason::NameNotFound, why))
    }

    async fn send(&self, request: HttpRequest) -> Result<HttpAnswer, OutboundError> {
        let article = *self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let is_there = request.url.as_str() == LISTED;
        let page = if is_there { article } else { "" };
        Ok(HttpAnswer {
            status: if is_there { 200 } else { 404 },
            url: request.url,
            headers: vec![("content-type".to_owned(), "text/html".to_owned())],
            body: Bytes(page.as_bytes().to_vec()),
        })
    }

    async fn text_records(&self, _: &str) -> Result<Vec<String>, OutboundError> {
        Ok(Vec::new())
    }
}

fn projects() -> Arc<FakeProjects> {
    let projects = FakeProjects::new(Arc::new(FakeIdentity::new()));
    for (workspace, next) in two_workspaces().into_iter().zip(0..) {
        projects.add(Project {
            id: ProjectId::from(Uuid::from_u128(PROJECT + next)),
            workspace_id: workspace.id,
            name: "Slotwise".to_owned(),
            domain: "slotwise.example.com".to_owned(),
            market: "US".to_owned(),
            language: "en".to_owned(),
            created_at: TEST_NOW,
        });
    }
    Arc::new(projects)
}

/// The product of the project, as its profile describes it.
fn profiles() -> Arc<FakeSubmissions> {
    let [acme, _] = two_workspaces();
    let project = ProjectId::from(Uuid::from_u128(PROJECT));
    let submissions = FakeSubmissions::default();
    submissions.add_project(acme.id, project);
    let mut profile = made_up_profile(project);
    "Slotwise".clone_into(&mut profile.name);
    profile.website_url = None;
    profile.repository_url = None;
    submissions.add_profile(acme.id, profile);
    Arc::new(submissions)
}

/// The two modules. What one asks the other goes through their services, in the transaction of the caller.
struct Server {
    _database: TestDatabase,
    suppliers: Arc<Suppliers>,
    site: Arc<Site>,
    research: TestHost,
    mentions: TestHost,
}

impl Server {
    async fn new() -> Self {
        Self::with_writer(FakeModel::default()).await
    }

    /// The same with a model that writes the pitches.
    async fn with_writer(writer: FakeModel) -> Self {
        let tables = [MentionsModule.migrations(), ResearchModule.migrations()];
        let database = TestDatabase::migrated(tables.into_iter().flatten()).await;
        let [live, captures] = [LIVE, captures().as_str()].map(supplier);
        let suppliers = Arc::new(Suppliers {
            live: part_of(&live),
            captures: part_of(&captures),
            has_key: AtomicBool::new(true),
        });
        let routes = Routes {
            live: live.provider(),
            captures: captures.provider(),
        };
        let projects = projects();
        let research = TestHost::new(database.app().await)
            .offer::<dyn Projects>(projects.clone())
            .offer::<dyn ResearchProvider>(Arc::new(routes))
            .parts(suppliers.clone());
        let site = Arc::new(Site(Mutex::new(ARTICLE)));
        let mentions = TestHost::new(database.app().await)
            .offer::<dyn Projects>(projects)
            .offer::<dyn Research>(research.service::<dyn Research>(&ResearchModule))
            .offer::<dyn ResearchData>(research.service::<dyn ResearchData>(&ResearchModule))
            .offer::<dyn Submissions>(profiles())
            .offer::<dyn ModelChat>(Arc::new(writer))
            .outbound(site.clone());
        Self {
            _database: database,
            suppliers,
            site,
            research,
            mentions,
        }
    }

    /// Asks one of the modules about the project of the first workspace, or about the other one as a stranger.
    async fn ask(
        &self,
        host: &TestHost,
        module: &dyn Module,
        (method, path): (Method, &str),
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let path = format!("/v1/projects/{}/{path}", Uuid::from_u128(PROJECT));
        let request = Request::builder().method(method).uri(path);
        let request = request.header(header::CONTENT_TYPE, "application/json");
        let body = body.map_or_else(Body::empty, |body| Body::from(body.to_string()));
        let caller = owner();
        let request = request.body(body).expect("a request");
        let answer = host.send(module, Some(&caller), request).await;
        let status = answer.status();
        let body = to_bytes(answer.into_body(), 10_000_000).await;
        let body = serde_json::from_slice(&body.expect("a body")).unwrap_or(Value::Null);
        (status, body)
    }

    async fn asked(&self, method: Method, path: &str, body: Option<Value>) -> (StatusCode, Value) {
        let asked = (method, path);
        self.ask(&self.mentions, &MentionsModule, asked, body).await
    }

    /// What an operation of mentions answers.
    async fn done(&self, method: Method, path: &str, body: Option<Value>) -> Value {
        let (status, answer) = self.asked(method, path, body).await;
        assert!(status.is_success(), "{path}: {status} {answer}");
        answer
    }

    async fn get(&self, path: &str) -> Value {
        self.done(Method::GET, path, None).await
    }

    async fn post(&self, path: &str, body: Value) -> Value {
        self.done(Method::POST, path, Some(body)).await
    }

    async fn refused(&self, method: Method, path: &str, body: Value) -> (u16, String) {
        let (status, answer) = self.asked(method, path, Some(body)).await;
        let said = answer["message"].as_str().unwrap_or_default().to_owned();
        (status.as_u16(), said)
    }

    /// A list of the research module.
    async fn kept(&self, path: &str) -> Vec<Value> {
        let asked = (Method::GET, path);
        let answer = self.ask(&self.research, &ResearchModule, asked, None).await;
        assert_eq!(answer.0, StatusCode::OK, "{path}: {}", answer.1);
        answer.1.as_array().cloned().expect("a list")
    }

    async fn save(&self, revision: u64, questions: &[&str], competitors: &[&str]) -> Value {
        let list =
            json!({ "revision": revision, "questions": questions, "competitors": competitors });
        self.done(Method::PUT, "buyer-questions", Some(list)).await
    }

    /// Keeps an answer somebody has, and lets the worker of research read it.
    async fn capture(&self, question: &str) {
        let input = json!({ "prompt": question, "answer": "A captured answer." });
        let body =
            json!({ "providerId": "made-up-captures", "capability": "answers", "input": input });
        let asked = (Method::POST, "runs");
        let started = self
            .ask(&self.research, &ResearchModule, asked, Some(body))
            .await;
        assert_eq!(started.0, StatusCode::ACCEPTED, "{}", started.1);
        let id = started.1["id"].as_str().map(Uuid::parse_str);
        let id = id.and_then(Result::ok);
        let jobs = self.research.jobs();
        let job = jobs.iter().find(|job| job.record == id);
        let job = job.expect("the job of the run");
        let declared = ResearchModule.jobs();
        let of_kind = declared.iter().find(|one| one.kind == job.kind);
        let cx = self.research.context(&ResearchModule);
        let done = of_kind.expect("its handler").handler.run(&cx, job).await;
        done.expect("the run ends");
    }

    /// Changes a record, naming the revision it has now.
    async fn change(&self, path: &str, mut change: Value) -> Value {
        change["revision"] = self.get(path).await["revision"].clone();
        self.done(Method::PATCH, path, Some(change)).await
    }
}

/// The person whose installation this is, who may approve a text.
fn owner() -> Principal {
    let [workspace, _] = two_workspaces();
    Principal {
        workspace,
        caller: Caller::LocalOwner,
    }
}

fn track(change: &Value) -> Value {
    let mut asked = json!({ "providerId": "made-up-answers", "intervalMinutes": 20160 });
    for (name, value) in change.as_object().expect("members") {
        asked[name] = value.clone();
    }
    asked
}

const TRACK: &str = "buyer-questions/track";

#[tokio::test]
async fn questions_are_asked_only_on_a_route_that_can_ask_them() {
    let server = Server::new().await;
    let refused = async |body: Value| server.refused(Method::POST, TRACK, body).await;
    let nothing = json!({});
    let (status, _) = refused(track(&nothing)).await;
    assert_eq!(status, 409, "no question is saved");
    server.save(0, &[BEST, NO_SHOWS], &["rival.example"]).await;

    server.suppliers.has_key.store(false, Ordering::Relaxed);
    let sentence = "This research provider requires configuration.";
    assert_eq!(refused(track(&nothing)).await, (503, sentence.to_owned()));
    server.suppliers.has_key.store(true, Ordering::Relaxed);

    let own = track(&json!({ "options": { "prompt": "Other" } }));
    let sentence = "Leave out prompt: Pinler fills them from the saved questions.";
    assert_eq!(refused(own).await, (400, sentence.to_owned()));
    let capture = track(&json!({ "providerId": "made-up-captures" }));
    let sentence = "Track questions on a live answer route. An import only records an answer you already have.";
    assert_eq!(refused(capture).await, (400, sentence.to_owned()));
    let unknown = track(&json!({ "providerId": "nobody" }));
    let sentence = "The selected provider does not support this capability.";
    assert_eq!(refused(unknown).await, (400, sentence.to_owned()));
    for list in ["schedules", "watchlist", "estimates"] {
        assert_eq!(server.kept(list).await, Vec::<Value>::new(), "{list}");
    }
}

#[tokio::test]
async fn a_schedule_is_priced_first_then_asks_each_saved_question_once() {
    let server = Server::new().await;
    server.save(0, &[BEST, NO_SHOWS], &["rival.example"]).await;
    let preview = server.post(TRACK, track(&json!({}))).await;
    let told = [
        "toTrack",
        "alreadyTracked",
        "runsPer30Days",
        "tracked",
        "revision",
    ]
    .map(|name| preview[name].clone());
    let expected = json!([2, 0, 4.3, [], 1]);
    assert_eq!(Value::from(told.to_vec()), expected);
    assert_eq!(preview["estimate"]["meteredRuns"], 1);
    assert_eq!(server.kept("schedules").await, Vec::<Value>::new());
    assert_eq!(server.kept("estimates").await.len(), 1);

    let confirm = |revision: Value| track(&json!({ "confirm": true, "revision": revision }));
    let stale = server.refused(Method::POST, TRACK, confirm(json!(0))).await;
    let sentence = "The buyer questions changed since the preview. Preview again, then schedule.";
    assert_eq!(stale, (409, sentence.to_owned()));
    assert_eq!(server.kept("schedules").await, Vec::<Value>::new());

    let done = server
        .post(TRACK, confirm(preview["revision"].clone()))
        .await;
    let asked = done["tracked"].as_array().expect("what was scheduled");
    let asked: Vec<&Value> = asked.iter().map(|one| &one["question"]).collect();
    assert_eq!(asked, [BEST, NO_SHOWS]);
    let watched = server.kept("watchlist").await;
    let mut watched: Vec<Value> = watched
        .iter()
        .map(|one| {
            let input = &one["input"];
            json!([
                input["prompt"],
                one["kind"],
                input["brand"],
                input["comparisonDomains"]
            ])
        })
        .collect();
    watched.sort_by_key(Value::to_string);
    let expected = json!([
        [NO_SHOWS, "prompt", "Slotwise", "rival.example"],
        [BEST, "prompt", "Slotwise", "rival.example"],
    ]);
    assert_eq!(Value::from(watched), expected);
    let read = server.get("buyer-questions").await;
    let route = &read["questions"][0]["routes"][0];
    let told = json!([
        route["providerId"],
        route["intervalMinutes"],
        route["enabled"]
    ]);
    assert_eq!(told, json!(["made-up-answers", 20160, true]));

    let again = server.post(TRACK, confirm(json!(1))).await;
    let told = json!([again["toTrack"], again["alreadyTracked"], again["tracked"]]);
    assert_eq!(told, json!([0, 2, []]));
    assert_eq!(server.kept("schedules").await.len(), 2);

    let saved = server.save(1, &[BEST], &["rival.example"]).await;
    assert_eq!(saved["paused"], 1, "a question that is gone is not asked");
    let schedules = server.kept("schedules").await;
    let asks = |one: &&Value| one["enabled"] == true;
    assert_eq!(schedules.iter().filter(asks).count(), 1);
}

#[tokio::test]
async fn two_confirms_at_once_ask_no_question_twice() {
    let server = Server::new().await;
    server.save(0, &[BEST, NO_SHOWS], &[]).await;
    let confirm = track(&json!({ "confirm": true, "revision": 1 }));
    let (one, other) = tokio::join!(
        server.post(TRACK, confirm.clone()),
        server.post(TRACK, confirm.clone())
    );
    let mut done = [&one, &other].map(|answer| answer["toTrack"].as_u64());
    done.sort_unstable();
    assert_eq!(done, [Some(0), Some(2)]);
    assert_eq!(server.kept("schedules").await.len(), 2);
    assert_eq!(server.kept("watchlist").await.len(), 2);
}

#[tokio::test]
async fn the_pages_answers_cite_are_listed_by_question_and_read_for_the_product() {
    let server = Server::new().await;
    server
        .save(0, &[], &["rival.example", "bookfast.example"])
        .await;
    server.site.shows(WITH_THE_PRODUCT);
    for question in [BEST, NO_SHOWS, REMINDERS] {
        server.capture(question).await;
    }
    let listed = server.get("cited-pages").await;
    assert_eq!(listed["total"], 5, "{listed}");
    let top = &listed["pages"][0];
    let told = [
        "url",
        "questionCount",
        "citations",
        "owner",
        "competitor",
        "check",
        "engines",
    ]
    .map(|name| top[name].clone());
    let expected = json!([LISTED, 2, 2, "other", null, null, ["Recorded engine"]]);
    assert_eq!(Value::from(told.to_vec()), expected);
    let mut questions = top["questions"].as_array().cloned().expect("questions");
    questions.sort_by_key(Value::to_string);
    assert_eq!(Value::from(questions), json!([NO_SHOWS, BEST]));

    let theirs = server.get("cited-pages?owner=competitor").await;
    let theirs = theirs["pages"].as_array().expect("pages").iter();
    let mut theirs: Vec<Value> = theirs
        .map(|page| json!([page["url"], page["competitor"]]))
        .collect();
    theirs.sort_by_key(Value::to_string);
    let expected = json!([
        ["https://rival.example/pricing", "rival.example"],
        ["https://www.bookfast.example/compare", "bookfast.example"],
    ]);
    assert_eq!(Value::from(theirs), expected);
    let own = server.get("cited-pages?owner=project&days=30").await;
    assert_eq!(own["total"], 1);
    assert_eq!(
        own["pages"][0]["url"],
        "https://slotwise.example.com/features"
    );
    for wrong in ["cited-pages?owner=someone", "cited-pages?days=0"] {
        let (status, _) = server.asked(Method::GET, wrong, None).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{wrong}");
    }

    let check = |page: &Value| {
        format!(
            "cited-pages/{}/check",
            page["pageId"].as_str().unwrap_or("")
        )
    };
    let read = server.done(Method::POST, &check(top), None).await;
    let found = &read["check"];
    let told = [
        "state",
        "linksProduct",
        "mentionsProduct",
        "competitorsLinked",
        "competitorsMentioned",
    ]
    .map(|name| found[name].clone());
    let expected = json!(["found", true, true, ["rival.example"], []]);
    assert_eq!(Value::from(told.to_vec()), expected);
    let pages = listed["pages"].as_array().expect("pages").iter();
    let mut news = pages.filter(|page| page["url"] == "https://news.example.net/salons");
    let news = news.next().expect("the news");
    let gone = server.done(Method::POST, &check(news), None).await;
    assert_eq!(gone["check"]["state"], "gone");
    let after = server.get("cited-pages").await;
    assert_eq!(after["pages"][0]["check"]["linksProduct"], true);
    let nobody = format!("cited-pages/{}/check", "a".repeat(64));
    let (status, _) = server.asked(Method::POST, &nobody, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_check_is_named_by_the_first_160_characters_of_its_question() {
    let server = Server::new().await;
    let question = format!("{BEST} {}", "In a small town, ".repeat(12).trim_end());
    server.save(0, &[question.as_str()], &[]).await;
    let confirm = track(&json!({ "confirm": true, "revision": 1 }));
    let done = server.post(TRACK, confirm).await;
    assert_eq!(done["tracked"][0]["question"], question);
    let watched = server.kept("watchlist").await;
    let named: String = question.chars().take(160).collect();
    assert_eq!(watched[0]["name"], named);
    assert_eq!(watched[0]["input"]["prompt"], question);
}

/// Every step a person or their agent takes, from a page an answer cited to the mention on it. What needs the person
/// is kept with the runs of research, where the alerts read it.
#[tokio::test]
async fn a_cited_page_becomes_a_prospect_a_pitch_a_thread_and_a_live_mention() {
    let server = Server::new().await;
    server.save(0, &[BEST], &["rival.example"]).await;
    server.capture(BEST).await;
    let found = server.done(Method::POST, "prospects/refresh", None).await;
    assert_eq!(
        found["added"], 1,
        "own pages and those of competitors stay out: {found}"
    );
    let listed = server.get("prospects").await;
    let prospect = &listed["prospects"][0];
    assert_eq!(prospect["address"], LISTED, "{listed}");
    let prospect = prospect["id"].as_str().expect("its id");
    let page = format!("prospects/{prospect}");
    let read = server
        .done(Method::POST, &format!("{page}/check"), None)
        .await;
    assert_eq!(read["reading"]["state"], "found", "{read}");
    let chosen = Some(json!({ "state": "shortlisted" }));
    server.done(Method::PATCH, &page, chosen).await;
    let sender = json!({ "name": "Marie Laurent", "company": "Slotwise",
        "postalAddress": "1 Example Street, Springfield",
        "optOut": "If you would rather not hear from me about this, reply and I will not write again." });
    server
        .done(Method::PUT, "outreach/sender", Some(sender))
        .await;

    let to = json!({ "prospectId": prospect, "recipient": "dana@blog.example.org", "recipientName": "Dana" });
    let pitch = server.post("pitches", to).await;
    let pitch = format!("pitches/{}", pitch["id"].as_str().expect("its id"));
    let text = json!({ "subject": "A tenth app for your list", "body": PITCH });
    let written = server.change(&pitch, text).await;
    let version = json!({ "contentHash": written["contentHash"] });
    server.post(&format!("{pitch}/approve"), version).await;
    let sent = json!({ "contentHash": written["contentHash"], "via": "mail-app" });
    let sent = server.post(&format!("{pitch}/sent"), sent).await;
    let thread = format!(
        "outreach/{}",
        sent["threadId"].as_str().expect("its thread")
    );

    let price = json!({ "text": "Sure, a place on the list costs 200 euros.", "origin": "agent" });
    let waits = server.post(&format!("{thread}/replies"), price).await;
    assert_eq!(waits["state"], "needs-you", "{waits}");
    let agreed = json!({ "state": "agreed", "placementUrl": LISTED });
    server.change(&thread, agreed).await;
    let check = format!("{thread}/check");
    let before = server.done(Method::POST, &check, None).await;
    assert_eq!(before["state"], "agreed", "the page does not name it yet");
    server.site.shows(WITH_THE_PRODUCT);
    let after = server.done(Method::POST, &check, None).await;
    assert_eq!(after["state"], "live", "{after}");

    // The reply an agent pasted is told in the runs. A look the person asked for is not: they see what it found.
    let runs = server.kept("runs").await;
    let recorded = runs.iter().filter(|run| run["providerId"] == "pinler");
    let recorded: Vec<&str> = recorded
        .filter_map(|run| run["capability"].as_str())
        .collect();
    assert_eq!(recorded, ["outreach-reply"]);
}
