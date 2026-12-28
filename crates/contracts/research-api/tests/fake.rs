// SPDX-License-Identifier: Apache-2.0
//! The fake of `research.runs@1` answers from its file, keeps what it was asked and gives its writes back with an undone
//! transaction.

use ever_pinler_core::problem::Problem;
use ever_pinler_research_api::testing::FakeResearch;
use ever_pinler_research_api::{
    ActionStatus, FiguresAsked, Finish, LARGEST_LIST, ListAsked, NewestAsked, Observation, PINLER,
    PreviousAsked, Priority, ProjectId, QuestionsAsked, Recommendation, RecordRun, Research, RunId,
    RunStatus, ScheduleId, StartRun, TrackAction, TrackAsked, UNSUPPORTED_OPERATION, WatchId,
};
use ever_pinler_research_data_api::Observed;
use ever_pinler_test_utils::{CountedIds, FakeTransaction, call_in, two_workspaces};
use serde_json::{Map, Value, json};
use time::macros::datetime;

const PROJECT: ProjectId = ProjectId(CountedIds::nth(0xD001));
const OTHER_PROJECT: ProjectId = ProjectId(CountedIds::nth(0xD002));
const LATEST_RANK: RunId = RunId(CountedIds::nth(0xE010));
const EARLIER_RANK: RunId = RunId(CountedIds::nth(0xE011));
const TWO_RANKS: RunId = RunId(CountedIds::nth(0xE012));
const QUEUED: RunId = RunId(CountedIds::nth(0xE013));
const FAILED: RunId = RunId(CountedIds::nth(0xE014));
const OTHER_RUN: RunId = RunId(CountedIds::nth(0xE020));
const SERIES: &str = "1010101010101010101010101010101010101010101010101010101010101010";

