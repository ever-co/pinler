// SPDX-License-Identifier: Apache-2.0
//! Plays the example of a tool without any network: from the input to the call, and from the answer to the normal answer.

use ever_pinler_catalog_api::{
    AccessField, Example, FieldFormat, Fields, Gives, Job, Place, Provider, Tool,
};
use serde_json::{Map, Value};

use crate::answer::{Outcome, Payload, Received};
use crate::call::Call;
use crate::credentials::Credentials;
use crate::expression::{Budget, is_same, is_true};
use crate::shape::{OnWrongType, ask};
use crate::template::TemplateError;
use crate::tool::PreparedTool;
use crate::value::text_of;

/// What an example gives.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Played {
    /// The call, as an example file shows it.
    pub call: Option<Value>,
    /// The normal answer of the job.
    pub job: Option<Value>,
    /// How many results there are in all.
    pub total: Option<Value>,
    /// What does not fit.
    pub problems: Vec<String>,
}

/// Plays an example in which something is found, and compares it with what its file shows.
#[must_use]
pub fn play(provider: &Provider, tool: &Tool, job: Option<&Job>, example: &Example) -> Played {
    let mut played = Played::default();
    let Some(replay) = Replay::new(provider, tool, job, example, &mut played) else {
        return played;
    };
    replay.call(&mut played);
    replay.waiting(&mut played);
    replay.more(&mut played);
    replay.answer(job, &mut played);
    for (name, shown, made) in [
        ("call", &example.call, &played.call),
        ("job", &example.job, &played.job),
        ("total", &example.total, &played.total),
    ] {
        let is_equal = match (shown, made) {
            (Some(shown), Some(made)) => is_same(shown, made),
            (shown, made) => shown.is_none() && made.is_none(),
        };
        if !is_equal {
            played
                .problems
                .push(format!("{name} is not what the tool makes of it"));
        }
    }
    played
}

/// Plays an example in which nothing is found.
#[must_use]
pub fn play_empty(
    provider: &Provider,
    tool: &Tool,
    job: Option<&Job>,
    example: &Example,
) -> Played {
    let mut played = Played::default();
    let Some(replay) = Replay::new(provider, tool, job, example, &mut played) else {
        return played;
    };
    replay.call(&mut played);
    match replay.read() {
        Ok(Outcome::Nothing) => {}
        Ok(_) => played
            .problems
            .push("its answer does not count as nothing found".to_owned()),
        Err(error) => played.problems.push(error.to_string()),
    }
    played
}

struct Replay<'a> {
    provider: &'a Provider,
    tool: PreparedTool,
    example: &'a Example,
    scope: Value,
}

impl<'a> Replay<'a> {
    fn new(
        provider: &'a Provider,
        tool: &Tool,
        job: Option<&Job>,
        example: &'a Example,
        played: &mut Played,
    ) -> Option<Self> {
        let prepared = match PreparedTool::read(provider, tool, job) {
            Ok(prepared) => prepared,
            Err(errors) => {
                let errors = errors.into_iter();
                let errors = errors.map(|(field, error)| format!("{field}: {error}"));
                played.problems.extend(errors);
                return None;
            }
        };
        let input = tool.input.with_defaults(example.input.clone());
        for problem in tool.input.problems(&input) {
            let message = format!("input {} {}", problem.path, problem.message);
            played.problems.push(message);
        }
        let open = made_up(&provider.access.fields, Shown::Open);
        Some(Self {
            provider,
            scope: prepared.scope(&example.input, &open),
            tool: prepared,
            example,
        })
    }

    fn call(&self, played: &mut Played) {
        let call = self
            .tool
            .call_with(&self.scope, &Place::First, OnWrongType::Refuse);
        match call {
            Ok(call) => {
                played.call = Some(call.described());
                self.sign(call, played);
            }
            Err(error) => played.problems.push(error.to_string()),
        }
        if let Err(error) = self.tool.check_price(&self.scope) {
            played.problems.push(error.to_string());
        }
    }

    fn sign(&self, mut call: Call, played: &mut Played) {
        let fields = made_up(&self.provider.access.fields, Shown::All);
        let credentials = fields
            .iter()
            .fold(Credentials::default(), |all, (name, value)| {
                all.with(name, value.as_str().unwrap_or_default())
            });
        let credentials = credentials.with("token", "example-token");
        if let Err(error) = self.tool.sign(&mut call, &credentials) {
            played.problems.push(error.to_string());
        }
    }

