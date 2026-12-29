// SPDX-License-Identifier: Apache-2.0
//! `research.runs@1` of the module, held to the made-up research of its contract: the same runs, checks and schedules in
//! the tables and in the fake give the same answers. The refusals are the recorded ones of the old app
//! (`tests/golden/mentions/`).

mod answers;

use std::collections::BTreeSet;
use std::fmt::Debug;
use std::sync::Arc;

use ever_pinler_core::clock::Clock as _;
use ever_pinler_core::contract::Call;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::principal::{Workspace, WorkspaceKind};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_db::testing::{NamedWorkspaces, TestDatabase};
use ever_pinler_identity_api::Visitors;
use ever_pinler_identity_api::testing::FakeIdentity;
use ever_pinler_module_api::Module as _;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_projects_api::testing::FakeProjects;
use ever_pinler_projects_api::{Project, Projects, project_not_found};
use ever_pinler_research_api::testing::{FakeResearch, SAMPLE};
use ever_pinler_research_api::{
    ActionStatus, FiguresAsked, Finish, ListAsked, NewestAsked, PINLER, PreviousAsked, Priority,
    ProjectId, QuestionsAsked, RecordRun, Research, Run, RunFinished, RunId, RunStatus, StartRun,
    TrackAction, TrackAsked, run_not_found,
};
use ever_pinler_research_provider_api::{Observation, Recommendation, ResearchProvider};
use ever_pinler_test_utils::{FakeTransaction, TEST_NOW, call_in, two_workspaces};
use sea_orm::{ActiveModelTrait as _, ColumnTrait as _, EntityTrait as _, QueryFilter as _};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::ResearchModule;
use crate::http::tests::parts::OneSupplier;
use crate::stored::tests::row_of;
use crate::tables::{action, brief, run, schedule, watch};
use answers::{IMPORTS, MadeUpAnswers, OnlyImports};

/// A stored check, schedule, action or brief of the made-up research, as its file writes it.
#[derive(Debug, Deserialize)]
struct Written {
    id: Uuid,
    project: Uuid,
    #[serde(default)]
    run: Uuid,
    #[serde(default)]
    position: i32,
    #[serde(default)]
    name: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    reason: String,
    #[serde(default)]
    priority: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    provider: String,
    #[serde(default)]
    capability: String,
    #[serde(default)]
    input: Value,
    #[serde(default)]
    interval_minutes: i32,
    #[serde(default)]
    enabled: bool,
    #[serde(default, with = "ever_pinler_core::moment::option")]
    next_run_at: Option<OffsetDateTime>,
    #[serde(with = "ever_pinler_core::moment")]
    created_at: OffsetDateTime,
}

/// The module on a database and the fake, both with the made-up research of the contract.
struct Both {
    _database: TestDatabase,
    _statements: NamedWorkspaces,
    host: TestHost,
    supplier: Arc<OneSupplier>,
    module: Arc<dyn Research>,
    fake: FakeResearch,
    acme: Workspace,
    own: ProjectId,
    foreign: ProjectId,
}

fn list(file: &Value, name: &str) -> Vec<Written> {
    serde_json::from_value(file[name].clone()).expect("a list of the made-up research")
}

impl Both {
    async fn new() -> Self {
        Self::with(OneSupplier::of(MadeUpAnswers::manifest())).await
    }

    async fn with(supplier: OneSupplier) -> Self {
        let file: Value = serde_json::from_str(SAMPLE).expect("the made-up research");
        let database = TestDatabase::migrated(ResearchModule.migrations()).await;
        let identity = Arc::new(FakeIdentity::new());
        let projects = FakeProjects::new(identity.clone());
        let supplier = Arc::new(supplier);
        let (app, statements) = database.app_naming_workspaces().await;
        let host = TestHost::new(app)
            .offer::<dyn Projects>(Arc::new(projects.clone()))
            .offer::<dyn ResearchProvider>(Arc::new(MadeUpAnswers))
            .offer::<dyn Visitors>(identity)
            .parts(supplier.clone());
        let now = moment(&file["now"]);
        host.clock().advance(now - TEST_NOW);
        let [acme, _] = two_workspaces();
        let both = Self {
            module: host.service::<dyn Research>(&ResearchModule),
            _database: database,
            _statements: statements,
            host,
            supplier,
            fake: FakeResearch::sample(),
            own: serde_json::from_value(file["projects"][0]["id"].clone()).expect("a project"),
            foreign: serde_json::from_value(file["projects"][1]["id"].clone()).expect("a project"),
            acme,
        };
        both.seed(&file, &projects).await;
        both
    }

