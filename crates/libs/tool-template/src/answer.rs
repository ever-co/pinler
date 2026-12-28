// SPDX-License-Identifier: Apache-2.0
//! Reads what a service sent: a result, nothing found, or a failure. The three are never mixed up.

use ever_pinler_catalog_api::{Answer, AnswerForm, ErrorRule, FailureKind, Job, Place, Statuses};
use serde_json::Value;

use crate::expression::{Budget, Expression, is_true};
use crate::shape::{OnWrongType, Shape, ask, read_expression};
use crate::table::rows_of;
use crate::template::{TemplateError, look_up};
use crate::value::number_of;

/// The most characters kept of what a service says went wrong.
const LONGEST_MESSAGE: usize = 300;
/// Where services say what went wrong, when the file does not name the place.
const USUAL_PLACES: [&str; 7] = [
    "error.message",
    "message",
    "error_description",
    "error",
    "detail",
    "title",
    "msg",
];

/// What a service sent.
#[derive(Debug, Clone, PartialEq)]
pub struct Received {
    /// The status of the answer.
    pub status: u16,
    /// Its headers.
    pub headers: Vec<(String, String)>,
    /// What it carries.
    pub body: Payload,
}

/// What an answer carries.
#[derive(Debug, Clone, PartialEq)]
pub enum Payload {
    /// Text that has to be read.
    Text(String),
    /// A value that was read already.
    Value(Value),
    /// A file, which is kept elsewhere.
    File,
}

impl Received {
    /// The header of this name.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        let mut headers = self.headers.iter();
        let found = headers.find(|(known, _)| known.eq_ignore_ascii_case(name));
        found.map(|(_, value)| value.as_str())
    }

    /// What it carries as JSON, or nothing.
    pub(crate) fn json(&self) -> Option<Value> {
        match &self.body {
            Payload::Text(text) => serde_json::from_str(text).ok(),
            Payload::Value(value) => Some(value.clone()),
            Payload::File => None,
        }
    }
}

/// What an answer means.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// There is a result.
    Found(Found),
    /// The request was good and there is no result.
    Nothing,
    /// The service gave no result.
    Failed(Failure),
    /// The answer is not what the file says it is.
    Broken(String),
}

/// A result.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    /// The normal answer of the job: one result, or the list of them.
    pub job: Option<Value>,
    /// The answer as the service sent it.
    pub data: Value,
    /// How many rows it has, when it is a list.
    pub rows: Option<usize>,
    /// How many there are in all.
    pub total: Option<Value>,
    /// Where the next page is.
    pub next: Option<Place>,
}

/// Why a service gave no result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    /// What went wrong.
    pub kind: FailureKind,
    /// The status of the answer.
    pub status: u16,
    /// What the service says about it.
    pub message: Option<String>,
    /// The seconds it asks to wait.
    pub wait: Option<u64>,
}

/// What an answer that is no result means, ready to be asked.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PreparedRule {
    status: Option<Statuses>,
    when: Option<Expression>,
    is: FailureKind,
    say: Option<Expression>,
}

impl PreparedRule {
    pub(crate) fn read(rule: &ErrorRule) -> Result<Self, TemplateError> {
        Ok(Self {
            status: rule.status.clone(),
            when: rule.when.as_deref().map(read_expression).transpose()?,
            is: rule.is,
            say: rule.say.as_deref().map(read_expression).transpose()?,
        })
    }
}

/// How the answer of a tool is read.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PreparedAnswer {
    form: AnswerForm,
    separator: char,
    rows: Option<Expression>,
    total: Option<Expression>,
    error: Option<Expression>,
    empty: Option<Expression>,
    empty_status: Vec<u16>,
    job: Option<Shape>,
    /// What a normal answer must have to count as one.
    required: Vec<String>,
    rules: Vec<PreparedRule>,
}

/// One reading: what meets a wrong kind of value, and the work it may take.
#[derive(Clone, Copy)]
pub(crate) struct Asking<'a> {
    pub(crate) on_wrong: OnWrongType,
    pub(crate) budget: &'a Budget,
}

impl Asking<'_> {
    pub(crate) fn ask(
        self,
        expression: &Expression,
        data: &Value,
    ) -> Result<Option<Value>, TemplateError> {
        ask(expression, data, self.on_wrong, self.budget)
    }

    fn holds(self, expression: Option<&Expression>, data: &Value) -> Result<bool, TemplateError> {
        let Some(expression) = expression else {
            return Ok(false);
        };
        let found = self.ask(expression, data)?;
        Ok(found.as_ref().is_some_and(is_true))
    }
}

impl PreparedAnswer {
    pub(crate) fn read(
        answer: &Answer,
        rules: Vec<PreparedRule>,
        job: Option<&Job>,
    ) -> Result<Self, (String, TemplateError)> {
        let expression = |text: &Option<String>, field: &str| {
            let read = text.as_deref().map(read_expression).transpose();
            read.map_err(|error| (format!("answer.{field}"), error))
        };
        let shape = answer.job.as_ref().map(Shape::of_answer).transpose();
        Ok(Self {
            form: answer.form,
            separator: answer.separator.unwrap_or(','),
            rows: expression(&answer.rows, "rows")?,
            total: expression(&answer.total, "total")?,
            error: expression(&answer.error, "error")?,
            empty: expression(&answer.empty, "empty")?,
            empty_status: answer.empty_status.clone(),
            job: shape.map_err(|error| ("answer.job".to_owned(), error))?,
            required: job.map_or_else(Vec::new, |job| job.output.required.clone()),
            rules,
        })
    }

