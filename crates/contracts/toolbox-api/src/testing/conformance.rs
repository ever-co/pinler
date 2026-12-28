// SPDX-License-Identifier: Apache-2.0
//! What every implementation of this contract holds to. The module and the fake run the same suite:
//!
//! ```ignore
//! #[tokio::test]
//! async fn a_key_is_paid_once() {
//!     conformance::repeating(&ModuleBench::new().await).await;
//! }
//! ```
//!
//! Each function wants a bench of its own, without any run, whose tools do the jobs of [`jobs`](super::jobs) at the price
//! and with the answer the file says.

use std::slice;
use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract::{Call, Nothing};
use ever_pinler_core::name::{ModuleId, RecordKind};
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::record::RecordRef;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{CountedIds, call_in, join_all, two_workspaces};
use serde_json::json;
use time::Duration;

use super::{MadeUpAnswer, input_of, jobs, start_of};
use crate::{
    AskPrice, JobPrice, JobRun, MAX_READ, PeopleSearch, ReadRuns, RunFinished, RunState, StartRun,
    ToolRunId, ToolboxJobs,
};

const PURPOSE: &str = "Find the right person at companies that asked us for a price.";
const COMPANIES: &str = "company.find";
const LONG_WORK: &str = "company.similar";
const PEOPLE: &str = "people.find";
const ADDRESS: &str = "email.find";
const NO_PRICE: &str = "site.technology.users";
const LOST: &str = "site.text.read";
const BUSY: &str = "site.shot.take";
const NO_TOOL: &str = "code.find";

/// What a question about the state of long work gets in place of an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unanswered {
    /// The service takes no more questions for now.
    TooMany,
    /// The answer was lost on its way.
    Lost,
}

/// What a suite needs of the thing it tests: its service, and what stands around it.
#[async_trait]
pub trait Bench: Sync {
    /// The service under test.
    fn toolbox(&self) -> Arc<dyn ToolboxJobs>;

    /// Makes a project in this workspace, and the workspace when it is not there.
    async fn add_project(&self, workspace: &Workspace) -> ProjectId;

    /// Somebody of the workspaces who starts runs.
    fn actor(&self) -> Actor;

    /// An owner turns people search on with a purpose, or off.
    async fn set_people_search(&self, workspace: &Workspace, purpose: Option<&str>);

    /// An owner says what the runs of the workspace may cost in a month, in US dollars.
    async fn set_budget(&self, workspace: &Workspace, month_usd: f64);

    /// The services end the long work of this workspace, and the toolbox gets to know it.
    async fn finish(&self, workspace: &Workspace);

    /// The toolbox asks the services once how far the long work of this workspace is, and gets this.
    async fn ask_in_vain(&self, workspace: &Workspace, gets: Unanswered);

    /// The longest time of the long work of this workspace is over, the services still work on it, and the toolbox gets
    /// to know it.
    async fn run_out_of_time(&self, workspace: &Workspace);

    /// The time of every run of this workspace that ended is over, and whatever erases them has worked.
    async fn time_is_over(&self, workspace: &Workspace);

    /// Somebody that runs of this workspace were made for is erased.
    async fn erase_person(&self, workspace: &Workspace, person: &RecordRef);

    /// How many calls the services got for this workspace. Asking for a price is none, and neither is asking how far long
    /// work is.
    async fn calls(&self, workspace: &Workspace) -> u32;

    /// The events [`RunFinished`] that were sent for this workspace, the oldest first.
    async fn finished(&self, workspace: &Workspace) -> Vec<RunFinished>;
}

/// A project of Acme, with what the steps below need.
struct Desk<'a, B> {
    bench: &'a B,
    toolbox: Arc<dyn ToolboxJobs>,
    acme: Workspace,
    birch: Workspace,
    project: ProjectId,
    call: Call,
}

impl<'a, B: Bench> Desk<'a, B> {
    async fn new(bench: &'a B) -> Self {
        let [acme, birch] = two_workspaces();
        Self {
            project: bench.add_project(&acme).await,
            toolbox: bench.toolbox(),
            call: call_in(&acme),
            bench,
            acme,
            birch,
        }
    }

    async fn with_people(bench: &'a B) -> Self {
        let desk = Self::new(bench).await;
        bench.set_people_search(&desk.acme, Some(PURPOSE)).await;
        desk
    }