    async fn seed(&self, file: &Value, projects: &FakeProjects) {
        for project in file["projects"].as_array().expect("projects") {
            let id: ProjectId = serde_json::from_value(project["id"].clone()).expect("an id");
            let workspace: WorkspaceId =
                serde_json::from_value(project["workspace"].clone()).expect("its workspace");
            projects.add(Project {
                id,
                workspace_id: workspace,
                name: "Acme".to_owned(),
                domain: "acme.example.com".to_owned(),
                market: "US".to_owned(),
                language: "en".to_owned(),
                created_at: TEST_NOW,
            });
            let txn = self.begin(workspace).await;
            self.fill(&txn, file, id.0).await;
            txn.commit().await.expect("the made-up research is kept");
        }
    }

    async fn fill(&self, txn: &TenantTxn, file: &Value, project: Uuid) {
        let workspace_id = txn.scope().workspace().0;
        let conn = txn.conn();
        let runs: Vec<Run> = serde_json::from_value(file["runs"].clone()).expect("runs");
        for one in runs.into_iter().filter(|one| one.project.0 == project) {
            let row = run::ActiveModel::from(row_of(workspace_id, one)).reset_all();
            row.insert(conn).await.expect("a run");
        }
        let of_project = |name| {
            let all = list(file, name).into_iter();
            all.filter(move |one| one.project == project)
        };
        for one in of_project("watches") {
            let row = watch::Model {
                workspace_id,
                id: one.id,
                project_id: project,
                name: one.name,
                kind: one.kind,
                provider_id: one.provider,
                capability: one.capability,
                input: one.input,
                source_run_id: None,
                source_observation: None,
                created_at: one.created_at,
            };
            let row = watch::ActiveModel::from(row).reset_all();
            row.insert(conn).await.expect("a check");
        }
        for one in of_project("schedules") {
            let row = schedule::Model {
                workspace_id,
                id: one.id,
                project_id: project,
                provider_id: one.provider,
                capability: one.capability,
                input: one.input,
                interval_minutes: one.interval_minutes,
                at_minute: None,
                on_weekday: None,
                next_run_at: one.next_run_at.expect("its next run"),
                enabled: one.enabled,
                created_at: one.created_at,
            };
            let row = schedule::ActiveModel::from(row).reset_all();
            row.insert(conn).await.expect("a schedule");
        }
        for one in of_project("actions") {
            let row = action::Model {
                workspace_id,
                id: one.id,
                project_id: project,
                run_id: one.run,
                ordinal: one.position,
                title: one.title,
                reason: one.reason,
                evidence: json!([]),
                priority: one.priority,
                status: one.status,
                owner: None,
                external_ref: None,
                verification_run_id: None,
                created_at: one.created_at,
                updated_at: one.created_at,
            };
            let row = action::ActiveModel::from(row).reset_all();
            row.insert(conn).await.expect("an action");
        }
        for one in of_project("briefs") {
            let row = brief::Model {
                workspace_id,
                id: one.id,
                project_id: project,
                run_id: one.run,
                title: one.title,
                created_at: one.created_at,
            };
            let row = brief::ActiveModel::from(row).reset_all();
            row.insert(conn).await.expect("a brief");
        }
    }

    fn call(&self) -> Call {
        call_in(&self.acme)
    }

    async fn begin(&self, workspace: WorkspaceId) -> TenantTxn {
        let scope = TenantScope::for_workspace(workspace);
        let txn = self.host.context(&ResearchModule).txn(&scope).await;
        txn.expect("a transaction")
    }

    fn questions(&self, questions: &[&str]) -> QuestionsAsked {
        QuestionsAsked {
            project: self.own,
            questions: questions.iter().map(|one| (*one).to_owned()).collect(),
        }
    }

    fn listed(&self, limit: u32) -> ListAsked {
        ListAsked {
            project: self.own,
            limit,
        }
    }

    fn tracking(&self, provider: &str, requests: &[Value]) -> TrackAsked {
        TrackAsked {
            project: self.own,
            provider: provider.to_owned(),
            requests: requests.iter().map(object).collect(),
            interval_minutes: 20_160,
        }
    }

