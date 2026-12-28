// SPDX-License-Identifier: Apache-2.0

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{Currency, Day, ErrorRule, Fields, Gives, Job, Money, Named, OneOrMore, Span};

/// One thing a service can do.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Tool {
    /// Always `tool`.
    pub kind: String,
    /// The version of the format.
    pub version: u32,
    /// Its name: the service and the tool, for example `example.email-find`.
    pub id: String,
    /// The job it does. A tool without one is found by its words only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub does: Option<String>,
    /// What people call it.
    pub title: String,
    /// What it does.
    pub about: String,
    /// The page it was written from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub docs: Option<String>,
    /// Other words people ask for it with.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<String>,
    /// What it does to the outside world.
    pub effect: Effect,
    /// A plain sentence shown before it runs, such as the rules of a network that does not want to be read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
    /// Whether its results are about persons.
    #[serde(default)]
    pub personal: bool,
    /// What runs it.
    #[serde(default)]
    pub runs: Runs,
    /// What a token must be allowed to do.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub needs: Vec<String>,
    /// What it takes.
    pub input: Fields,
    /// Whether it gives one result or a list, for a tool that does no job of the catalog.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gives: Option<Gives>,
    /// One result, for a tool that does no job of the catalog.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<Fields>,
    /// The call it makes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request: Option<Request>,
    /// How its answer is read.
    pub answer: Answer,
    /// What it costs. Several prices are added up.
    pub price: OneOrMore<Price>,
    /// How to get the next page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<Next>,
    /// How to wait for work that takes long.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait: Option<Wait>,
    /// What an answer that is no result means. These rules come before those of the service.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub errors: Vec<ErrorRule>,
    /// The file with its example.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub example: Option<String>,
    /// The file with an example in which nothing was found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub empty_example: Option<String>,
    /// The day somebody last compared it with the documentation.
    pub checked: Day,
}

impl Tool {
    /// The service it belongs to.
    #[must_use]
    pub fn provider(&self) -> &str {
        let parts = self.id.split_once('.');
        parts.map_or(self.id.as_str(), |(provider, _)| provider)
    }

    /// The job of a tool that describes its own answer, named like the tool.
    #[must_use]
    pub fn own_job(&self) -> Option<Job> {
        let (Some(gives), Some(output)) = (self.gives, &self.output) else {
            return None;
        };
        Some(Job {
            id: self.id.clone(),
            title: self.title.clone(),
            about: self.about.clone(),
            words: self.words.clone(),
            asks: Vec::new(),
            effect: self.effect,
            personal: self.personal,
            gives,
            input: self.input.clone(),
            output: output.clone(),
            area: String::new(),
        })
    }
}

/// What a tool does to the outside world.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum Effect {
    /// It only reads.
    Read,
    /// It changes something there.
    Write,
    /// It starts something that costs money beyond its own price, such as an ad.
    Spend,
}

/// What runs a tool.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum Runs {
    /// The call that the file describes.
    #[default]
    Http,
    /// Code of a plugin.
    Native,
    /// A tool server that a workspace added.
    Mcp,
}

/// How a call is made.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "UPPERCASE")]
pub enum Method {
    /// Reads.
    #[default]
    Get,
    /// Sends.
    Post,
    /// Replaces.
    Put,
    /// Changes in part.
    Patch,
    /// Takes away.
    Delete,
}

impl Method {
    /// As a request writes it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Patch => "PATCH",
            Self::Delete => "DELETE",
        }
    }
}

/// The call a tool makes. Texts may hold `${input.name}`, and a value may be worked out with `$from`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Request {
    /// How it is made.
    pub method: Method,
    /// Where it goes, when that is not the origin of the service.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
    /// The path after the origin.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub path: String,
    /// The values after the question mark. A list repeats its name.
    #[serde(skip_serializing_if = "Named::is_empty")]
    pub query: Named<Value>,
    /// Headers of this call.
    #[serde(skip_serializing_if = "Named::is_empty")]
    pub headers: Named<Value>,
    /// A body of JSON.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body: Option<Value>,
    /// The fields of a form.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub form: Option<Named<Value>>,
    /// The parts of a form with files.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parts: Option<Named<Value>>,
    /// A body of text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw: Option<String>,
    /// The longest time one call may take.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at_most: Option<Span>,
    /// The tool to call, for [`Runs::Mcp`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub call: Option<String>,
}