    fn start(&self, job: &str, count: u64) -> StartRun {
        StartRun {
            project: self.project,
            actor: self.bench.actor(),
            ..start_of(job, count)
        }
    }

    async fn asked(&self, start: StartRun) -> Result<JobRun, Problem> {
        let answer = self.toolbox.run(&self.call, start).await;
        answer.expect("an answer")
    }

    async fn run(&self, job: &str, count: u64) -> JobRun {
        let answer = self.asked(self.start(job, count)).await;
        answer.expect("a run")
    }

    async fn price(&self, job: &str) -> Result<JobPrice, Problem> {
        let ask = AskPrice {
            project: self.project,
            job: job.to_owned(),
            input: input_of(job),
        };
        let answer = self.toolbox.price(&self.call, ask).await;
        answer.expect("an answer")
    }

    async fn read_in(&self, workspace: &Workspace, ask: ReadRuns) -> Vec<JobRun> {
        let answer = self.toolbox.read(&call_in(workspace), ask).await;
        answer.expect("an answer")
    }

    async fn read(&self, id: ToolRunId) -> Vec<JobRun> {
        let ask = ReadRuns {
            project: self.project,
            ids: vec![id],
            keys: Vec::new(),
        };
        self.read_in(&self.acme, ask).await
    }

    async fn calls(&self) -> u32 {
        self.bench.calls(&self.acme).await
    }

    async fn finished(&self) -> Vec<RunFinished> {
        self.bench.finished(&self.acme).await
    }
}

/// The code and the sentence of a refusal.
fn words(problem: Problem) -> (u16, String, String) {
    (problem.status, problem.code.to_string(), problem.message)
}

fn told(run: &JobRun) -> RunFinished {
    RunFinished {
        run_id: run.id,
        project_id: Some(run.project),
        job: Some(run.job.clone()),
        state: run.state,
        personal: run.personal,
    }
}

/// A price is the most a job can cost. One nobody knows is said to be unknown, and no service is asked for it.
pub async fn pricing(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let price = |most_usd, waits| Ok(JobPrice { most_usd, waits });
    assert_eq!(desk.price(COMPANIES).await, price(Some(0.02), false));
    assert_eq!(desk.price(LONG_WORK).await, price(Some(0.02), true));
    assert_eq!(desk.price(NO_PRICE).await, price(None, false), "not free");
    assert_eq!(desk.calls().await, 0, "nothing was called");
}

/// What cannot run says why in the words of the toolbox, costs nothing, and leaves its key free.
pub async fn refusing(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let conflict = |code: &str, sentence: &str| (409, code.to_owned(), sentence.to_owned());
    let unknown = (404, "not_found".to_owned(), "Job was not found.".to_owned());
    let people = conflict(
        "people_search_off",
        "People search is off in this workspace. An owner turns it on once and names its purpose.",
    );
    let no_tool = conflict(
        "no_tool",
        "No tool of this job can run with this input and price yet: connect a service that does it.",
    );
    let refusals = [
        ("company.invent", &unknown),
        (PEOPLE, &people),
        (ADDRESS, &people),
        (NO_TOOL, &no_tool),
    ];
    for (job, expected) in refusals {
        let priced = desk.price(job).await.expect_err("no price");
        assert_eq!(&words(priced), expected, "the price of {job}");
        let start = desk.asked(desk.start(job, 1)).await;
        assert_eq!(&words(start.expect_err("no run")), expected, "{job}");
    }

    let mut wrong = desk.start(COMPANIES, 1);
    wrong.input.remove("words");
    let refused = desk.asked(wrong).await.expect_err("no words");
    assert_eq!(
        words(refused.clone()),
        (
            400,
            "validation_failed".to_owned(),
            "Check the input of the job.".to_owned()
        )
    );
    assert_eq!(refused.errors[0].path, "words");

    for (job, most) in [(COMPANIES, 0.01), (NO_PRICE, 5.0)] {
        let cheap = StartRun {
            most_usd: Some(most),
            ..desk.start(job, 1)
        };
        let refused = desk.asked(cheap).await.expect_err("above its highest");
        assert_eq!(words(refused), no_tool, "{job} for {most}");
    }
    assert_eq!((desk.calls().await, desk.finished().await), (0, Vec::new()));

    let run = desk.run(COMPANIES, 1).await;
    assert_eq!(run.state, RunState::Found, "the key was free");
}