    async fn stored_schedules(&self) -> Vec<schedule::Model> {
        let txn = self.begin(self.acme.id).await;
        let found = schedule::Entity::find()
            .filter(schedule::Column::WorkspaceId.eq(txn.scope().workspace().uuid()));
        let found = found.all(txn.conn()).await;
        found.expect("the schedules")
    }
}

fn moment(value: &Value) -> OffsetDateTime {
    ever_pinler_core::moment::deserialize(value).expect("a moment")
}

fn object(value: &Value) -> Map<String, Value> {
    value.as_object().cloned().expect("an object")
}

fn same<T: Debug + PartialEq, E: Debug + PartialEq>(module: &Result<T, E>, fake: &Result<T, E>) {
    assert_eq!(
        module, fake,
        "the module on the left, the fake on the right"
    );
}

macro_rules! both_answer {
    ($both:ident, $operation:ident, $asked:expr) => {{
        let call = $both.call();
        let asked = $asked;
        let module = $both.module.$operation(&call, asked.clone()).await;
        let fake = $both.fake.$operation(&call, asked).await;
        same(&module, &fake);
    }};
}

fn run_id(last: u16) -> RunId {
    RunId(Uuid::from_u128(
        0x0195_5000_0000_7000_8000_0000_0000_0000 + u128::from(last),
    ))
}

#[tokio::test]
async fn runs_and_lists_are_read_as_the_contract_says() {
    let both = Both::new().await;
    let ids = [0xe020, 0xe013, 0xe010, 0xe013, 0xeeee]
        .map(run_id)
        .to_vec();
    both_answer!(both, runs, ids);
    both_answer!(both, runs, vec![run_id(0xe010); 101]);
    for run in [0xe010, 0xe011, 0xe013, 0xe020, 0xeeee] {
        both_answer!(both, rank_evidence, run_id(run));
    }
    for project in [both.own, both.foreign] {
        for capability in ["rank", "answers", "keywords"] {
            let capability = capability.to_owned();
            both_answer!(
                both,
                newest,
                NewestAsked {
                    project,
                    capability
                }
            );
        }
        let before = moment(&json!("2026-02-25T10:00:10Z"));
        let series = "10".repeat(32);
        both_answer!(
            both,
            previous_completed,
            PreviousAsked {
                project,
                series,
                before
            }
        );
        for limit in [0, 2, 50, 51] {
            let asked = ListAsked { project, limit };
            both_answer!(both, recent_runs, asked);
            both_answer!(both, actions, asked);
            both_answer!(both, watchlist, asked);
            both_answer!(both, briefs, asked);
        }
    }
    let foreign = both
        .module
        .rank_evidence(&both.call(), run_id(0xe020))
        .await;
    assert_eq!(foreign.expect("an answer"), Err(run_not_found()));
}

#[tokio::test]
async fn the_figures_count_what_the_runs_of_the_days_show() {
    let both = Both::new().await;
    let asked = |project, days| FiguresAsked { project, days };
    let figures = both.module.figures(&both.call(), asked(both.own, 30)).await;
    let figures = figures.expect("an answer").expect("figures");
    assert_eq!(figures.days, 30);
    let counts = figures.run_counts;
    assert_eq!((counts.queued, counts.completed, counts.failed), (1, 3, 1));
    let line = figures
        .organic_ranks
        .iter()
        .find(|line| line.keyword == "salon booking app");
    let line = line.expect("the keyword");
    assert_eq!((line.samples, line.best_position), (2, Some(4)));
    let newest = line.latest_evidence.expect("its newest finding");
    assert_eq!((newest.run, newest.position), (run_id(0xe010), 1));
    let foreign = both
        .module
        .figures(&both.call(), asked(both.foreign, 30))
        .await;
    assert_eq!(foreign.expect("an answer"), Err(project_not_found()));
    both_answer!(both, figures, asked(both.own, 366));
}

