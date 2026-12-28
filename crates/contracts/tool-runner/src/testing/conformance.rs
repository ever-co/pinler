// SPDX-License-Identifier: Apache-2.0
//! What every tool runner holds to.
//!
//! ```ignore
//! #[tokio::test]
//! async fn it_keeps_the_rules_of_a_runner() {
//!     conformance::runner(&HttpBench::new()).await;
//! }
//! ```

use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::contract::{Call, CallError, Failure};
use ever_pinler_plugin_api::client::{LARGEST_RESULT, within_size};
use ever_pinler_plugin_api::testing::forms::{Form, both_forms};
use ever_pinler_test_utils::{call_in, two_workspaces};
use serde_json::Value;

use crate::{
    BROKEN_ANSWER, BUSY, INPUT_REFUSED, KEY_REFUSED, NOT_REACHED, OUT_OF_CREDIT, Outcome,
    PROVIDER_FAILED, PollRequest, REFUSED, RunAnswer, RunRequest, TOO_MANY_REQUESTS, ToolRunner,
    WORK_FAILED,
};

/// What a call of a case gives.
#[derive(Debug, Clone, PartialEq)]
pub enum Expected {
    /// A result with this normal answer.
    Found(Option<Value>),
    /// Nothing found.
    Nothing,
    /// Long work that goes on.
    Working,
    /// An error with this code.
    Fails(&'static str),
}

/// One call a runner must answer.
#[derive(Debug, Clone, PartialEq)]
pub struct Case {
    /// What it shows, for the message of a failure.
    pub name: String,
    /// The request.
    pub request: RunRequest,
    /// What the run gives.
    pub run: Expected,
    /// What asking about the work gives, for a run that answers [`Expected::Working`].
    pub poll: Option<Expected>,
}

impl Case {
    /// A case whose run gives this.
    #[must_use]
    pub fn new(name: &str, request: RunRequest, run: Expected) -> Self {
        Self {
            name: name.to_owned(),
            request,
            run,
            poll: None,
        }
    }

    /// Asking about the work it started gives this.
    #[must_use]
    pub fn then(mut self, poll: Expected) -> Self {
        self.poll = Some(poll);
        self
    }
}

/// What the suite needs of the runner it tests.
#[async_trait]
pub trait Bench: Send + Sync {
    /// The runner under test, the services behind it played by the bench.
    fn runner(&self) -> Arc<dyn ToolRunner>;

    /// The cases it answers.
    fn cases(&self) -> Vec<Case>;

    /// The credentials the runner holds. None of them may show in an error.
    fn secrets(&self) -> Vec<String> {
        Vec::new()
    }

    /// Makes the services ready for one case.
    async fn before(&self, case: &Case) {
        let _ = case;
    }
}

fn call() -> Call {
    let [workspace, _] = two_workspaces();
    call_in(&workspace)
}

/// Runs the whole suite against one runner, in both forms.
pub async fn runner(bench: &dyn Bench) {
    let cases = bench.cases();
    assert!(
        cases
            .iter()
            .any(|case| matches!(case.run, Expected::Found(_))),
        "no case finds something"
    );
    assert!(
        cases.iter().any(|case| case.run == Expected::Nothing),
        "no case finds nothing"
    );
    for (form, runner) in both_forms::<dyn ToolRunner>(bench.runner()) {
        for case in &cases {
            bench.before(case).await;
            it_prices_without_calling(&*runner, case, form).await;
            let answer = runner.run(&call(), case.request.clone()).await;
            let work = it_answers(bench, &case.run, answer, case, form, "run");
            let (Some(work), Some(poll)) = (work, &case.poll) else {
                continue;
            };
            let request = PollRequest {
                run: case.request.clone(),
                work,
            };
            let answer = runner.poll(&call(), request).await;
            it_answers(bench, poll, answer, case, form, "poll");
        }
    }
}

async fn it_prices_without_calling(runner: &dyn ToolRunner, case: &Case, form: Form) {
    let name = &case.name;
    let first = runner.price(&call(), case.request.clone()).await;
    let again = runner.price(&call(), case.request.clone()).await;
    assert_eq!(
        first, again,
        "{form:?} {name}: a price answers the same each time"
    );
    if let Err(error) = first {
        assert_ne!(
            error.kind,
            Failure::Retry,
            "{form:?} {name}: a price is no matter of time"
        );
    }
}

/// Checks one answer, and gives the name of the work it started.
fn it_answers(
    bench: &dyn Bench,
    expected: &Expected,
    answer: Result<RunAnswer, CallError>,
    case: &Case,
    form: Form,
    operation: &str,
) -> Option<String> {
    let name = &case.name;
    match (answer, expected) {
        (Ok(answer), expected) => {
            assert!(
                within_size(&answer, LARGEST_RESULT).is_ok(),
                "{form:?} {name}: too large"
            );
            it_gives(&answer, expected, case, form, operation)
        }
        (Err(error), Expected::Fails(code)) => {
            assert_eq!(error.code, *code, "{form:?} {name} {operation}: {error:?}");
            it_fails_as_its_code_says(&error, form, name);
            it_shows_no_secret(bench, &error, form, name);
            None
        }
        (Err(error), expected) => {
            panic!("{form:?} {name} {operation}: {error:?}, where {expected:?} was expected")
        }
    }
}

fn it_gives(
    answer: &RunAnswer,
    expected: &Expected,
    case: &Case,
    form: Form,
    operation: &str,
) -> Option<String> {
    let name = &case.name;
    match (&answer.outcome, expected) {
        (Outcome::Found(found), Expected::Found(job)) => {
            assert_eq!(&found.job, job, "{form:?} {name} {operation}");
            let raw_kept = found.raw.is_some();
            let message = format!("{form:?} {name}: what the service sent is kept only when asked");
            assert!(!raw_kept || case.request.keep_raw, "{message}");
            assert!(
                answer.calls >= 1,
                "{form:?} {name}: a result without a call"
            );
            None
        }
        (Outcome::Nothing, Expected::Nothing) => None,
        (
            Outcome::Working {
                work,
                pause_seconds,
            },
            Expected::Working,
        ) => {
            assert!(!work.is_empty(), "{form:?} {name}: work without a name");
            assert!(*pause_seconds >= 1, "{form:?} {name}: asking again at once");
            Some(work.clone())
        }
        (outcome, expected) => {
            panic!("{form:?} {name} {operation}: {outcome:?}, where {expected:?} was expected")
        }
    }
}

fn it_fails_as_its_code_says(error: &CallError, form: Form, name: &str) {
    let kind = match error.code.as_ref() {
        KEY_REFUSED | OUT_OF_CREDIT => Failure::Halt,
        TOO_MANY_REQUESTS | BUSY | NOT_REACHED | INPUT_REFUSED | REFUSED | BROKEN_ANSWER
        | PROVIDER_FAILED | WORK_FAILED | "outcome_unknown" => Failure::Permanent,
        other => panic!("{form:?} {name}: {other} is no code of a tool runner"),
    };
    assert_eq!(error.kind, kind, "{form:?} {name}: {error:?}");
}

fn it_shows_no_secret(bench: &dyn Bench, error: &CallError, form: Form, name: &str) {
    let person = error.person.as_deref().unwrap_or_default();
    for secret in bench.secrets() {
        let shown = error.log.contains(&secret) || person.contains(&secret);
        assert!(!shown, "{form:?} {name}: the error shows a credential");
    }
}