/// A run says what came of it, for whom, from where and at what cost, and tells the others once.
pub async fn running(bench: &impl Bench) {
    let desk = Desk::with_people(bench).await;
    let start = StartRun {
        most_usd: Some(0.02),
        ..desk.start(COMPANIES, 1)
    };
    let run = desk.asked(start.clone()).await.expect("a run");
    let known = jobs();
    let tool = known[0].tool.as_ref().expect("its tool");
    let found = MadeUpAnswer::Found {
        result: run.result.clone().expect("a result"),
        cost_usd: run.cost_usd,
    };
    assert_eq!((run.state, &found), (RunState::Found, &tool.answer));
    assert_eq!((&run.key, &run.job), (&start.key, &start.job));
    assert_eq!(
        (run.project, &run.what_for),
        (desk.project, &start.what_for)
    );
    let used = (
        run.tool.id.as_str(),
        run.tool.service.as_str(),
        run.tool.host.as_str(),
    );
    let expected = (tool.id.as_str(), tool.service.as_str(), tool.host.as_str());
    assert_eq!(used, expected, "for the source of what is saved");
    assert_eq!(run.failure, None);
    assert!(!run.personal && run.finished_at.is_some(), "it ended");

    let nothing = desk.run(ADDRESS, 2).await;
    assert_eq!((nothing.state, &nothing.result), (RunState::Nothing, &None));
    assert_eq!(nothing.failure, None, "nothing to find is no failure");

    let busy = desk.run(BUSY, 3).await;
    let failure = busy.failure.as_ref().expect("why it failed");
    assert_eq!(
        (busy.state, failure.code.as_str()),
        (RunState::Failed, "busy")
    );
    assert_eq!(failure.message, "The service is busy. Try again later.");
    assert!(failure.outcome_known, "nothing was done");

    let expected = [&run, &nothing, &busy].map(told);
    assert_eq!(desk.finished().await, expected, "each told once");
}

/// One key is one run of a workspace, however often and however fast it is asked, and it is paid once.
pub async fn repeating(bench: &impl Bench) {
    let desk = Desk::with_people(bench).await;
    let start = desk.start(PEOPLE, 1);
    let at_once = (0..20).map(|_| desk.asked(start.clone()));
    let answers = join_all(at_once).await.into_iter();
    let ids: Vec<ToolRunId> = answers.map(|run| run.expect("a run").id).collect();
    assert_eq!(ids, vec![ids[0]; 20], "20 at once");
    assert_eq!(desk.calls().await, 1, "one call");

    bench.set_people_search(&desk.acme, None).await;
    let again = StartRun {
        most_usd: Some(0.0),
        ..start.clone()
    };
    let again = desk.asked(again).await.expect("the first run");
    assert_eq!(
        (again.id, again.state),
        (ids[0], RunState::Found),
        "nothing refuses a run that was paid"
    );

    let mut other = start.clone();
    other
        .input
        .insert("role".to_owned(), "Head of Sales".into());
    let error = desk.toolbox.run(&desk.call, other).await;
    assert_eq!(error.expect_err("a mistake").code, "key_in_use");

    let project = bench.add_project(&desk.birch).await;
    let theirs = StartRun {
        project,
        ..desk.start(COMPANIES, 1)
    };
    let theirs = desk.toolbox.run(&call_in(&desk.birch), theirs).await;
    let theirs = theirs.expect("an answer").expect("a run of their own");
    assert_ne!(theirs.id, ids[0], "a key of another workspace");
    let next = desk.run(COMPANIES, 2).await;
    assert_ne!(next.id, ids[0], "another key");
    assert_eq!(desk.calls().await, 2);
}

/// Long work answers at once, says that it goes on, and ends once.
pub async fn waiting(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let run = desk.run(LONG_WORK, 1).await;
    assert_eq!((run.state, run.finished_at), (RunState::Working, None));
    assert_eq!(run.result, None);
    assert_eq!(desk.finished().await, [], "it goes on");
    bench.finish(&desk.acme).await;
    let [ended] = desk.read(run.id).await.try_into().expect("the run");
    assert_eq!((ended.id, ended.state), (run.id, RunState::Found));
    assert_eq!(ended.cost_usd, Some(0.01), "what it did cost");
    assert_eq!(desk.run(LONG_WORK, 1).await, ended, "asked by its key");
    bench.finish(&desk.acme).await;
    assert_eq!(desk.finished().await, [told(&ended)], "told once");
    assert_eq!(desk.calls().await, 1, "paid once");
}