/// How an answer is read. Texts are expressions over it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Answer {
    /// What the service sends.
    #[serde(default)]
    pub form: AnswerForm,
    /// What stands between two cells of a table, a comma when it is left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub separator: Option<char>,
    /// Where the list is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rows: Option<String>,
    /// How many there are in all.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total: Option<String>,
    /// Holds when the call failed although the status says otherwise. A text is what the service says about it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Holds when nothing was found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub empty: Option<String>,
    /// The statuses that say nothing was found.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub empty_status: Vec<u16>,
    /// How it becomes the normal answer of the job.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job: Option<Value>,
}

/// What a service sends.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum AnswerForm {
    /// JSON.
    #[default]
    Json,
    /// A line of JSON for every result.
    Jsonl,
    /// A table with its names in the first line.
    Csv,
    /// Text.
    Text,
    /// A file.
    File,
}

/// What a tool costs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Price {
    /// What is counted.
    pub per: Per,
    /// How much the service takes for one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amount: Option<f64>,
    /// What it takes, for example credits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    /// What that amount costs in US dollars on the cheapest public plan. A price gives one currency at most.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usd: Option<f64>,
    /// The same in euros, for a service that sets its prices in euros.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eur: Option<f64>,
    /// The same in pounds sterling.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gbp: Option<f64>,
    /// That plan.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<String>,
    /// An expression for the most that one run can count.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub most: Option<String>,
    /// An expression over the answer for the amount that was really taken.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actual: Option<String>,
    /// The header that says the same.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actual_header: Option<String>,
    /// The page that says so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// The day somebody read it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checked: Option<Day>,
    /// What else there is to know.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl Price {
    /// What the amount costs, in the currency the service gives it in.
    #[must_use]
    pub fn money(&self) -> Option<Money> {
        let given = [
            (Currency::Usd, self.usd),
            (Currency::Eur, self.eur),
            (Currency::Gbp, self.gbp),
        ];
        given
            .into_iter()
            .find_map(|(currency, amount)| amount.map(|amount| Money { amount, currency }))
    }
}

/// What a price counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Per {
    /// Nothing, it is free.
    Free,
    /// Every call.
    Call,
    /// Every call that finds something.
    Hit,
    /// Every row it gives.
    Row,
    /// Something else, which the note names.
    Unit,
    /// Nothing, a subscription includes it.
    Plan,
    /// The service publishes no price.
    Contract,
}

/// How to get the next page: a mark in the answer, the number of the page, the number of rows before it, or an address.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Next {
    /// An expression for the mark.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// Where the mark goes, for example `query.token`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub into: Option<String>,
    /// Where the number of the page goes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    /// The number of the first page, 1 when it is left out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first: Option<u32>,
    /// Where the number of rows before the page goes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offset: Option<String>,
    /// How many rows a page has.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<u32>,
    /// An expression for the full address of the next page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Holds when there is another page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub more: Option<String>,
}

/// How to wait for work that takes long.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Wait {
    /// An expression over the first answer for the name of the work, which addresses know as `${id}`.
    pub id: String,
    /// What is asked until it is done.
    pub poll: FollowUp,
    /// How often.
    pub every: Span,
    /// Holds when it is done.
    pub until: String,
    /// Holds when it went wrong.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failed: Option<String>,
    /// The longest time it may take.
    pub at_most: Span,
    /// What is asked for the result, when the last answer does not hold it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<FollowUp>,
}

/// A call after the first one: a path to read, or a whole request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum FollowUp {
    /// A path to read.
    Path(String),
    /// A whole request.
    Request(FollowUpRequest),
}

/// A call after the first one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FollowUpRequest {
    /// How it is made.
    #[serde(default)]
    pub method: Method,
    /// The path after the origin.
    pub path: String,
    /// The values after the question mark.
    #[serde(default, skip_serializing_if = "Named::is_empty")]
    pub query: Named<Value>,
    /// A body of JSON.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<Value>,
}

impl FollowUp {
    /// The same as a request of the tool, which goes where the first call went.
    #[must_use]
    pub fn request(&self, first: &Request) -> Request {
        let asked = match self {
            Self::Path(path) => Request {
                path: path.clone(),
                ..Request::default()
            },
            Self::Request(asked) => Request {
                method: asked.method,
                path: asked.path.clone(),
                query: asked.query.clone(),
                body: asked.body.clone(),
                ..Request::default()
            },
        };
        Request {
            origin: first.origin.clone(),
            at_most: first.at_most,
            ..asked
        }
    }
}
