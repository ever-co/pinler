// SPDX-License-Identifier: Apache-2.0
//! A tool of the catalog, ready to be run.

use std::time::Duration;

use ever_pinler_catalog_api::{
    Cost, Fields, FollowUp, Job, Place, Provider, Rates, Request, Tool, Wait,
};
use serde_json::{Map, Value, json};
use url::Url;

use crate::answer::{Asking, Outcome, PreparedAnswer, PreparedRule, Received};
use crate::call::{Call, CallError, FieldError, PreparedCall};
use crate::credentials::{Credentials, PreparedSend};
use crate::expression::{Budget, Expression, is_true};
use crate::page::{Page, PreparedNext};
use crate::price::{self, PreparedPrice, Ran};
use crate::reach::Reach;
use crate::shape::{OnWrongType, read_expression};
use crate::template::TemplateError;
use crate::value::text_of;
use crate::words::with_word_lists;

/// The longest time one call may take when the file says nothing.
const USUAL_CALL: Duration = Duration::from_secs(30);

/// A tool whose texts and expressions are all read.
#[derive(Debug, Clone, PartialEq)]
pub struct PreparedTool {
    input: Fields,
    reach: Reach,
    sends: Vec<PreparedSend>,
    pub(crate) call: PreparedCall,
    pub(crate) answer: PreparedAnswer,
    pub(crate) next: Option<PreparedNext>,
    pub(crate) wait: Option<PreparedWait>,
    prices: Vec<PreparedPrice>,
    rates: Rates,
}

/// How a tool waits for long work.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PreparedWait {
    pub(crate) id: Expression,
    pub(crate) poll: PreparedCall,
    pub(crate) until: Expression,
    pub(crate) failed: Option<Expression>,
    pub(crate) result: Option<PreparedCall>,
    every: Duration,
    at_most: Duration,
}

/// What an answer means, and what the run cost.
#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    /// What the answer means.
    pub outcome: Outcome,
    /// What it cost, by what the service says or else by the price in the file.
    pub cost: Cost,
}

/// How far long work is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Work {
    /// It goes on.
    Going,
    /// It is done.
    Done,
    /// It went wrong.
    Failed,
}

impl PreparedTool {
    /// Reads everything a file says. Each error comes with the field it is in.
    pub fn read(
        provider: &Provider,
        tool: &Tool,
        job: Option<&Job>,
    ) -> Result<Self, Vec<FieldError>> {
        Self::read_parts(provider, tool, job).map_err(|error| vec![error])
    }

    fn read_parts(provider: &Provider, tool: &Tool, job: Option<&Job>) -> Result<Self, FieldError> {
        let tool = with_word_lists(tool, &provider.words).map_err(at("words"))?;
        let tool = tool.as_ref();
        let own_job = tool.own_job();
        let job = job.or(own_job.as_ref());
        let no_request = || {
            let message = "is missing".to_owned();
            ("request".to_owned(), TemplateError::NotValid(message))
        };
        let request = tool.request.as_ref().ok_or_else(no_request)?;
        let rules = tool.errors.iter().chain(&provider.errors);
        let rules = rules.map(PreparedRule::read).collect::<Result<_, _>>();
        let next = tool.next.as_ref().map(PreparedNext::read).transpose();
        let wait = tool.wait.as_ref();
        let wait = wait.map(|wait| PreparedWait::read(wait, request, provider));
        let prices = tool.price.iter().map(PreparedPrice::read);
        Ok(Self {
            input: tool.input.clone(),
            reach: Reach::of(provider).map_err(at("origin"))?,
            sends: PreparedSend::read_all(&provider.access.send).map_err(at("access.send"))?,
            call: PreparedCall::read(request, provider, "request")?,
            answer: PreparedAnswer::read(&tool.answer, rules.map_err(at("errors"))?, job)?,
            next: next.map_err(at("next"))?,
            wait: wait.transpose()?,
            prices: prices.collect::<Result<_, _>>().map_err(at("price"))?,
            rates: Rates::default(),
        })
    }

    /// The same tool, priced in US dollars at these rates where the service sets its prices in another currency.
    #[must_use]
    pub fn at_rates(mut self, rates: Rates) -> Self {
        self.rates = rates;
        self
    }

    /// What the texts of the file can ask for: the input with its defaults, and the open fields of the connection.
    #[must_use]
    pub fn scope(&self, input: &Map<String, Value>, open: &Map<String, Value>) -> Value {
        let input = self.input.with_defaults(input.clone());
        json!({ "input": input, "access": open })
    }