/// After a lost answer the work may be paid for, so nothing asks again by itself.
pub async fn losing(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let run = desk.run(LOST, 1).await;
    let failure = run.failure.as_ref().expect("why it failed");
    assert_eq!(run.state, RunState::Failed);
    assert!(!failure.outcome_known, "nobody knows");
    assert_eq!(
        failure.message,
        "The service did not answer in time. It may have done the work, so the run was not tried again."
    );
    assert_eq!(desk.run(LOST, 1).await, run, "the same key");
    assert_eq!(desk.calls().await, 1);
    let wanted = desk.run(LOST, 2).await;
    assert_ne!(wanted.id, run.id, "a person wants it again");
    assert_eq!(desk.calls().await, 2);
}

/// A run is read in its own project, by its id or by its key, and by nobody else.
pub async fn reading(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let first = desk.run(COMPANIES, 1).await;
    let second = desk.run(COMPANIES, 2).await;
    let elsewhere = bench.add_project(&desk.acme).await;
    let third = StartRun {
        project: elsewhere,
        ..desk.start(COMPANIES, 3)
    };
    let third = desk.asked(third).await.expect("a run");
    let ask = ReadRuns {
        project: desk.project,
        ids: vec![
            second.id,
            third.id,
            ToolRunId(CountedIds::nth(0xBAD)),
            first.id,
        ],
        keys: vec![first.key.clone(), third.key.clone(), "nobody".to_owned()],
    };
    let read = desk.read_in(&desk.acme, ask.clone()).await;
    assert_eq!(
        read,
        [first, second],
        "each once, in the order they started"
    );
    let there = ReadRuns {
        project: elsewhere,
        ..ask.clone()
    };
    let read = desk.read_in(&desk.acme, there.clone()).await;
    assert_eq!(read, [third]);
    assert_eq!(desk.read_in(&desk.birch, ask).await, []);
    assert_eq!(desk.read_in(&desk.birch, there).await, []);

    let many = ReadRuns {
        project: desk.project,
        ids: Vec::new(),
        keys: vec!["nobody".to_owned(); MAX_READ + 1],
    };
    let error = desk.toolbox.read(&desk.call, many).await;
    assert_eq!(error.expect_err("a mistake").code, "out_of_range");
    let nameless = StartRun {
        key: String::new(),
        ..desk.start(COMPANIES, 4)
    };
    let error = desk.toolbox.run(&desk.call, nameless).await;
    assert_eq!(error.expect_err("a mistake").code, "out_of_range");
}

/// A field the caller leaves out is in no answer, however and whenever the run is read. A name the job does not give is a
/// mistake that costs nothing.
pub async fn leaving_out(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let without = |names: &[&str], start| StartRun {
        leave_out: names.iter().map(|name| (*name).to_owned()).collect(),
        ..start
    };
    let mistaken = without(&["sight", "site"], desk.start(COMPANIES, 1));
    let refused = desk.asked(mistaken).await.expect_err("no such field");
    let paths: Vec<&str> = refused.errors.iter().map(|one| one.path.as_str()).collect();
    assert_eq!((refused.status, paths), (400, vec!["leave_out.sight"]));
    assert_eq!(desk.calls().await, 0);

    let start = without(&["site"], desk.start(COMPANIES, 1));
    let run = desk.asked(start.clone()).await.expect("the key was free");
    let names = json!([{ "name": "Birch Hotels" }, { "name": "Harbour Inn" }]);
    assert_eq!(run.result, Some(names));
    assert_eq!(desk.read(run.id).await, slice::from_ref(&run));
    assert_eq!(desk.asked(start.clone()).await, Ok(run), "asked again");
    for names in [&[][..], &["name"], &["name", "site"]] {
        let other = without(names, start.clone());
        let error = desk.toolbox.run(&desk.call, other).await;
        let error = error.expect_err("the key had another answer");
        assert_eq!(error.code, "key_in_use", "{names:?}");
    }

    let long = without(&["site"], desk.start(LONG_WORK, 2));
    let working = desk.asked(long).await.expect("a run");
    bench.finish(&desk.acme).await;
    let [ended] = desk.read(working.id).await.try_into().expect("the run");
    assert_eq!(ended.result, Some(json!([{ "name": "Harbour Inn" }])));
    assert_eq!(desk.calls().await, 2);
}