#[tokio::test]
async fn a_run_started_by_a_module_is_stored_once_for_its_key() {
    let both = Both::new().await;
    let start = |key: Option<&str>, prompt: &str| StartRun {
        project: both.own,
        provider: "made-up-answers".to_owned(),
        capability: "answers".to_owned(),
        input: object(&json!({ "prompt": prompt })),
        key: key.map(str::to_owned),
    };
    let call = both.call();
    let started = both
        .module
        .start(&call, start(Some("sample:1"), "best app"))
        .await;
    let started = started.expect("an answer").expect("a run");
    assert_eq!(started.status, RunStatus::Queued);
    assert_eq!(both.host.jobs().len(), 1, "its job is queued with it");
    let again = both
        .module
        .start(&call, start(Some("sample:1"), "best app"))
        .await;
    assert_eq!(again.expect("an answer").as_ref(), Ok(&started));
    assert_eq!(both.host.jobs().len(), 1, "a repeat queues nothing");

    let taken = both
        .module
        .start(&call, start(Some("sample:1"), "another"))
        .await;
    let taken = taken.expect("an answer").expect_err("refused");
    assert_eq!(
        (taken.status, taken.code.as_ref()),
        (409, "request_key_taken")
    );
    let unsupported = StartRun {
        capability: "rank".to_owned(),
        ..start(None, "best app")
    };
    let unsupported = both.module.start(&call, unsupported).await;
    let sentence = "The selected provider does not support this capability.";
    assert_eq!(
        unsupported.expect("an answer"),
        Err(Problem::bad_request(sentence))
    );
    let foreign = StartRun {
        project: both.foreign,
        ..start(None, "best app")
    };
    let foreign = both.module.start(&call, foreign).await;
    assert_eq!(foreign.expect("an answer"), Err(project_not_found()));
    let long = "k".repeat(201);
    let long = both
        .module
        .start(&call, start(Some(&long), "best app"))
        .await;
    assert_eq!(long.expect_err("refused").code, "invalid_key");
    assert_eq!(both.host.jobs().len(), 1);
}

#[tokio::test]
async fn the_demo_starts_no_live_run_through_another_module() {
    let both = Both::new().await;
    let call = both.call().in_workspace(both.acme.id, WorkspaceKind::Demo);
    let start = StartRun {
        project: both.own,
        provider: "made-up-answers".to_owned(),
        capability: "answers".to_owned(),
        input: object(&json!({ "prompt": "best app" })),
        key: None,
    };
    let refused = both.module.start(&call, start).await;
    let refused = refused.expect("an answer").expect_err("refused");
    assert_eq!(
        (refused.status, refused.code.as_ref()),
        (403, "DEMO_UNAVAILABLE")
    );
}

fn removed_listing(project: ProjectId) -> RecordRun {
    RecordRun {
        id: run_id(0x1234),
        project,
        capability: "listing-check".to_owned(),
        series_key: "listing:1".to_owned(),
        input: object(&json!({ "url": "https://list.example.org/acme" })),
        observations: vec![Observation {
            kind: "listing".to_owned(),
            label: "Directory".to_owned(),
            value: None,
            url: None,
            details: None,
        }],
        recommendations: vec![Recommendation {
            priority: None,
            title: "List the product again".to_owned(),
            reason: "The page is gone.".to_owned(),
            evidence: vec![0],
        }],
        at: moment(&json!("2026-03-02T08:59:00Z")),
        trigger: Some("listing-removed".to_owned()),
    }
}

#[tokio::test]
async fn a_record_is_a_completed_run_with_its_actions_and_its_event() {
    let both = Both::new().await;
    let call = both.call();
    let record = removed_listing(both.own);
    let id = record.id;
    let txn = both.begin(both.acme.id).await;
    let kept = both.module.record(&call, &txn, record.clone()).await;
    kept.expect("an answer").expect("kept");
    let again = both.module.record(&call, &txn, record.clone()).await;
    again.expect("an answer").expect("nothing to do");
    txn.commit().await.expect("the caller keeps it");

    let header = both.module.runs(&call, vec![id]).await.expect("an answer");
    let [header] = header.as_slice() else {
        panic!("one run, not {header:?}");
    };
    assert_eq!(
        (header.provider.as_str(), header.status),
        (PINLER, RunStatus::Completed)
    );
    assert_eq!(header.completed_at, Some(record.at));
    let actions = both.module.actions(&call, both.listed(50)).await;
    let actions = actions.expect("an answer").expect("actions");
    let made: Vec<_> = actions.iter().filter(|one| one.run == id).collect();
    let [made] = made.as_slice() else {
        panic!("one action, not {made:?}");
    };
    assert_eq!(
        (made.priority, made.status),
        (Priority::Medium, ActionStatus::Open)
    );
    let events = both.host.events();
    let [event] = events.as_slice() else {
        panic!("one event, not {events:?}");
    };
    let event: RunFinished = serde_json::from_value(event.data.clone()).expect("the event");
    assert_eq!((event.run_id, event.status), (id, Finish::Completed));
    assert_eq!(event.trigger.as_deref(), Some("listing-removed"));
}