    /// The call for one page, without credentials.
    pub fn call(&self, scope: &Value, place: &Place) -> Result<Call, CallError> {
        self.call_with(scope, place, OnWrongType::Skip)
    }

    pub(crate) fn call_with(
        &self,
        scope: &Value,
        place: &Place,
        on_wrong: OnWrongType,
    ) -> Result<Call, CallError> {
        if let Place::Address(address) = place {
            return self.call.make_at(address, scope, &self.reach, on_wrong);
        }
        let target = self.next.as_ref().and_then(PreparedNext::target);
        let page = target.map(|target| (target, place));
        self.call.make(scope, &self.reach, page, on_wrong)
    }

    /// The address an answer leads to, when it stays where the file of the service allows.
    pub fn follow(&self, scope: &Value, from: &Url, location: &str) -> Result<Url, CallError> {
        let next = from
            .join(location)
            .map_err(|_| CallError::NotAddress(location.to_owned()))?;
        self.reach.check_led(&next, scope)?;
        Ok(next)
    }

    /// Adds the credentials of a connection, at the places the file of the service names. A call to another host than the
    /// server a person named goes without them.
    pub fn sign(&self, call: &mut Call, credentials: &Credentials) -> Result<(), CallError> {
        if credentials.is_empty() || !call.takes_credentials {
            return Ok(());
        }
        self.sends
            .iter()
            .try_for_each(|send| send.add(call, credentials))
    }

    /// The longest time one call may take.
    #[must_use]
    pub fn longest_call(&self) -> Duration {
        self.call.at_most.map_or(USUAL_CALL, |span| span.0)
    }

    /// The longest time a whole run may take.
    #[must_use]
    pub fn longest_run(&self) -> Duration {
        let wait = self.wait.as_ref().map(|wait| wait.at_most);
        self.longest_call() + wait.unwrap_or_default()
    }

    /// Whether the first answer only starts the work.
    #[must_use]
    pub const fn waits(&self) -> bool {
        self.wait.is_some()
    }

    /// How long to wait before asking again.
    #[must_use]
    pub fn pause(&self) -> Duration {
        self.wait.as_ref().map_or(Duration::ZERO, |wait| wait.every)
    }

    /// What the answer that holds the result means, and what the run cost.
    pub fn reading(&self, scope: &Value, place: &Place, received: &Received) -> Reading {
        let read = self.reading_with(scope, place, received, OnWrongType::Skip);
        read.unwrap_or_else(|error| Reading {
            outcome: Outcome::Broken(error.to_string()),
            cost: self.most(scope),
        })
    }

    pub(crate) fn reading_with(
        &self,
        scope: &Value,
        place: &Place,
        received: &Received,
        on_wrong: OnWrongType,
    ) -> Result<Reading, TemplateError> {
        let budget = Budget::default();
        let asking = Asking {
            on_wrong,
            budget: &budget,
        };
        let mut data = Value::Null;
        let outcome = match self.answer.no_result(received, asking)? {
            Some(no_result) => no_result,
            None => match self.answer.data(received) {
                Ok(read) => {
                    data = read;
                    self.answer.meaning(received, data.clone(), asking)?
                }
                Err(log) => Outcome::Broken(log),
            },
        };
        let (outcome, rows) = match outcome {
            Outcome::Found(mut found) => {
                let page = Page {
                    place,
                    data: &data,
                    rows: found.rows,
                };
                if let Some(next) = &self.next {
                    found.next = next.after(&page, &budget)?;
                }
                let rows = found.rows;
                (Outcome::Found(found), rows)
            }
            other => (other, None),
        };
        let cost = self.cost_of(&outcome, rows, &data, received, scope)?;
        Ok(Reading { outcome, cost })
    }

    /// What this answer cost. A call the service refused costs nothing, unless it says otherwise.
    fn cost_of(
        &self,
        outcome: &Outcome,
        rows: Option<usize>,
        data: &Value,
        received: &Received,
        scope: &Value,
    ) -> Result<Cost, TemplateError> {
        let header = |name: &str| received.header(name).map(str::to_owned);
        let ran = Ran {
            has_result: matches!(outcome, Outcome::Found(_)),
            was_refused: matches!(outcome, Outcome::Failed(_)),
            rows,
            data,
            header: &header,
        };
        price::after(&self.prices, &ran, (scope, &self.rates))
    }

    /// The most that one page can cost.
    #[must_use]
    pub fn most(&self, scope: &Value) -> Cost {
        let most = price::before(&self.prices, (scope, &self.rates), OnWrongType::Skip);
        most.unwrap_or_else(|_| Cost::unknown())
    }