/// People are looked for only where an owner said what for, and what was found about them goes after 30 days.
pub async fn looking_for_people(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let ask = || desk.toolbox.people_search(&desk.call, Nothing {});
    let off = PeopleSearch {
        on: false,
        purpose: None,
    };
    assert_eq!(
        ask().await.expect("an answer"),
        off,
        "until an owner says so"
    );
    bench.set_people_search(&desk.acme, Some(PURPOSE)).await;
    let on = PeopleSearch {
        on: true,
        purpose: Some(PURPOSE.to_owned()),
    };
    assert_eq!(ask().await.expect("an answer"), on);
    let in_birch = call_in(&desk.birch);
    let birch = desk.toolbox.people_search(&in_birch, Nothing {}).await;
    assert_eq!(birch.expect("an answer"), off, "in their own workspace");

    let run = desk.run(PEOPLE, 1).await;
    assert!(run.personal && run.result.is_some(), "somebody was found");
    assert_eq!(run.keep_until - run.started_at, Duration::days(30));
    bench.set_people_search(&desk.acme, None).await;
    assert!(!ask().await.expect("an answer").on);
    let refused = desk.asked(desk.start(PEOPLE, 2)).await;
    assert_eq!(refused.expect_err("off again").code, "people_search_off");
}

/// A run without what was asked and what came of it.
fn erased(run: &JobRun) -> JobRun {
    JobRun {
        state: RunState::Erased,
        result: None,
        failure: None,
        ..run.clone()
    }
}

/// When its time is over, a run keeps its key and its cost and nothing else. Its key is never paid for again.
pub async fn erasing(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let found = desk.run(COMPANIES, 1).await;
    let busy = desk.run(BUSY, 2).await;
    let working = desk.run(LONG_WORK, 3).await;
    let told = desk.finished().await;
    bench.time_is_over(&desk.birch).await;
    let read = desk.read(found.id).await;
    assert_eq!(
        read,
        slice::from_ref(&found),
        "the time of another workspace"
    );
    bench.time_is_over(&desk.acme).await;

    let ask = ReadRuns {
        project: desk.project,
        ids: vec![working.id],
        keys: vec![found.key.clone(), busy.key.clone()],
    };
    let read = desk.read_in(&desk.acme, ask).await;
    let expected = [erased(&found), erased(&busy), working.clone()];
    assert_eq!(read, expected, "one that goes on stays as it is");
    assert_eq!(desk.finished().await, told, "nothing ended again");

    let calls = desk.calls().await;
    let mut again = desk.start(COMPANIES, 1);
    again.input.clear();
    for start in [desk.start(COMPANIES, 1), again] {
        let again = desk.asked(start).await.expect("the first run");
        assert_eq!(again, expected[0], "its key gives it back");
    }
    let other = StartRun {
        key: found.key.clone(),
        ..desk.start(LONG_WORK, 1)
    };
    let error = desk.toolbox.run(&desk.call, other).await;
    assert_eq!(error.expect_err("another job").code, "key_in_use");
    assert_eq!(desk.calls().await, calls, "nobody was called");
}

/// When a person is erased, so is what was asked and found for them, also in a run that goes on.
pub async fn erasing_a_person(bench: &impl Bench) {
    let desk = Desk::with_people(bench).await;
    let person = |number: u64| {
        let module = ModuleId::from_static("people");
        let kind = RecordKind::from_static("contact");
        RecordRef::new(module, kind, CountedIds::nth(0x33_0000 + number))
    };
    let about = |start, who| StartRun {
        what_for: person(who),
        ..start
    };
    let found = desk.asked(about(desk.start(PEOPLE, 1), 1)).await;
    let found = found.expect("a run");
    let working = desk.asked(about(desk.start(LONG_WORK, 2), 1)).await;
    let working = working.expect("a run");
    let other = desk.asked(about(desk.start(PEOPLE, 3), 2)).await;
    let other = other.expect("a run");
    bench.erase_person(&desk.birch, &person(1)).await;
    let read = desk.read(found.id).await;
    assert_eq!(read, slice::from_ref(&found), "erased in another workspace");
    bench.erase_person(&desk.acme, &person(1)).await;
    assert_eq!(desk.read(found.id).await, [erased(&found)]);
    assert_eq!(desk.read(other.id).await, [other], "somebody else");

    bench.finish(&desk.acme).await;
    let [ended] = desk.read(working.id).await.try_into().expect("the run");
    assert_eq!((ended.state, &ended.result), (RunState::Erased, &None));
    assert_eq!(ended.cost_usd, Some(0.01), "it was paid for");
    assert!(ended.finished_at.is_some(), "it came to its end");
    let last = desk.finished().await.pop();
    assert_eq!(last, Some(told(&ended)), "whoever waits hears of the end");
    let again = desk.asked(about(desk.start(LONG_WORK, 2), 1)).await;
    assert_eq!(again.expect("the first run"), ended);
    assert_eq!(desk.calls().await, 3, "each was paid once");
}