#[tokio::test]
async fn a_record_goes_with_the_transaction_of_its_caller() {
    let both = Both::new().await;
    let call = both.call();
    let record = removed_listing(both.own);
    let txn = both.begin(both.acme.id).await;
    let kept = both.module.record(&call, &txn, record.clone()).await;
    kept.expect("an answer").expect("kept");
    txn.rollback().await.expect("the caller undoes it");
    let found = both.module.runs(&call, vec![record.id]).await;
    assert_eq!(found.expect("an answer"), []);

    let txn = both.begin(both.acme.id).await;
    let foreign = removed_listing(both.foreign);
    let foreign = both.module.record(&call, &txn, foreign).await;
    assert_eq!(foreign.expect("an answer"), Err(project_not_found()));
    let blank = RecordRun {
        capability: String::new(),
        ..record.clone()
    };
    let blank = both.module.record(&call, &txn, blank).await;
    assert_eq!(blank.expect_err("refused").code, "invalid_record");
    let [_, birch] = two_workspaces();
    let elsewhere = both.begin(birch.id).await;
    let elsewhere = both.module.record(&call, &elsewhere, record).await;
    assert_eq!(elsewhere.expect_err("refused").code, "other_workspace");
}

const BEST: &str = "best salon booking app";
const HAIRCUT: &str = "how to book a haircut online";
const SMALL: &str = "salon software for small teams";

#[tokio::test]
async fn questions_find_their_routes_and_are_paused_with_the_change_of_the_caller() {
    let both = Both::new().await;
    let asked = both.questions(&[HAIRCUT, "nobody asks this", BEST, HAIRCUT, SMALL]);
    both_answer!(both, question_routes, asked);
    both_answer!(both, question_routes, both.questions(&[BEST; 51]));

    let call = both.call();
    let removed = both.questions(&[HAIRCUT, SMALL, "salon booking app"]);
    let (txn, fake) = (both.begin(both.acme.id).await, FakeTransaction::begin());
    let module = both.module.pause(&call, &txn, removed.clone()).await;
    let in_fake = both.fake.pause(&call, &fake, removed.clone()).await;
    same(&module, &in_fake);
    txn.commit().await.expect("the caller keeps it");
    fake.keep();
    both_answer!(both, question_routes, removed.clone());

    let txn = both.begin(both.acme.id).await;
    let again = both.module.pause(&call, &txn, removed).await;
    assert_eq!(
        again.expect("an answer"),
        Ok(0),
        "what is paused stays paused"
    );
}

/// A question that is asked as it is saved, one with an older product name, one without a schedule and a new one.
fn four_requests() -> [Value; 4] {
    let request = |prompt: &str| {
        json!({ "prompt": prompt, "brand": "Acme", "engine": "engine-a",
            "comparisonDomains": ["rival.example.org"] })
    };
    [
        request(BEST),
        request(HAIRCUT),
        request(SMALL),
        request("which app sends booking reminders"),
    ]
}