fn object(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

fn not_found() -> Problem {
    ever_pinler_research_api::project_not_found()
}

fn start(capability: &str, key: Option<&str>) -> StartRun {
    StartRun {
        project: PROJECT,
        provider: "made-up-serp".to_owned(),
        capability: capability.to_owned(),
        input: object(json!({ "keyword": "salon booking app" })),
        key: key.map(str::to_owned),
    }
}

fn list(project: ProjectId) -> ListAsked {
    ListAsked {
        project,
        limit: LARGEST_LIST,
    }
}

fn record(id: u64) -> RecordRun {
    RecordRun {
        id: RunId(CountedIds::nth(id)),
        project: PROJECT,
        capability: "listing-check".to_owned(),
        series_key: "listing:7".to_owned(),
        input: object(json!({ "listing": "https://directory.example.com/acme" })),
        observations: Vec::new(),
        recommendations: Vec::new(),
        at: datetime!(2026-03-02 08:30 UTC),
        trigger: Some("listing-removed".to_owned()),
    }
}

fn track(questions: &[(&str, &str)]) -> TrackAsked {
    let requests = questions.iter().map(|(prompt, brand)| {
        let request = json!({
            "prompt": prompt,
            "brand": brand,
            "comparisonDomains": ["rival.example.org"],
            "engine": "engine-a",
        });
        object(request)
    });
    TrackAsked {
        project: PROJECT,
        provider: "made-up-answers".to_owned(),
        requests: requests.collect(),
        interval_minutes: 1440,
    }
}

#[tokio::test]
async fn a_started_run_waits_and_a_repeated_key_answers_it_again() {
    let research = FakeResearch::sample();
    let [acme, birch] = two_workspaces();
    let call = call_in(&acme);
    let first = research.start(&call, start("rank", Some("k-1"))).await;
    let first = first.expect("an answer").expect("a run");
    assert_eq!(first.status, RunStatus::Queued);
    assert_eq!(first.completed_at, None);
    let again = research.start(&call, start("rank", Some("k-1"))).await;
    assert_eq!(again.expect("an answer"), Ok(first.clone()));
    let another = research.start(&call, start("keywords", Some("k-1"))).await;
    let another = another.expect("an answer").expect_err("refused");
    assert_eq!(another.code, "request_key_taken");
    let without_key = research.start(&call, start("rank", None)).await;
    let second = without_key.expect("an answer").expect("a run");
    assert_ne!(
        second.id, first.id,
        "a repeat without a key starts a second run"
    );

    let unknown = research.start(&call, start("backlinks", None)).await;
    let refused = Problem::bad_request(UNSUPPORTED_OPERATION);
    assert_eq!(unknown.expect("an answer"), Err(refused));
    let elsewhere = research.start(&call_in(&birch), start("rank", None)).await;
    assert_eq!(elsewhere.expect("an answer"), Err(not_found()));
    let too_long = research
        .start(&call, start("rank", Some(&"k".repeat(201))))
        .await;
    assert_eq!(too_long.expect_err("refused").code, "invalid_key");
    assert_eq!(research.asked().len(), 6, "the long key is refused before");
}

#[tokio::test]
async fn a_record_completes_once_and_sends_its_event() {
    let research = FakeResearch::sample();
    let [acme, birch] = two_workspaces();
    let call = call_in(&acme);
    let kept = FakeTransaction::begin();
    let first = research.record(&call, &kept, record(0xF100)).await;
    assert!(first.expect("an answer").is_ok());
    let repeat = research.record(&call, &kept, record(0xF100)).await;
    assert!(repeat.expect("an answer").is_ok());
    kept.keep();

    let stored = research
        .run(RunId(CountedIds::nth(0xF100)))
        .expect("stored");
    assert_eq!(stored.provider, PINLER);
    assert_eq!(stored.status, RunStatus::Completed);
    assert_eq!(stored.series, "pinler:listing:7");
    assert_eq!(stored.completed_at, Some(datetime!(2026-03-02 08:30 UTC)));
    let finished = research.finished();
    assert_eq!(finished.len(), 1, "a second record changes nothing");
    assert_eq!(finished[0].status, Finish::Completed);
    assert_eq!(finished[0].trigger.as_deref(), Some("listing-removed"));

    let undone = FakeTransaction::begin();
    let gone = research.record(&call, &undone, record(0xF101)).await;
    assert!(gone.expect("an answer").is_ok());
    undone.undo();
    assert_eq!(research.run(RunId(CountedIds::nth(0xF101))), None);
    assert_eq!(research.finished().len(), 1);

    let other = FakeTransaction::begin();
    let elsewhere = research
        .record(&call_in(&birch), &other, record(0xF102))
        .await;
    assert_eq!(elsewhere.expect("an answer"), Err(not_found()));
    let mut blank = record(0xF103);
    blank.capability = String::new();
    let refused = research.record(&call, &other, blank).await;
    assert_eq!(refused.expect_err("refused").code, "invalid_record");
}

#[tokio::test]
async fn the_recommendations_of_a_record_become_open_actions() {
    let research = FakeResearch::sample();
    let [acme, _] = two_workspaces();
    let call = call_in(&acme);
    let page = Observation {
        kind: "page".to_owned(),
        label: "https://example.com/guide".to_owned(),
        value: Some(Observed::Number(20.into())),
        url: Some("https://example.com/guide".to_owned()),
        details: None,
    };
    let refresh = |priority, title: &str| Recommendation {
        priority,
        title: title.to_owned(),
        reason: "It kept 20 of 30 clicks.".to_owned(),
        evidence: vec![0],
    };
    let mut with_advice = record(0xF104);
    with_advice.observations = vec![page];
    with_advice.recommendations = vec![
        refresh(None, "Refresh the page"),
        refresh(Some(Priority::High), "Merge it into a stronger page"),
    ];
    let undone = FakeTransaction::begin();
    let before = research
        .actions(&call, list(PROJECT))
        .await
        .expect("an answer");
    let gone = research.record(&call, &undone, with_advice.clone()).await;
    assert!(gone.expect("an answer").is_ok());
    undone.undo();
    assert_eq!(
        research
            .actions(&call, list(PROJECT))
            .await
            .expect("an answer"),
        before
    );

    let kept = FakeTransaction::begin();
    let recorded = research.record(&call, &kept, with_advice).await;
    assert!(recorded.expect("an answer").is_ok());
    kept.keep();
    let actions = research.actions(&call, list(PROJECT)).await;
    let actions = actions.expect("an answer").expect("a project");
    let recorded: Vec<_> = actions
        .iter()
        .filter(|action| action.run == RunId(CountedIds::nth(0xF104)))
        .map(|action| {
            (
                action.position,
                action.title.as_str(),
                action.priority,
                action.status,
            )
        })
        .collect();
    let open = ActionStatus::Open;
    let expected = [
        (0, "Refresh the page", Priority::Medium, open),
        (1, "Merge it into a stronger page", Priority::High, open),
    ];
    assert_eq!(recorded.len(), 2);
    for one in expected {
        assert!(recorded.contains(&one), "{one:?} in {recorded:?}");
    }
    let stored = research
        .run(RunId(CountedIds::nth(0xF104)))
        .expect("stored");
    assert_eq!(stored.recommendations.len(), 2);
}

#[tokio::test]
async fn runs_by_id_keep_the_order_asked_within_the_workspace() {
    let research = FakeResearch::sample();
    let [acme, birch] = two_workspaces();
    let asked = vec![
        FAILED,
        OTHER_RUN,
        LATEST_RANK,
        FAILED,
        RunId(CountedIds::nth(0xE999)),
    ];
    let headers = research.runs(&call_in(&acme), asked.clone()).await;
    let ids: Vec<RunId> = headers
        .expect("an answer")
        .iter()
        .map(|one| one.id)
        .collect();
    assert_eq!(ids, [FAILED, LATEST_RANK]);
    let theirs = research.runs(&call_in(&birch), asked).await;
    let ids: Vec<RunId> = theirs
        .expect("an answer")
        .iter()
        .map(|one| one.id)
        .collect();
    assert_eq!(ids, [OTHER_RUN]);
    let many = vec![FAILED; 101];
    let refused = research.runs(&call_in(&acme), many).await;
    assert_eq!(refused.expect_err("refused").code, "too_many");
}

#[tokio::test]
async fn rank_evidence_names_the_single_rank_as_stored() {
    let research = FakeResearch::sample();
    let [acme, birch] = two_workspaces();
    let call = call_in(&acme);
    let single = research.rank_evidence(&call, LATEST_RANK).await;
    let single = single.expect("an answer").expect("evidence");
    assert_eq!(single.ranks, 1);
    let finding = single.single.expect("one rank");
    assert_eq!(finding.position, 1);
    assert_eq!(finding.value, Some(Observed::Number(4.into())));
    assert_eq!(finding.market, Some(json!("us")));
    assert_eq!(finding.observed_at, Some(json!("2026-02-25T10:00:05Z")));
    assert_eq!(finding.search_id, Some(json!("search-17")));
    let odd = research.rank_evidence(&call, EARLIER_RANK).await;
    let odd = odd
        .expect("an answer")
        .expect("evidence")
        .single
        .expect("one rank");
    assert_eq!(odd.device, Some(json!(2)), "a member keeps its type");
    assert_eq!(odd.country, None);

    let two = research.rank_evidence(&call, TWO_RANKS).await;
    let two = two.expect("an answer").expect("evidence");
    assert_eq!((two.ranks, two.single), (2, None));
    let none = research.rank_evidence(&call, FAILED).await;
    assert_eq!(none.expect("an answer").expect("evidence").ranks, 0);
    let theirs = research.rank_evidence(&call_in(&birch), LATEST_RANK).await;
    let missing = ever_pinler_research_api::run_not_found();
    assert_eq!(theirs.expect("an answer"), Err(missing));
}

#[tokio::test]
async fn the_run_before_and_the_newest_are_completed_runs() {
    let research = FakeResearch::sample();
    let [acme, birch] = two_workspaces();
    let call = call_in(&acme);
    let previous = |before| PreviousAsked {
        project: PROJECT,
        series: SERIES.to_owned(),
        before,
    };
    let latest = datetime!(2026-02-25 10:00:10 UTC);
    let before = research.previous_completed(&call, previous(latest)).await;
    let before = before.expect("an answer").expect("a project");
    assert_eq!(before.map(|one| one.id), Some(EARLIER_RANK));
    let first = datetime!(2026-02-18 10:00:10 UTC);
    let nothing = research.previous_completed(&call, previous(first)).await;
    assert_eq!(nothing.expect("an answer"), Ok(None));

    let newest = |capability: &str| NewestAsked {
        project: PROJECT,
        capability: capability.to_owned(),
    };
    let rank = research.newest(&call, newest("rank")).await;
    let rank = rank.expect("an answer").expect("a project").expect("a run");
    assert_eq!(rank.id, TWO_RANKS);
    let failed_only = research.newest(&call, newest("keywords")).await;
    assert_eq!(failed_only.expect("an answer"), Ok(None));
    let elsewhere = research.newest(&call_in(&birch), newest("rank")).await;
    assert_eq!(elsewhere.expect("an answer"), Err(not_found()));
}

#[tokio::test]
async fn questions_name_their_routes_and_pause_gives_them_back_when_undone() {
    let research = FakeResearch::sample();
    let [acme, birch] = two_workspaces();
    let call = call_in(&acme);
    let questions = |list: &[&str]| QuestionsAsked {
        project: PROJECT,
        questions: list.iter().map(|one| (*one).to_owned()).collect(),
    };
    let asked = questions(&[
        "how to book a haircut online",
        "best salon booking app",
        "unknown",
    ]);
    let routes = research.question_routes(&call, asked.clone()).await;
    let routes = routes.expect("an answer").expect("a project");
    let haircut = &routes[0].routes;
    assert_eq!(haircut.len(), 1);
    assert_eq!(haircut[0].watch, WatchId(CountedIds::nth(0xC002)));
    assert_eq!(
        haircut[0].schedule,
        Some(ScheduleId(CountedIds::nth(0xA002)))
    );
    assert_eq!(haircut[0].interval_minutes, Some(10080));
    assert_eq!(haircut[0].engine.as_deref(), Some("engine-a"));
    assert_eq!(routes[1].routes[0].enabled, Some(true));
    assert_eq!(routes[2].routes, []);

    let undone = FakeTransaction::begin();
    let paused = research.pause(&call, &undone, asked.clone()).await;
    assert_eq!(
        paused.expect("an answer"),
        Ok(2),
        "the paused schedule is not counted"
    );
    let after = research.question_routes(&call, asked.clone()).await;
    let after = after.expect("an answer").expect("a project");
    assert_eq!(after[1].routes[0].enabled, Some(false));
    undone.undo();
    let back = research.question_routes(&call, asked.clone()).await;
    assert_eq!(back.expect("an answer").expect("a project"), routes);

    let other = FakeTransaction::begin();
    let elsewhere = research.pause(&call_in(&birch), &other, asked).await;
    assert_eq!(elsewhere.expect("an answer"), Err(not_found()));
}

#[tokio::test]
async fn tracking_keeps_updates_schedules_and_creates() {
    let research = FakeResearch::sample();
    let [acme, _] = two_workspaces();
    let call = call_in(&acme);
    let asked = track(&[
        ("best salon booking app", "Acme"),
        ("how to book a haircut online", "Acme"),
        ("salon software for small teams", "Acme"),
        ("salon app with reminders", "Acme"),
    ]);
    let plan = research.plan(&call, asked.clone()).await;
    let plan = plan.expect("an answer").expect("a plan");
    let actions: Vec<TrackAction> = plan.steps.iter().map(|one| one.action).collect();
    let expected = [
        TrackAction::Keep,
        TrackAction::Update,
        TrackAction::Schedule,
        TrackAction::Create,
    ];
    assert_eq!(actions, expected);
    let both = [
        ScheduleId(CountedIds::nth(0xA002)),
        ScheduleId(CountedIds::nth(0xA003)),
    ];
    assert_eq!(plan.steps[1].schedules, both);
    assert_eq!(plan.estimate.metered_runs, 1);
    assert_eq!(research.estimates(), std::slice::from_ref(&plan.estimate));

    let kept = FakeTransaction::begin();
    let outcome = research.track(&call, &kept, asked.clone()).await;
    let outcome = outcome.expect("an answer").expect("an outcome");
    kept.keep();
    let tracked: Vec<&str> = outcome
        .tracked
        .iter()
        .map(|one| one.question.as_str())
        .collect();
    assert_eq!(
        tracked,
        ["salon software for small teams", "salon app with reminders"]
    );
    let updated: Vec<&str> = outcome
        .updated
        .iter()
        .map(|one| one.question.as_str())
        .collect();
    assert_eq!(updated, ["how to book a haircut online"]);

    let again = research.plan(&call, asked.clone()).await;
    let again = again.expect("an answer").expect("a plan");
    assert!(
        again
            .steps
            .iter()
            .all(|one| one.action == TrackAction::Keep)
    );
    let repeat = FakeTransaction::begin();
    let nothing = research.track(&call, &repeat, asked).await;
    let nothing = nothing.expect("an answer").expect("an outcome");
    assert_eq!((nothing.tracked.len(), nothing.updated.len()), (0, 0));

    let mut wrong = track(&[("q", "Acme")]);
    wrong.interval_minutes = 5;
    let refused = research.plan(&call, wrong).await;
    assert_eq!(refused.expect_err("refused").code, "invalid_tracking");
    let mut unknown = track(&[("q", "Acme")]);
    unknown.provider = "made-up-serp".to_owned();
    let unknown = research.plan(&call, unknown).await;
    assert_eq!(
        unknown.expect("an answer"),
        Err(Problem::bad_request(UNSUPPORTED_OPERATION))
    );
}

#[tokio::test]
async fn an_undone_tracking_leaves_the_watches_as_they_were() {
    let research = FakeResearch::sample();
    let [acme, _] = two_workspaces();
    let call = call_in(&acme);
    let asked = track(&[("salon app with reminders", "Acme")]);
    let undone = FakeTransaction::begin();
    let outcome = research.track(&call, &undone, asked.clone()).await;
    assert_eq!(
        outcome
            .expect("an answer")
            .expect("an outcome")
            .tracked
            .len(),
        1
    );
    undone.undo();
    let plan = research.plan(&call, asked).await;
    let plan = plan.expect("an answer").expect("a plan");
    assert_eq!(plan.steps[0].action, TrackAction::Create);
}

#[tokio::test]
async fn the_chat_reads_figures_and_the_newest_items() {
    let research = FakeResearch::sample();
    let [acme, birch] = two_workspaces();
    let call = call_in(&acme);
    let figures = research
        .figures(
            &call,
            FiguresAsked {
                project: PROJECT,
                days: 7,
            },
        )
        .await;
    let figures = figures.expect("an answer").expect("figures");
    assert_eq!(figures.days, 7);
    assert_eq!(figures.run_counts.failed, 1);
    assert_eq!(figures.organic_ranks[0].best_position, Some(4));
    let wrong = research
        .figures(
            &call,
            FiguresAsked {
                project: PROJECT,
                days: 0,
            },
        )
        .await;
    assert_eq!(wrong.expect_err("refused").code, "out_of_range");

    let list = |limit| ListAsked {
        project: PROJECT,
        limit,
    };
    let runs = research.recent_runs(&call, list(2)).await;
    let ids: Vec<RunId> = runs
        .expect("an answer")
        .expect("runs")
        .iter()
        .map(|one| one.id)
        .collect();
    assert_eq!(ids, [QUEUED, FAILED]);
    let actions = research.actions(&call, list(50)).await;
    let actions = actions.expect("an answer").expect("actions");
    let states: Vec<ActionStatus> = actions.iter().map(|one| one.status).collect();
    assert_eq!(states, [ActionStatus::Open, ActionStatus::InProgress]);
    let watches = research.watchlist(&call, list(1)).await;
    let watches = watches.expect("an answer").expect("watches");
    assert_eq!(watches[0].id, WatchId(CountedIds::nth(0xC004)));
    assert_eq!(watches[0].kind, "keyword");
    let briefs = research.briefs(&call, list(50)).await;
    let briefs = briefs.expect("an answer").expect("briefs");
    assert_eq!(briefs[0].run, TWO_RANKS);
    let too_many = research.briefs(&call, list(51)).await;
    assert_eq!(too_many.expect_err("refused").code, "out_of_range");

    let theirs = ListAsked {
        project: OTHER_PROJECT,
        limit: 50,
    };
    let own = research.actions(&call_in(&birch), theirs).await;
    assert_eq!(own.expect("an answer").expect("actions").len(), 1);
    let elsewhere = research.actions(&call, theirs).await;
    assert_eq!(elsewhere.expect("an answer"), Err(not_found()));
    let empty = research
        .figures(
            &call_in(&birch),
            FiguresAsked {
                project: OTHER_PROJECT,
                days: 30,
            },
        )
        .await;
    assert_eq!(
        empty
            .expect("an answer")
            .expect("figures")
            .run_counts
            .completed,
        0
    );
}

#[test]
fn the_file_is_read_whole() {
    let broken = FakeResearch::from_file(
        "{\"now\": \"2026-03-02T09:00:00Z\", \"projects\": [], \"extra\": 1}",
    );
    let error = broken.expect_err("refused");
    assert!(error.contains("unknown field `extra`"), "{error}");
}
