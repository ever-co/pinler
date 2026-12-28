// SPDX-License-Identifier: Apache-2.0
//! What a run may spend: nothing is paid twice, nothing above its highest price or a budget, and an answer that was paid
//! for is kept.

use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use ever_pinler_core::contract::CallError;
use ever_pinler_core::id::AssistantRunId;
use ever_pinler_core::principal::{Caller, Principal, WorksFor, Workspace};
use ever_pinler_jobs::{Job, JobEnd, JobError};
use ever_pinler_mod_toolbox::ToolboxModule;
use ever_pinler_module_api::Module as _;
use ever_pinler_test_utils::{operator_of, two_workspaces};
use ever_pinler_tool_runner_api::{
    BROKEN_ANSWER, BUSY, KEY_REFUSED, NOT_REACHED, Outcome, PROVIDER_FAILED, TOO_MANY_REQUESTS,
    WORK_FAILED,
};
use sea_orm::ConnectionTrait as _;
use sea_orm::prelude::Uuid;
use serde_json::{Value, json};

use crate::{Server, ZETA, ZETA_EMAIL, ZETA_PEOPLE, answer, costing, found, paid, server, working};

const READ: &str = "page.text.read";
const LIST: &str = "company.profile.search";

/// Reads a page in the background, for five cents.
const ZETA_SLOW: &str = "kind: tool
version: 1
id: zeta.page-read
does: page.text.read
title: Read a page with Zeta
about: Reads the title and the text of a public page in the background.
effect: read
input: { type: object, required: [url], properties: { url: { type: string } } }
request: { method: POST, path: /reads, form: { url: \"${input.url}\" } }
wait: { id: id, poll: \"/reads/${id}\", every: 5s, until: \"state == 'ready'\", failed: \"state == 'failed'\", atMost: 30m }
answer: { form: json, job: { title: page.title, text: page.text } }
price: { per: call, amount: 1, unit: call, usd: 0.05, source: https://zeta.test/terms, checked: 2026-12-20 }
checked: 2026-12-20
";

/// Lists companies, for a cent a row.
const ZETA_LIST: &str = "kind: tool
version: 1
id: zeta.company-list
does: company.profile.search
title: List companies with Zeta
about: Lists companies of a trade.
effect: read
input: { type: object, properties: { trade: { type: string }, limit: { type: integer, minimum: 1, maximum: 500, default: 100 } } }
request: { method: GET, path: /companies, query: { trade: \"${input.trade}\", size: \"${input.limit}\" } }
answer: { form: json, rows: companies, job: { name: name } }
price: { per: row, amount: 1, unit: row, usd: 0.01, most: input.limit, source: https://zeta.test/terms, checked: 2026-12-20 }
checked: 2026-12-20
";

/// Lists companies, for thirty cents however many there are.
const ZETA_FIND: &str = "kind: tool
version: 1
id: zeta.company-find
does: company.profile.search
title: Find companies with Zeta
about: Finds companies of a trade.
effect: read
input: { type: object, properties: { trade: { type: string }, limit: { type: integer, minimum: 1, maximum: 500, default: 100 } } }
request: { method: GET, path: /find, query: { trade: \"${input.trade}\", size: \"${input.limit}\" } }
answer: { form: json, rows: companies, job: { name: name } }
price: { per: call, amount: 1, unit: call, usd: 0.3, source: https://zeta.test/terms, checked: 2026-12-20 }
checked: 2026-12-20
";

fn page() -> Value {
    json!({ "title": "Example", "text": "Example makes examples." })
}

/// A run of the job that reads a page, with these tools in turn.
fn reading(tools: &[&str]) -> Value {
    json!({ "input": { "url": "https://example.com/" }, "tools": tools })
}

/// An error a runner gives for an answer after which nothing is known.
fn lost() -> CallError {
    CallError::outcome_unknown("the service answered 502")
}

impl Server {
    /// The workspace of a test, with these tools of Zeta.
    async fn with_zeta(&self, provider: &str, tools: &[(&str, &str)]) -> Workspace {
        let [acme, _] = two_workspaces();
        let mut files = json!({ "providers/zeta/provider.yaml": provider });
        for (name, tool) in tools {
            files[format!("providers/zeta/tools/{name}.yaml")] = json!(tool);
        }
        let (status, service) = self.put_own(&acme, "zeta", files).await;
        assert_eq!(status, StatusCode::OK, "{service}");
        acme
    }

    /// The run as it is now.
    async fn again(&self, workspace: &Workspace, run: &Value) -> Value {
        let id = run["id"].as_str().expect("an id");
        let (_, run) = self.get(workspace, &format!("/v1/toolbox/runs/{id}")).await;
        run
    }

    /// What today cost so far, with what is held.
    async fn spent(&self, workspace: &Workspace) -> Value {
        let (_, budget) = self.get(workspace, "/v1/toolbox/budget").await;
        budget["spentTodayUsd"].clone()
    }

    /// Does all jobs, also those the others queue, a few times over.
    async fn work_on(&self) {
        for _ in 0..8 {
            self.work(0).await;
        }
    }

    /// Changes the database behind the back of the module.
    async fn change_database(&self, statement: &str) {
        let owner = self.database.owner().await;
        let txn = owner.txn().await.expect("a transaction");
        let done = txn.conn().execute_unprepared(statement).await;
        done.expect("a statement that works");
        txn.commit().await.expect("kept");
    }

    async fn runs_go_away(&self) {
        self.change_database("ALTER TABLE toolbox_runs RENAME TO toolbox_runs_away")
            .await;
    }

    async fn runs_come_back(&self) {
        self.change_database("ALTER TABLE toolbox_runs_away RENAME TO toolbox_runs")
            .await;
    }

    /// The last job of this kind that was queued.
    fn job(&self, kind: &str) -> Job {
        let mut jobs = self.host.jobs().into_iter();
        let last = jobs.rfind(|job| job.kind.to_string() == kind);
        last.expect("a job of this kind")
    }

    async fn try_job(&self, job: &Job) -> Result<(), JobError> {
        let cx = self.host.context(&ToolboxModule);
        let mut declared = ToolboxModule.jobs().into_iter();
        let declared = declared.find(|one| one.kind == job.kind);
        declared.expect("a kind").handler.run(&cx, job).await
    }

    async fn end_job(&self, job: &Job, end: &JobEnd) {
        let cx = self.host.context(&ToolboxModule);
        let mut declared = ToolboxModule.jobs().into_iter();
        let declared = declared.find(|one| one.kind == job.kind);
        let handler = declared.expect("a kind").handler;
        handler.ended(&cx, job, end).await.expect("told");
    }
}

#[tokio::test]
async fn work_is_asked_about_again_after_a_question_without_an_answer() {
    let server = server("own").await;
    let acme = server.with_zeta(ZETA, &[("page-read", ZETA_SLOW)]).await;
    let asked = reading(&["zeta.page-read", "epsilon.page-read"]);
    let (status, run) = server.run_job(&acme, READ, asked).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{run}");
    server.runner.run_answers(Ok(answer(working())));
    server.runner.run_answers(Ok(paid(found(page()))));
    let too_many = CallError {
        wait_seconds: Some(2),
        ..CallError::permanent(TOO_MANY_REQUESTS, "the service takes 1 call a second")
    };
    let no_answers = [
        too_many,
        CallError::permanent(BUSY, "the service answered 503"),
        lost(),
        CallError::permanent(PROVIDER_FAILED, "the service answered 418"),
        CallError::permanent(KEY_REFUSED, "the service answered 401"),
    ];
    for error in no_answers {
        server.runner.poll_answers(Err(error));
    }
    let slow = costing(found(page()), 0.05);
    server.runner.poll_answers(Ok(slow));
    server.work_on().await;
    let mut expected = vec!["poll list 1"; 7];
    expected[0] = "run zeta.page-read";
    assert_eq!(server.runner.calls(), expected, "no second tool is paid");
    let run = server.again(&acme, &run).await;
    let ended = (&run["state"], &run["costUsd"], &run["tried"]);
    assert_eq!(ended, (&json!("found"), &json!(0.05), &json!([])), "{run}");
}

#[tokio::test]
async fn work_that_goes_on_past_its_longest_time_is_counted_and_ends_the_run() {
    for last in [
        Ok(answer(working())),
        Err(CallError::permanent(BUSY, "the service answered 503")),
    ] {
        let server = server("own").await;
        let acme = server.with_zeta(ZETA, &[("page-read", ZETA_SLOW)]).await;
        let asked = reading(&["zeta.page-read", "epsilon.page-read"]);
        let (_, run) = server.run_job(&acme, READ, asked).await;
        server.runner.run_answers(Ok(answer(working())));
        server.runner.run_answers(Ok(paid(found(page()))));
        server.work(0).await;
        server.host.clock().advance(time::Duration::minutes(31));
        server.runner.poll_answers(last);
        server.work_on().await;
        let calls = server.runner.calls();
        assert_eq!(calls, ["run zeta.page-read", "poll list 1"]);
        let run = server.again(&acme, &run).await;
        let ended = (&run["state"], &run["error"]["code"]);
        assert_eq!(ended, (&json!("failed"), &json!("too_long")), "{run}");
        assert_eq!(server.spent(&acme).await, json!(0.05), "it may be paid for");
    }
}

/// A program may set the first limit or a lower one. More to spend is for a person to say.
#[tokio::test]
async fn no_key_and_no_assistant_raises_a_budget_or_takes_a_limit_away() {
    let server = server("made-up").await;
    let [acme, _] = two_workspaces();
    let assistant = Caller::Assistant {
        assistant: None,
        run: AssistantRunId(Uuid::from_u128(4)),
        works_for: WorksFor::LocalOwner,
    };
    for caller in [Caller::OperatorKey, assistant] {
        let program = Principal {
            workspace: acme.clone(),
            caller,
        };
        let first = json!({ "dayUsd": 5, "monthUsd": 50 });
        let (status, set) = server.put_budget_as(&program, first).await;
        assert_eq!(status, StatusCode::OK, "the first budget: {set}");
        let limits = &set["limits"];
        for more in [
            json!({ "dayUsd": 6, "monthUsd": 50 }),
            json!({ "dayUsd": 5, "monthUsd": 50.01 }),
            json!({ "dayUsd": 4 }),
            json!({ "monthUsd": 40 }),
            json!({}),
        ] {
            let (status, refused) = server.put_budget_as(&program, more.clone()).await;
            let answered = (status, &refused["code"]);
            let expected = (StatusCode::FORBIDDEN, &json!("person_required"));
            assert_eq!(answered, expected, "{more}: {refused}");
            let (_, budget) = server.get(&acme, "/v1/toolbox/budget").await;
            assert_eq!(&budget["limits"], limits, "{more} changed nothing");
        }
        let less = json!({ "dayUsd": 4, "monthUsd": 50 });
        let (status, lower) = server.put_budget_as(&program, less).await;
        assert_eq!(status, StatusCode::OK, "a lower one: {lower}");

        let more = json!({ "dayUsd": 60, "monthUsd": 500 });
        let (status, raised) = server.put_budget(&acme, more).await;
        assert_eq!(status, StatusCode::OK, "a person: {raised}");
        let (status, gone) = server.put_budget(&acme, json!({})).await;
        let none = (StatusCode::OK, &json!([]));
        assert_eq!((status, &gone["limits"]), none, "a person: {gone}");
    }
}

#[tokio::test]
async fn a_question_about_work_is_free_so_no_budget_stops_it() {
    let server = server("own").await;
    let acme = server.with_zeta(ZETA, &[("page-read", ZETA_SLOW)]).await;
    server.put_budget(&acme, json!({ "dayUsd": 1 })).await;
    let asked = reading(&["epsilon.page-read", "zeta.page-read"]);
    server.runner.run_answers(Ok(answer(Outcome::Nothing)));
    let (_, run) = server.run_job(&acme, READ, asked).await;
    server.runner.run_answers(Ok(answer(working())));
    server.work(0).await;
    server.put_budget(&acme, json!({ "dayUsd": 0.01 })).await;
    let slow = costing(found(page()), 0.05);
    server.runner.poll_answers(Ok(slow));
    server.work_on().await;
    let run = server.again(&acme, &run).await;
    let ended = (&run["state"], &run["costUsd"]);
    assert_eq!(ended, (&json!("found"), &json!(0.05)), "{run}");
}

#[tokio::test]
async fn work_that_the_service_says_failed_passes_the_run_on() {
    let server = server("own").await;
    let acme = server.with_zeta(ZETA, &[("page-read", ZETA_SLOW)]).await;
    let asked = reading(&["zeta.page-read", "epsilon.page-read"]);
    let (_, run) = server.run_job(&acme, READ, asked).await;
    server.runner.run_answers(Ok(answer(working())));
    let failed = CallError::permanent(WORK_FAILED, "the service says that the work failed");
    server.runner.poll_answers(Err(failed));
    server.runner.run_answers(Ok(paid(found(page()))));
    server.work_on().await;
    let calls = server.runner.calls();
    let expected = ["run zeta.page-read", "poll list 1", "run epsilon.page-read"];
    assert_eq!(calls, expected);
    let run = server.again(&acme, &run).await;
    let left = (&run["tried"][0]["code"], &run["tried"][0]["reason"]);
    let sentence = json!("The service says that its work failed.");
    assert_eq!(left, (&json!("work_failed"), &sentence), "{run}");
    assert_eq!(server.spent(&acme).await, json!(0.01));
}

#[tokio::test]
async fn a_question_that_failed_for_good_is_asked_anew_while_the_work_has_time() {
    let server = server("own").await;
    let acme = server.with_zeta(ZETA, &[("page-read", ZETA_SLOW)]).await;
    let (_, run) = server
        .run_job(&acme, READ, reading(&["zeta.page-read"]))
        .await;
    server.runner.run_answers(Ok(answer(working())));
    server.work(0).await;
    let question = server.job("ask-about-work");
    let failed = JobEnd::Failed {
        log: "the database was away".to_owned(),
    };
    server.end_job(&question, &failed).await;
    let now = server.again(&acme, &run).await;
    assert_eq!(now["state"], json!("working"), "{now}");
    let next = server.job("ask-about-work");
    assert_ne!(next.id, question.id, "another question is queued");
    let slow = costing(found(page()), 0.05);
    server.runner.poll_answers(Ok(slow));
    server.try_job(&next).await.expect("done");
    let now = server.again(&acme, &run).await;
    assert_eq!(now["state"], json!("found"), "{now}");
}

#[tokio::test]
async fn an_answer_that_leaves_the_outcome_unknown_is_counted_and_ends_the_run() {
    let broken = CallError::permanent(BROKEN_ANSWER, "the answer is no JSON");
    let away = CallError::retry(CallError::ANSWER_LOST, "no answer came");
    for (error, code) in [
        (lost(), "outcome_unknown"),
        (broken, BROKEN_ANSWER),
        (away, "outcome_unknown"),
    ] {
        let server = server("own").await;
        let [acme, _] = two_workspaces();
        server.runner.run_answers(Err(error));
        server.runner.run_answers(Ok(answer(found(page()))));
        let asked = reading(&["epsilon.page-read", "delta.page-read"]);
        let (_, run) = server.run_job(&acme, READ, asked).await;
        let calls = server.runner.calls();
        assert_eq!(calls, ["run epsilon.page-read"], "{code}");
        let ended = (&run["state"], &run["error"]["code"]);
        assert_eq!(ended, (&json!("failed"), &json!(code)), "{run}");
        assert_eq!(server.spent(&acme).await, json!(0.01), "{code}");
    }
}

#[tokio::test]
async fn a_free_service_without_an_answer_passes_the_run_on() {
    let server = server("own").await;
    let [acme, _] = two_workspaces();
    server.runner.run_answers(Err(lost()));
    server.runner.run_answers(Ok(paid(found(page()))));
    let asked = reading(&["delta.page-read", "epsilon.page-read"]);
    let (_, run) = server.run_job(&acme, READ, asked).await;
    assert_eq!(run["state"], json!("found"), "{run}");
    let calls = server.runner.calls();
    assert_eq!(calls, ["run delta.page-read", "run epsilon.page-read"]);
}

#[tokio::test]
async fn a_service_that_was_not_reached_did_nothing() {
    let server = server("own").await;
    let [acme, _] = two_workspaces();
    let away = CallError::permanent(NOT_REACHED, "connection refused");
    server.runner.run_answers(Err(away));
    server.runner.run_answers(Ok(answer(found(page()))));
    let asked = reading(&["epsilon.page-read", "delta.page-read"]);
    let (_, run) = server.run_job(&acme, READ, asked).await;
    let left = &run["tried"][0]["reason"];
    let sentence = json!("The service could not be reached. Try again later.");
    assert_eq!((&run["state"], left), (&json!("found"), &sentence), "{run}");
    assert_eq!(server.spent(&acme).await, json!(0.0));
}

#[tokio::test]
async fn a_price_by_the_row_counts_every_row_a_run_may_give() {
    let server = server("made-up").await;
    let provider = ZETA.replace("[web]", "[company]");
    let acme = server
        .with_zeta(&provider, &[("company-list", ZETA_LIST)])
        .await;
    let asked =
        |input: Value| json!({ "input": input, "tools": ["zeta.company-list"], "mostUsd": 0.05 });
    let rows = json!([{ "name": "Roe Bakery" }]);
    for _ in 0..2 {
        server.runner.run_answers(Ok(paid(found(rows.clone()))));
    }
    let hundred = asked(json!({ "trade": "bakery" }));
    let (status, refused) = server.run_job(&acme, LIST, hundred).await;
    assert_eq!(
        (status, &refused["code"]),
        (StatusCode::CONFLICT, &json!("no_tool")),
        "100 rows can cost a dollar: {refused}"
    );
    assert_eq!(server.runner.calls(), Vec::<String>::new());
    let five = asked(json!({ "trade": "bakery", "limit": 5 }));
    let (status, run) = server.run_job(&acme, LIST, five).await;
    assert_eq!(
        (status, &run["state"]),
        (StatusCode::OK, &json!("found")),
        "{run}"
    );
}

#[tokio::test]
async fn the_next_tool_is_chosen_and_left_out_by_what_this_input_costs() {
    let server = server("made-up").await;
    let provider = ZETA.replace("[web]", "[company]");
    let tools = [("company-list", ZETA_LIST), ("company-find", ZETA_FIND)];
    let acme = server.with_zeta(&provider, &tools).await;
    let hundred = json!({ "input": { "trade": "bakery" } });
    let (_, run) = server.run_job(&acme, LIST, hundred).await;
    let next = json!(["zeta.company-find", "zeta.company-list"]);
    assert_eq!(run["nextTools"], next, "the cheaper one first: {run}");

    let forty = json!({
        "input": { "trade": "bakery", "limit": 40 },
        "tools": ["zeta.company-find", "zeta.company-list"],
        "mostUsd": 0.5
    });
    server
        .runner
        .run_answers(Ok(costing(Outcome::Nothing, 0.3)));
    server
        .runner
        .run_answers(Ok(costing(found(json!([])), 0.4)));
    let (_, run) = server.run_job(&acme, LIST, forty).await;
    let calls = server.runner.calls();
    assert_eq!(
        calls,
        ["run zeta.company-find"],
        "0.30 and 0.40 are more than 0.50"
    );
    let passed = json!([{
        "tool": "zeta.company-list", "state": "skipped",
        "reason": "It would pass the highest price of the run.", "calls": 0
    }]);
    let ended = (&run["state"], &run["tool"], &run["costUsd"], &run["tried"]);
    let expected = (
        &json!("nothing"),
        &json!("zeta.company-find"),
        &json!(0.3),
        &passed,
    );
    assert_eq!(ended, expected, "{run}");
}

#[tokio::test]
async fn a_paid_answer_is_kept_when_the_database_is_away_for_a_moment() {
    let server = server("own").await;
    let [acme, _] = two_workspaces();
    server.runner.run_answers(Ok(paid(found(page()))));
    server.runner.stop_at("run epsilon.page-read");
    let asked = server.run_job(&acme, READ, reading(&["epsilon.page-read"]));
    let away = async {
        server.runner.stopped().await;
        server.runs_go_away().await;
        server.runner.go_on();
        tokio::time::sleep(Duration::from_millis(1500)).await;
        server.runs_come_back().await;
    };
    let ((status, run), ()) = tokio::join!(asked, away);
    let ended = (status, &run["state"], &run["result"], &run["costUsd"]);
    let expected = (StatusCode::OK, &json!("found"), &page(), &json!(0.01));
    assert_eq!(ended, expected, "{run}");
}

#[tokio::test]
async fn a_run_waits_for_the_database_before_anything_is_paid() {
    let server = server("own").await;
    let acme = server.with_zeta(ZETA, &[("page-read", ZETA_SLOW)]).await;
    let (_, run) = server
        .run_job(&acme, READ, reading(&["zeta.page-read"]))
        .await;
    let first = server.job("run-tool");
    server.runs_go_away().await;
    let waits = server.try_job(&first).await;
    assert!(matches!(waits, Err(JobError::NotNow { .. })), "{waits:?}");
    server.runs_come_back().await;
    assert_eq!(server.runner.calls(), Vec::<String>::new());
    server.runner.run_answers(Ok(answer(working())));
    server.try_job(&first).await.expect("done");
    let run = server.again(&acme, &run).await;
    assert_eq!(run["state"], json!("working"), "{run}");
    assert_eq!(server.runner.calls(), ["run zeta.page-read"]);
}

#[tokio::test]
async fn a_run_whose_first_call_was_never_made_holds_nothing() {
    let server = server("own").await;
    let acme = server.with_zeta(ZETA, &[("page-read", ZETA_SLOW)]).await;
    let (_, run) = server
        .run_job(&acme, READ, reading(&["zeta.page-read"]))
        .await;
    assert_eq!(server.spent(&acme).await, json!(0.05), "held");
    let first = server.job("run-tool");
    server.end_job(&first, &JobEnd::Cancelled).await;
    let run = server.again(&acme, &run).await;
    let ended = (&run["state"], &run["error"]["code"]);
    assert_eq!(ended, (&json!("failed"), &json!("not_started")), "{run}");
    assert_eq!(server.spent(&acme).await, json!(0.0));
}

#[tokio::test]
async fn no_tool_is_asked_for_a_run_that_ended_already() {
    let server = server("own").await;
    let [acme, _] = two_workspaces();
    server.runner.run_answers(Ok(answer(Outcome::Nothing)));
    server.runner.run_answers(Ok(paid(found(page()))));
    server.runner.stop_at("run delta.page-read");
    let asked = reading(&["delta.page-read", "epsilon.page-read"]);
    let asked = server.run_job(&acme, READ, asked);
    let ended = async {
        server.runner.stopped().await;
        server.runner.stop_at("price epsilon.page-read");
        server.runner.go_on();
        server.runner.stopped().await;
        server.work(0).await;
        server.runner.go_on();
    };
    let ((_, run), ()) = tokio::join!(asked, ended);
    let calls = server.runner.calls();
    assert_eq!(calls, ["run delta.page-read"], "{run}");
    let ended = (&run["state"], &run["error"]["code"]);
    assert_eq!(ended, (&json!("failed"), &json!("not_started")), "{run}");
}

#[tokio::test]
async fn no_further_tool_is_asked_for_a_person_who_is_erased_between_two_tools() {
    let server = server("own").await;
    let acme = server.with_zeta(ZETA, &[("page-read", ZETA_SLOW)]).await;
    let missed = costing(Outcome::Nothing, 0.01);
    server.runner.run_answers(Ok(missed));
    let asked = reading(&["epsilon.page-read", "zeta.page-read"]);
    let (_, run) = server.run_job(&acme, READ, asked).await;
    assert_eq!(run["tool"], "zeta.page-read", "the next one waits: {run}");
    let erase = "UPDATE toolbox_runs SET person_gone = true";
    server.change_database(erase).await;
    server.work_on().await;
    let run = server.again(&acme, &run).await;
    assert_eq!(server.runner.calls(), ["run epsilon.page-read"], "{run}");
    let left = (&run["state"], &run["tool"], &run["costUsd"], &run["input"]);
    let paid = json!("epsilon.page-read");
    assert_eq!(
        left,
        (&json!("erased"), &paid, &json!(0.01), &json!({})),
        "{run}"
    );
}

#[tokio::test]
async fn people_search_turned_off_during_a_run_stops_its_next_tool() {
    let server = server("made-up").await;
    let other = ZETA_EMAIL.replace("zeta.email-find", "zeta.email-guess");
    let tools = [("email-find", ZETA_EMAIL), ("email-guess", &other)];
    let acme = server.with_zeta(ZETA_PEOPLE, &tools).await;
    let owner = operator_of(&acme);
    let purpose = "Find the work addresses of buyers who asked us for a demo.";
    let on = json!({ "on": true, "purpose": purpose });
    server.put_people(&owner, on).await;
    server.runner.run_answers(Ok(answer(Outcome::Nothing)));
    let email = json!({ "email": "jane@roe.test" });
    server.runner.run_answers(Ok(paid(found(email))));
    server.runner.stop_at("run zeta.email-find");
    let input = json!({ "domain": "roe.test", "fullName": "Jane Roe" });
    let asked = json!({ "input": input, "tools": ["zeta.email-find", "zeta.email-guess"] });
    let asked = server.run_job(&acme, "people.email.find", asked);
    let turned_off = async {
        server.runner.stopped().await;
        server.put_people(&owner, json!({ "on": false })).await;
        server.runner.go_on();
    };
    let ((_, run), ()) = tokio::join!(asked, turned_off);
    assert_eq!(server.runner.calls(), ["run zeta.email-find"], "{run}");
    let left = (&run["state"], &run["tried"][0]["reason"]);
    let sentence = json!("People search is off in this workspace.");
    assert_eq!(left, (&json!("nothing"), &sentence), "{run}");
}

#[tokio::test]
async fn a_run_goes_on_when_the_page_that_asked_is_closed() {
    let server = server("own").await;
    let [acme, _] = two_workspaces();
    server.runner.run_answers(Ok(paid(found(page()))));
    server.runner.stop_at("run epsilon.page-read");
    let asked = server.run_job(&acme, READ, reading(&["epsilon.page-read"]));
    server.go_away(asked).await;
    server.runner.go_on();
    let ended = async {
        loop {
            let (_, runs) = server.get(&acme, "/v1/toolbox/runs").await;
            if runs[0]["state"] != "working" {
                return runs[0].clone();
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    let ended = tokio::time::timeout(Duration::from_secs(5), ended).await;
    let run = ended.expect("the run ends though nobody waits for it");
    let kept = (&run["state"], &run["result"], &run["costUsd"]);
    assert_eq!(kept, (&json!("found"), &page(), &json!(0.01)), "{run}");
}

#[tokio::test]
async fn a_recipe_ends_after_a_lost_answer_and_counts_its_price() {
    let server = server("made-up").await;
    let tools = [("email-find", ZETA_EMAIL)];
    let acme = server.with_zeta(ZETA_PEOPLE, &tools).await;
    let purpose = "Find the work addresses of buyers who asked us for a demo.";
    let on = json!({ "on": true, "purpose": purpose });
    server.put_people(&operator_of(&acme), on).await;
    let companies = json!([
        { "name": "Roe Bakery", "domain": "roe.test" },
        { "name": "Poe Pies", "domain": "poe.test" }
    ]);
    server.runner.run_answers(Ok(answer(found(companies))));
    server.runner.run_answers(Err(lost()));
    let email = json!({ "email": "jane@poe.test" });
    server.runner.run_answers(Ok(costing(found(email), 0.02)));
    let asked = json!({ "input": { "trade": "bakery", "person": "Jane Roe" } });
    let request = Request::post("/v1/toolbox/recipes/lead-list/runs")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(asked.to_string()))
        .expect("a request");
    let (status, started) = server.send(&operator_of(&acme), request).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{started}");
    server.work_on().await;
    let calls = server.runner.calls();
    assert_eq!(calls, ["run gamma.list-build", "run zeta.email-find"]);
    let id = started["id"].as_str().expect("an id");
    let (_, run) = server
        .get(&acme, &format!("/v1/toolbox/recipe-runs/{id}"))
        .await;
    let ended = (&run["state"], &run["costUsd"]);
    assert_eq!(ended, (&json!("failed"), &json!(0.01)), "{run}");
}