    /// Long work: the first answer names it, and the last one says it is done.
    fn waiting(&self, played: &mut Played) {
        let Some(wait) = &self.tool.wait else {
            return;
        };
        let Some(started) = &self.example.started else {
            let message = "a tool that waits shows its first answer as started";
            played.problems.push(message.to_owned());
            return;
        };
        let budget = Budget::default();
        let found = |expression, data| ask(expression, data, OnWrongType::Refuse, &budget);
        let id = found(&wait.id, started).map(|id| id.as_ref().and_then(text_of));
        let Ok(Some(id)) = id else {
            let message = format!("{} finds nothing in started", wait.id.text());
            played.problems.push(message);
            return;
        };
        let calls = [
            self.tool.poll(&self.scope, &id).map(drop),
            self.tool.result(&self.scope, &id).map(drop),
        ];
        let errors = calls.into_iter().filter_map(Result::err);
        played
            .problems
            .extend(errors.map(|error| error.to_string()));
        let polled = self
            .example
            .polled
            .as_ref()
            .or(self.example.answer.as_ref());
        let polled = polled.unwrap_or(&Value::Null);
        let holds =
            |expression| found(expression, polled).map(|one| one.as_ref().is_some_and(is_true));
        if holds(&wait.until) != Ok(true) {
            played.problems.push(format!(
                "{} does not hold for the example",
                wait.until.text()
            ));
        }
        if let Some(failed) = &wait.failed
            && holds(failed) != Ok(false)
        {
            played
                .problems
                .push(format!("{} holds for the example", failed.text()));
        }
    }

    /// The example of a tool with several pages shows an answer that has another one.
    fn more(&self, played: &mut Played) {
        let mark = self.tool.next.as_ref().and_then(|next| next.mark());
        let (Some(mark), Some(answer)) = (mark, &self.example.answer) else {
            return;
        };
        if answer.is_string() {
            return;
        }
        let found = ask(mark, answer, OnWrongType::Refuse, &Budget::default());
        if !matches!(found, Ok(Some(_))) {
            let message = format!(
                "{} finds nothing, show an answer with more pages",
                mark.text()
            );
            played.problems.push(message);
        }
    }

    fn read(&self) -> Result<Outcome, TemplateError> {
        let received = Received {
            status: self.example.status.unwrap_or(200),
            headers: Vec::new(),
            body: Payload::Value(self.example.answer.clone().unwrap_or(Value::Null)),
        };
        let place = Place::First;
        let reading =
            self.tool
                .reading_with(&self.scope, &place, &received, OnWrongType::Refuse)?;
        Ok(reading.outcome)
    }

    fn answer(&self, job: Option<&Job>, played: &mut Played) {
        match self.read() {
            Ok(Outcome::Found(found)) => {
                if let (Some(job), Some(answer)) = (job, &found.job) {
                    played.problems.extend(answer_problems(job, answer));
                }
                played.job = found.job;
                played.total = found.total;
            }
            Ok(Outcome::Nothing) => {
                let message = "its answer counts as nothing found, show one with a result";
                played.problems.push(message.to_owned());
            }
            Ok(Outcome::Failed(failure)) => {
                let said = failure.message.unwrap_or_default();
                played
                    .problems
                    .push(format!("its answer counts as a failure: {said}"));
            }
            Ok(Outcome::Broken(log)) => played.problems.push(log),
            Err(error) => played.problems.push(error.to_string()),
        }
    }
}

/// What in a normal answer does not fit its job.
fn answer_problems(job: &Job, answer: &Value) -> Vec<String> {
    let results = match (job.gives, answer) {
        (Gives::List, Value::Array(results)) => results.as_slice(),
        (Gives::One, one) => std::slice::from_ref(one),
        (Gives::List, _) => return vec!["its normal answer is no list".to_owned()],
    };
    let problems = results.iter().enumerate().flat_map(|(place, result)| {
        let problems = result_problems(&job.output, result);
        problems.map(move |problem| format!("normal answer {}: {problem}", place + 1))
    });
    problems.collect()
}

fn result_problems(output: &Fields, result: &Value) -> impl Iterator<Item = String> {
    let problems = match result.as_object() {
        Some(result) => output.problems(result),
        None => Vec::new(),
    };
    let problems = problems.into_iter();
    problems.map(|problem| format!("{} {}", problem.path, problem.message))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Shown {
    Open,
    All,
}

/// Made-up values of a connection, good enough to make a call.
fn made_up(fields: &[AccessField], shown: Shown) -> Map<String, Value> {
    let fields = fields
        .iter()
        .filter(|field| shown == Shown::All || !field.secret);
    let made = fields.map(|field| {
        let value = match (field.format, field.options.first(), &field.default) {
            (Some(FieldFormat::Origin), ..) => "https://own-server.example.com",
            (Some(FieldFormat::Email), ..) => "jane.roe@example.com",
            (None, Some(first), _) => first,
            (None, None, Some(default)) => default,
            (None, None, None) => "example",
        };
        (field.id.clone(), Value::from(value))
    });
    made.collect()
}