/// No run starts that could pass the budget. What goes on, or may be paid for, counts at its most.
pub async fn budgeting(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    bench.set_budget(&desk.acme, 0.05).await;
    let unknown = desk.asked(desk.start(NO_PRICE, 1)).await;
    let expected = "The price of this run is not known, so it cannot be held to the budget.";
    let expected = (409, "price_unknown".to_owned(), expected.to_owned());
    assert_eq!(words(unknown.expect_err("no price")), expected);

    desk.run(LONG_WORK, 2).await;
    desk.run(LOST, 3).await;
    let expected = "This run could pass the budget of the workspace for this month.";
    let expected = (409, "over_budget".to_owned(), expected.to_owned());
    let refused = desk.asked(desk.start(COMPANIES, 4)).await;
    assert_eq!(words(refused.expect_err("0.04 are held")), expected);
    assert!(desk.price(COMPANIES).await.is_ok(), "a price is no run");

    bench.finish(&desk.acme).await;
    let run = desk.run(COMPANIES, 4).await;
    assert_eq!(
        run.state,
        RunState::Found,
        "0.01 came back, and the key was free"
    );
    let refused = desk.asked(desk.start(COMPANIES, 5)).await;
    assert_eq!(words(refused.expect_err("0.05 are spent")), expected);
    assert_eq!(desk.calls().await, 3, "a refused start calls nobody");
}

/// Asking how far long work is costs nothing, so a question without an answer ends nothing: the work is paid for.
pub async fn asking_about_work(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let working = desk.run(LONG_WORK, 1).await;
    assert_eq!(working.state, RunState::Working);
    for gets in [Unanswered::TooMany, Unanswered::Lost, Unanswered::TooMany] {
        bench.ask_in_vain(&desk.acme, gets).await;
        let read = desk.read(working.id).await;
        assert_eq!(
            read,
            slice::from_ref(&working),
            "{gets:?} says nothing of the work"
        );
    }
    assert_eq!(desk.finished().await, []);
    bench.finish(&desk.acme).await;
    let [ended] = desk.read(working.id).await.try_into().expect("the run");
    assert_eq!(ended.state, RunState::Found, "{:?}", ended.failure);
    assert_eq!(desk.finished().await, [told(&ended)]);
    assert_eq!(desk.calls().await, 1, "no other tool was asked");
}

/// Long work that passes its longest time may still be done, and be paid for. Nothing is tried again, and its price
/// counts.
pub async fn running_out_of_time(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    bench.set_budget(&desk.acme, 0.03).await;
    let working = desk.run(LONG_WORK, 1).await;
    bench.run_out_of_time(&desk.acme).await;
    let [ended] = desk.read(working.id).await.try_into().expect("the run");
    assert_eq!((ended.state, &ended.result), (RunState::Failed, &None));
    let failure = ended.failure.clone().expect("why it ended");
    assert!(!failure.outcome_known, "{failure:?}");
    assert_eq!(desk.finished().await, [told(&ended)]);
    let again = desk.asked(desk.start(LONG_WORK, 1)).await;
    assert_eq!(again.expect("the first run"), ended);
    let refused = desk.asked(desk.start(COMPANIES, 2)).await;
    let refused = refused.expect_err("0.02 are held, and this could cost as much");
    assert_eq!(refused.code, "over_budget");
    assert_eq!(desk.calls().await, 1, "no other tool was asked");
}