    /// What an answer means when it is no result: nothing found by its status, or a failure.
    pub(crate) fn no_result(
        &self,
        received: &Received,
        asking: Asking<'_>,
    ) -> Result<Option<Outcome>, TemplateError> {
        let status = received.status;
        if self.empty_status.contains(&status) {
            return Ok(Some(Outcome::Nothing));
        }
        if self.rules.is_empty() && is_good(status) {
            return Ok(None);
        }
        let data = received.json().unwrap_or(Value::Null);
        for rule in &self.rules {
            let is_status = rule.status.as_ref().is_none_or(|all| all.contains(status));
            let is_meant = match &rule.when {
                Some(when) => is_status && asking.holds(Some(when), &data)?,
                None => is_status,
            };
            if is_meant {
                let said = match &rule.say {
                    Some(say) => asking.ask(say, &data)?,
                    None => None,
                };
                return Ok(Some(failed(rule.is, received, said.as_ref(), &data)));
            }
        }
        if is_good(status) {
            return Ok(None);
        }
        Ok(Some(failed(usual_kind(status), received, None, &data)))
    }

    /// Reads what the answer carries, by the form the file names.
    pub(crate) fn data(&self, received: &Received) -> Result<Value, String> {
        let text = match &received.body {
            Payload::Value(value) if !value.is_string() => return Ok(value.clone()),
            Payload::File => return Ok(Value::Null),
            Payload::Value(value) => value.as_str().unwrap_or_default(),
            Payload::Text(text) => text.as_str(),
        };
        match self.form {
            AnswerForm::Json => read_json(text),
            AnswerForm::Jsonl => {
                let lines = text.lines().filter(|line| !line.trim().is_empty());
                lines
                    .map(read_json)
                    .collect::<Result<_, _>>()
                    .map(Value::Array)
            }
            AnswerForm::Csv => Ok(Value::Array(rows_of(text, self.separator))),
            AnswerForm::Text => Ok(Value::String(text.to_owned())),
            AnswerForm::File => Ok(Value::Null),
        }
    }

    /// What an answer with a good status means. The next page is found afterwards.
    pub(crate) fn meaning(
        &self,
        received: &Received,
        data: Value,
        asking: Asking<'_>,
    ) -> Result<Outcome, TemplateError> {
        if let Some(error) = &self.error
            && let Some(said) = asking.ask(error, &data)?
            && is_true(&said)
        {
            return Ok(failed(FailureKind::Failed, received, Some(&said), &data));
        }
        if asking.holds(self.empty.as_ref(), &data)? {
            return Ok(Outcome::Nothing);
        }
        let rows = match &self.rows {
            Some(rows) => match asking.ask(rows, &data)? {
                Some(Value::Array(rows)) => Some(rows),
                None => Some(Vec::new()),
                Some(_) => {
                    let message = format!("{} gives no list", rows.text());
                    return Ok(Outcome::Broken(message));
                }
            },
            None => None,
        };
        let count = rows.as_ref().map(Vec::len);
        if count == Some(0) {
            return Ok(Outcome::Nothing);
        }
        let Some(job) = self.normal(rows, &data, asking)? else {
            return Ok(Outcome::Nothing);
        };
        let total = match &self.total {
            Some(total) => asking.ask(total, &data)?,
            None => None,
        };
        Ok(Outcome::Found(Found {
            job: self.job.is_some().then_some(job),
            data,
            rows: count,
            total,
            next: None,
        }))
    }

    /// The normal answer, or nothing when no result has what the job needs.
    fn normal(
        &self,
        rows: Option<Vec<Value>>,
        data: &Value,
        asking: Asking<'_>,
    ) -> Result<Option<Value>, TemplateError> {
        let Some(shape) = &self.job else {
            return Ok(Some(Value::Null));
        };
        let one = |data: &Value| {
            let made = shape.make(data, asking.on_wrong, asking.budget)?;
            Ok::<_, TemplateError>(made.filter(|made| self.is_complete(made)))
        };
        let Some(rows) = rows else {
            return one(data);
        };
        let results = rows.iter().map(one).filter_map(Result::transpose);
        let results: Vec<Value> = results.collect::<Result<_, _>>()?;
        Ok((!results.is_empty()).then_some(Value::Array(results)))
    }

    fn is_complete(&self, result: &Value) -> bool {
        let has = |name: &String| result.get(name).is_some();
        self.required.iter().all(has)
    }
}

const fn is_good(status: u16) -> bool {
    status >= 200 && status < 300
}

fn read_json(text: &str) -> Result<Value, String> {
    serde_json::from_str(text).map_err(|error| error.to_string())
}

const fn usual_kind(status: u16) -> FailureKind {
    match status {
        401 | 403 => FailureKind::KeyRefused,
        402 => FailureKind::OutOfCredit,
        425 | 429 => FailureKind::TooManyRequests,
        400 | 404 | 405 | 409 | 410 | 415 | 422 => FailureKind::InputRefused,
        503 | 529 => FailureKind::Busy,
        _ => FailureKind::Failed,
    }
}

fn failed(kind: FailureKind, received: &Received, said: Option<&Value>, data: &Value) -> Outcome {
    let said = said.and_then(Value::as_str);
    let said = said.or_else(|| {
        let mut places = USUAL_PLACES.iter();
        places.find_map(|place| look_up(data, place)?.as_str())
    });
    let wait = received.header("retry-after");
    let wait = wait.and_then(|text| number_of(&Value::from(text)));
    Outcome::Failed(Failure {
        kind,
        status: received.status,
        message: said.map(short),
        wait: wait.and_then(whole_seconds),
    })
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the range is checked"
)]
fn whole_seconds(seconds: f64) -> Option<u64> {
    (0.0..=86_400.0)
        .contains(&seconds)
        .then(|| seconds.ceil() as u64)
}

/// One line that a person can read.
fn short(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    words.join(" ").chars().take(LONGEST_MESSAGE).collect()
}
