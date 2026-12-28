// SPDX-License-Identifier: Apache-2.0
//! A report in pages: the period a person asked for, the calls, and where they end.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::secret::Secret;
use ever_pinler_host_rules::project_host;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::outbound::{HttpRequest, Method};
use ever_pinler_research_provider_api::{Observation, Observed, RunRequest, RunResult};
use ever_pinler_supplier_evidence::values::{number, rows};
use ever_pinler_supplier_evidence::{Details, InputCheck, observation};
use serde_json::{Number, Value};
use time::{Date, Duration, OffsetDateTime};
use url::Url;

use crate::account::{Account, Property};
use crate::remarks::{Remarks, open_days};
use crate::token::{self, access_token};
use crate::wire::{Asked, Row, ask};
use crate::{END, Google, START, performance, traffic};

const SOURCE: &str = "Google reporting";
/// The rows of one page.
pub(crate) const PAGE: u64 = 500;
/// The rows of one run.
const MOST_ROWS: u64 = 5_000;

const REVERSED: &str = "The end date must follow the start date.";
const TO_COME: &str = "The end date must not be after today.";
/// How far ahead of Greenwich the easternmost clocks are.
const EAST: Duration = Duration::hours(14);
const NO_SITE: &str = "The domain of this project must be a domain name such as example.com.";

/// The first and the last day of a report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Period {
    pub(crate) from: Date,
    pub(crate) to: Date,
}

impl Period {
    /// Reads both days. One that was left empty is no refusal here, because the client of the contract refuses it with
    /// the sentence it has for every supplier. A report over days to come would only be a run without a row.
    pub(crate) fn read(request: &RunRequest, now: OffsetDateTime) -> Answer<Option<Self>> {
        let mut check = InputCheck::new(&request.input);
        let from = check.day("startDate", START);
        let to = check.day("endDate", END);
        let both = from.zip(to);
        if both.is_some_and(|(from, to)| to < from) {
            check.refuse(REVERSED);
        }
        if to.is_some_and(|to| to > latest_day(now)) {
            check.refuse(TO_COME);
        }
        check.end()?;
        Ok(both.map(|(from, to)| Self { from, to }))
    }

    /// Both days as they are written.
    pub(crate) fn days(self) -> [String; 2] {
        [self.from, self.to].map(|day| day.to_string())
    }

    pub(crate) fn details(self) -> Details {
        let [from, to] = self.days();
        Details::new().with("startDate", from).with("endDate", to)
    }
}

/// The day it is in the east of the world, where the next one begins half a day before it does in Greenwich.
fn latest_day(now: OffsetDateTime) -> Date {
    (now + EAST).date()
}

/// What every page of a report asks for.
pub(crate) struct Question<'a> {
    /// The host of the project, in small letters.
    pub(crate) site: &'a str,
    pub(crate) period: Period,
}

impl Question<'_> {
    /// What every row says about where it comes from.
    pub(crate) fn details(&self, property: &str) -> Details {
        Details::new()
            .with("property", property)
            .and(self.period.details())
    }
}

/// The pattern of the hosts of a site: its own one and those below it.
pub(crate) fn hosts_of(site: &str) -> String {
    format!(r"([a-z0-9-]+\.)*{}", site.replace('.', r"\."))
}

/// Reads the figures of the site of a project, one page after the other.
pub(crate) async fn run(
    google: Google,
    host: &HostHandle,
    request: &RunRequest,
) -> Answer<RunResult> {
    let period = Period::read(request, host.now())?;
    let period = period.ok_or_else(|| {
        let sentence = format!("{START} and {END} must be filled in.");
        CallError::permanent("invalid_input", sentence.clone()).person(sentence)
    })?;
    let site = project_host(&request.project.domain)
        .map_err(|_| CallError::permanent("invalid_input", NO_SITE).person(NO_SITE))?;
    let account = Account::of(google, host)?;
    let property = account.property_for(&site)?;
    let http = host.http()?.as_ref();
    let token = access_token(http, account.sign_in()?).await;
    let token = token.map_err(|failed| failed.of_run(token::SOURCE))?;
    let address = match property {
        Property::Search { name, .. } => performance::address(name),
        Property::Analytics(number) => traffic::address(number),
    }?;
    let question = Question {
        site: &site,
        period,
    };
    let mut observations = Vec::new();
    let mut remarks = Remarks::default();
    let mut offset = 0;
    while offset < MOST_ROWS {
        let body = match property {
            Property::Search { .. } => performance::body(&question, offset),
            Property::Analytics(_) => traffic::body(&question, offset),
        };
        let answer = ask(http, SOURCE, Asked::Figures, page(&address, &token, &body)).await;
        let answer = answer.map_err(|failed| failed.of_run(SOURCE))?;
        let batch: Vec<&Row> = rows(answer.get("rows")).collect();
        observations.extend(batch.iter().filter_map(|row| match property {
            Property::Search { name, property } => {
                performance::observation(&question, name, property, row)
            }
            Property::Analytics(number) => Some(traffic::observation(&question, number, row)),
        }));
        let count = batch.len() as u64;
        let is_last = count < PAGE
            || (google == Google::Analytics && traffic::is_all(&answer, offset + count));
        remarks = remarks.and(Remarks::of(&answer));
        if is_last {
            break;
        }
        offset += PAGE;
    }
    if observations.is_empty() {
        return Ok(found(observations));
    }
    if offset >= MOST_ROWS {
        observations.push(limit_reached(period));
    }
    observations.extend(remarks.lines(&period.details()));
    observations.extend(open_days(google, period, host.now()));
    Ok(found(observations))
}

fn page(address: &Url, token: &Secret, body: &Value) -> HttpRequest {
    let bearer = format!("Bearer {}", token.reveal());
    HttpRequest::new(Method::Post, address.clone())
        .header("authorization", bearer)
        .json(body)
}

fn found(observations: Vec<Observation>) -> RunResult {
    RunResult {
        observations,
        ..RunResult::default()
    }
}

/// Says that there are more rows than a run reads.
fn limit_reached(period: Period) -> Observation {
    Observation {
        value: Some(Observed::Number(Number::from(MOST_ROWS))),
        ..observation("collection-limit", "Row limit reached", period.details())
    }
}

/// A number of a row, or its text as it was sent.
pub(crate) fn as_sent(value: &Value) -> Value {
    number(Some(value)).map_or_else(|| value.clone(), Value::Number)
}