    /// The name of the work that the first answer started. An answer that starts none comes back with its meaning.
    pub fn started(&self, received: &Received) -> Result<String, Box<Outcome>> {
        let budget = Budget::default();
        let asking = Asking {
            on_wrong: OnWrongType::Skip,
            budget: &budget,
        };
        let broken = |log: String| Box::new(Outcome::Broken(log));
        let data = self.asked(received, asking)?;
        let Some(wait) = &self.wait else {
            return Err(broken("the file describes no waiting".to_owned()));
        };
        let id = asking.ask(&wait.id, &data);
        let id = id.map_err(|error| broken(error.to_string()))?;
        let no_id = || {
            broken(format!(
                "{} finds nothing in the first answer",
                wait.id.text()
            ))
        };
        id.as_ref().and_then(text_of).ok_or_else(no_id)
    }

    /// How far the work is.
    pub fn progress(&self, received: &Received) -> Result<Work, Box<Outcome>> {
        let budget = Budget::default();
        let asking = Asking {
            on_wrong: OnWrongType::Skip,
            budget: &budget,
        };
        let data = self.asked(received, asking)?;
        let Some(wait) = &self.wait else {
            return Ok(Work::Done);
        };
        let holds = |expression: &Expression| {
            let found = asking.ask(expression, &data);
            let found = found.map_err(|error| Box::new(Outcome::Broken(error.to_string())))?;
            Ok::<_, Box<Outcome>>(found.as_ref().is_some_and(is_true))
        };
        if let Some(failed) = &wait.failed
            && holds(failed)?
        {
            return Ok(Work::Failed);
        }
        Ok(if holds(&wait.until)? {
            Work::Done
        } else {
            Work::Going
        })
    }

    /// An answer between the first call and the result is always JSON.
    fn asked(&self, received: &Received, asking: Asking<'_>) -> Result<Value, Box<Outcome>> {
        let broken = |log: String| Box::new(Outcome::Broken(log));
        let no_result = self.answer.no_result(received, asking);
        if let Some(no_result) = no_result.map_err(|error| broken(error.to_string()))? {
            return Err(Box::new(no_result));
        }
        let data = received.json();
        data.ok_or_else(|| broken("the answer about the work is no JSON".to_owned()))
    }

    /// The call that asks how far the work is.
    pub fn poll(&self, scope: &Value, id: &str) -> Result<Call, CallError> {
        let poll = self.wait.as_ref().map_or(&self.call, |wait| &wait.poll);
        poll.make(&with_id(scope, id), &self.reach, None, OnWrongType::Skip)
    }

    /// The call that gets the result, when the last answer about the work does not hold it.
    pub fn result(&self, scope: &Value, id: &str) -> Result<Option<Call>, CallError> {
        let result = self.wait.as_ref().and_then(|wait| wait.result.as_ref());
        let made = result.map(|call| {
            let scope = with_id(scope, id);
            call.make(&scope, &self.reach, None, OnWrongType::Skip)
        });
        made.transpose()
    }

    /// The names that all calls of the tool ask for.
    pub(crate) fn names(&self) -> Vec<String> {
        let mut names = self.call.names();
        if let Some(wait) = &self.wait {
            names.extend(wait.poll.names());
            names.extend(wait.result.iter().flat_map(PreparedCall::names));
        }
        names
    }

    pub(crate) fn check_price(&self, scope: &Value) -> Result<Cost, TemplateError> {
        price::before(&self.prices, (scope, &self.rates), OnWrongType::Refuse)
    }
}

fn at(field: &str) -> impl FnOnce(TemplateError) -> FieldError {
    let field = field.to_owned();
    move |error| (field, error)
}

fn with_id(scope: &Value, id: &str) -> Value {
    let mut scope = scope.clone();
    if let Some(members) = scope.as_object_mut() {
        members.insert("id".to_owned(), id.into());
    }
    scope
}

impl PreparedWait {
    fn read(wait: &Wait, first: &Request, provider: &Provider) -> Result<Self, FieldError> {
        let expression = |text: &str, field: &str| read_expression(text).map_err(at(field));
        let call = |asked: &FollowUp, field: &str| {
            PreparedCall::read(&asked.request(first), provider, field)
        };
        let failed = wait.failed.as_deref();
        let result = wait.result.as_ref();
        Ok(Self {
            id: expression(&wait.id, "wait.id")?,
            poll: call(&wait.poll, "wait.poll")?,
            until: expression(&wait.until, "wait.until")?,
            failed: failed
                .map(|text| expression(text, "wait.failed"))
                .transpose()?,
            result: result.map(|asked| call(asked, "wait.result")).transpose()?,
            every: wait.every.0,
            at_most: wait.at_most.0,
        })
    }
}