#[tokio::test]
async fn tracking_keeps_updates_schedules_and_adds_what_the_plan_said() {
    let both = Both::new().await;
    let call = both.call();
    let asked = both.tracking("made-up-answers", &four_requests());
    let plan = both.module.plan(&call, asked.clone()).await;
    let plan = plan.expect("an answer").expect("a plan");
    let fake = both.fake.plan(&call, asked.clone()).await;
    let fake = fake.expect("an answer").expect("a plan");
    assert_eq!(plan.steps, fake.steps);
    let steps: Vec<TrackAction> = plan.steps.iter().map(|one| one.action).collect();
    let expected = [
        TrackAction::Keep,
        TrackAction::Update,
        TrackAction::Schedule,
        TrackAction::Create,
    ];
    assert_eq!(steps, expected);
    assert_eq!(
        (plan.estimate.metered_runs, plan.estimate.planned_calls),
        (1, Some(1))
    );
    assert_eq!(both.host.jobs().len(), 0, "a plan schedules nothing");

    let before = both.stored_schedules().await.len();
    let txn = both.begin(both.acme.id).await;
    let done = both.module.track(&call, &txn, asked.clone()).await;
    let done = done.expect("an answer").expect("tracked");
    txn.commit().await.expect("the caller keeps it");
    let questions = |tracked: &[ever_pinler_research_api::Tracked]| {
        let questions = tracked.iter().map(|one| one.question.clone());
        questions.collect::<Vec<_>>()
    };
    assert_eq!(questions(&done.updated), [HAIRCUT]);
    assert_eq!(
        questions(&done.tracked),
        [SMALL, "which app sends booking reminders"]
    );
    let schedules = both.stored_schedules().await;
    assert_eq!(schedules.len(), before + 2);
    assert_eq!(
        both.host.jobs().len(),
        2,
        "each new schedule has its first turn"
    );
    let new: BTreeSet<Uuid> = done.tracked.iter().map(|one| one.schedule.0).collect();
    let first = both.host.clock().now() + time::Duration::minutes(20_160);
    for row in schedules.iter().filter(|row| new.contains(&row.id)) {
        assert_eq!((row.interval_minutes, row.next_run_at), (20_160, first));
    }
    let renamed = schedules
        .iter()
        .filter(|row| row.input["prompt"] == HAIRCUT && row.input["brand"] == "Acme");
    assert_eq!(
        renamed.count(),
        2,
        "both schedules of the check, the paused one too"
    );

    let txn = both.begin(both.acme.id).await;
    let again = both.module.track(&call, &txn, asked).await;
    let again = again.expect("an answer").expect("tracked");
    assert_eq!((again.tracked.len(), again.updated.len()), (0, 0));
}

#[tokio::test]
async fn a_question_named_twice_is_scheduled_once() {
    let both = Both::new().await;
    let [.., new] = four_requests();
    let asked = both.tracking("made-up-answers", &[new.clone(), new]);
    let txn = both.begin(both.acme.id).await;
    let done = both.module.track(&both.call(), &txn, asked).await;
    let done = done.expect("an answer").expect("tracked");
    assert_eq!(done.tracked.len(), 1);
}

/// What the old app answered for a route it could not ask.
async fn refusal(both: &Both, provider: &str) -> (u16, String) {
    let asked = both.tracking(provider, &[json!({ "prompt": BEST })]);
    let refused = both.module.plan(&both.call(), asked).await;
    let refused = refused.expect("an answer").expect_err("refused");
    (refused.status, refused.message)
}

/// The answer the old app gave to the case of this name.
fn recorded(name: &str) -> (u16, String) {
    let file = include_str!("../../../../../tests/golden/mentions/api-buyer-questions.json");
    let file: Value = serde_json::from_str(file).expect("the recording");
    let mut cases = file["cases"].as_array().expect("its cases").iter();
    let case = cases.find(|case| case["input"][0]["name"] == name);
    let answer = &case.expect("the case")["output"];
    let status = answer["status"]
        .as_u64()
        .and_then(|one| u16::try_from(one).ok());
    let message = answer["body"]["message"].as_str().expect("its sentence");
    (status.expect("its status"), message.to_owned())
}

#[tokio::test]
async fn a_route_that_cannot_be_tracked_is_refused_as_before() {
    let both = Both::new().await;
    let nobody = refusal(&both, "page-audit").await;
    assert_eq!(nobody, recorded("a provider without answers"));
    both.supplier.configure(false);
    let keyless = refusal(&both, "made-up-answers").await;
    assert_eq!(keyless, recorded("an answer route without its key"));
    both.supplier.switch(false);
    let off = refusal(&both, "made-up-answers").await;
    assert_eq!(off, recorded("a disabled answer route"));

    let both = Both::with(OneSupplier::of(OnlyImports::manifest())).await;
    let import = refusal(&both, IMPORTS).await;
    assert_eq!(import, recorded("an import route"));
    let nothing = both.tracking("made-up-answers", &[]);
    let nothing = both.module.plan(&both.call(), nothing).await;
    assert_eq!(nothing.expect_err("refused").code, "invalid_tracking");
}
