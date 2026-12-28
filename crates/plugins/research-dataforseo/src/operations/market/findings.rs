// SPDX-License-Identifier: Apache-2.0
//! What the index holds about a topic or a site.
//!
//! The answer repeats the question. One to another question, or with a row that cannot be right, is refused as a whole.

use std::collections::BTreeSet;

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_host_rules::is_host_name;
use ever_pinler_research_provider_api::{
    Observation, Observed, Recommendation, RunRequest, RunResult,
};
use ever_pinler_supplier_evidence::values::{list, number, object, text};
use ever_pinler_supplier_evidence::{Details, observation};
use ever_pinler_text_rules::characters::trim;
use serde_json::{Number, Value};
use time::Date;

use super::{FIRST_DAY, Index, MOST_SITES};
use crate::operations::numbers::{count, is_same};
use crate::wire::{NO_ROWS, Row, code_of};

const INCONSISTENT: &str = "The supplier returned an inconsistent market index result.";
/// How long the month `2025-08` is.
const MONTH_LENGTH: usize = 7;
/// How many sites the recommendation points at.
const POINTED_AT: usize = 3;

/// What an answer repeats of the question beside its target.
const REPEATED: [&str; 6] = [
    "platform",
    "location_code",
    "location_name",
    "language_code",
    "date_from",
    "date_to",
];

/// Reads the answer to the question `asked`. `today` ends a period without an end.
pub(crate) fn findings(
    index: Index,
    request: &RunRequest,
    asked: &Row,
    task: &Row,
    today: Date,
) -> Answer<RunResult> {
    let topic = trim(text(request.input.get("keyword")));
    answers_the_question(asked, object(task.get("data")), topic)?;
    let source = source(index, asked, task, topic)?;
    let data = found(task)?;
    let (mut observations, left_out) = match (index, data) {
        (_, None) => (Vec::new(), 0),
        (Index::Sources, Some(data)) => (sites(data, &source)?, 0),
        (Index::History, Some(data)) => months(data, &source, period(asked, today))?,
    };
    let returned = observations.len();
    let receipt = source
        .with("status", number(task.get("status_code")))
        .with("attemptedCalls", 1)
        .with("returnedRows", returned);
    let receipt = match index {
        Index::Sources => receipt.with("rowLimit", MOST_SITES),
        Index::History => receipt.with("outsidePeriod", left_out),
    };
    observations.push(Observation {
        value: Some(Observed::Number(1.into())),
        ..observation("collection-receipt", "Supplier requests", receipt)
    });
    let has_sites = index == Index::Sources && returned > 0;
    Ok(RunResult {
        observations,
        recommendations: has_sites.then(|| review(returned)).into_iter().collect(),
        cost: None,
    })
}

fn inconsistent() -> CallError {
    CallError::permanent("inconsistent_answer", INCONSISTENT)
}

/// Refuses an answer that names something else than the question did. The supplier repeats a topic with or without the
/// escapes it was sent with.
fn answers_the_question(asked: &Row, said: &Row, topic: &str) -> Answer<()> {
    let is_repeated = |name: &str| {
        let both = asked.get(name).zip(said.get(name));
        both.is_none_or(|(asked, said)| is_same(asked, said))
    };
    let is_target = said.get("target").is_none_or(|said| {
        let Some([said]) = list(Some(said)) else {
            return false;
        };
        let said = object(Some(said));
        let mut members = target(asked).iter();
        members.all(|(name, asked)| {
            let said = said.get(name);
            let is_topic = name == "keyword" && said.and_then(Value::as_str) == Some(topic);
            is_topic || said == Some(asked)
        })
    });
    let is_answer = REPEATED.into_iter().all(is_repeated) && is_target;
    is_answer.then_some(()).ok_or_else(inconsistent)
}

fn target(asked: &Row) -> &Row {
    let targets = list(asked.get("target")).unwrap_or_default();
    object(targets.first())
}

/// What every finding of one answer has in common.
fn source(index: Index, asked: &Row, task: &Row, topic: &str) -> Answer<Details> {
    let id = trim(text(task.get("id")));
    if id.is_empty() {
        return Err(inconsistent());
    }
    let asked_for = |name: &str| asked.get(name).cloned();
    let place = asked_for("location_code").or_else(|| asked_for("location_name"));
    let source = Details::new()
        .with("taskId", id)
        .with("scope", "supplier-answer-index")
        .with("platform", asked_for("platform"))
        .with("location", place)
        .with("language", asked_for("language_code"));
    Ok(match index {
        Index::Sources => source.with("keyword", topic),
        Index::History => source
            .with("target", target(asked).get("domain").cloned())
            .with("includeSubdomains", true)
            .with("dateFrom", asked_for("date_from"))
            .with("dateTo", asked_for("date_to")),
    })
}

/// The one result of a task, or nothing when the index holds none.
fn found(task: &Row) -> Answer<Option<&Row>> {
    let result = task.get("result");
    if code_of(task.get("status_code")) == Some(NO_ROWS) {
        let is_empty =
            result.is_none_or(Value::is_null) || list(result).is_some_and(<[_]>::is_empty);
        return is_empty.then_some(None).ok_or_else(inconsistent);
    }
    match list(result) {
        Some([one]) => Ok(Some(object(Some(one)))),
        _ => Err(inconsistent()),
    }
}

/// How often something was named and how often it was searched for. Nothing is said about what the supplier left out,
/// except that how often it was named must be there.
struct Named {
    mentions: Option<Number>,
    searches: Option<Number>,
}

impl Named {
    fn of(metrics: &Row) -> Answer<Self> {
        let written = metrics.get("mentions").ok_or_else(inconsistent)?;
        Ok(Self {
            mentions: count_or_null(Some(written))?,
            searches: count_or_null(metrics.get("ai_search_volume"))?,
        })
    }

    fn finding(self, kind: &str, label: String, source: &Details) -> Observation {
        let details = source.clone().with("aiSearchVolume", self.searches);
        Observation {
            value: self.mentions.map(Observed::Number),
            ..observation(kind, label, details)
        }
    }
}

fn count_or_null(value: Option<&Value>) -> Answer<Option<Number>> {
    let written = value.filter(|value| !value.is_null());
    let count = written.map(|written| count(Some(written)).ok_or_else(inconsistent));
    count.transpose()
}

/// The sites named for a topic, in the order of the supplier.
fn sites(data: &Row, source: &Details) -> Answer<Vec<Observation>> {
    let sites = list(object(data.get("aggregated_metrics")).get("sources_domain"));
    let sites = sites.filter(|sites| sites.len() <= MOST_SITES);
    let read = |site: &Value| {
        let site = object(Some(site));
        let host = text(site.get("key"));
        // Some sites have an underscore in their name.
        if !is_host_name(&host.replace('_', "a")) {
            return Err(inconsistent());
        }
        let host = host.to_ascii_lowercase();
        Ok(Named::of(site)?.finding("market-source-domain", host, source))
    };
    let sites = sites.ok_or_else(inconsistent)?.iter().map(read);
    once_each(sites.collect::<Answer<_>>()?)
}

/// The months of a site in their order, and how many the supplier sent that nobody asked for.
fn months(
    data: &Row,
    source: &Details,
    (first, last): (String, String),
) -> Answer<(Vec<Observation>, usize)> {
    let counted = count(data.get("items_count")).and_then(|counted| counted.as_u64());
    let written: &[Value] = match data.get("items") {
        Some(Value::Null) if counted == Some(0) => &[],
        items => list(items).ok_or_else(inconsistent)?,
    };
    if counted != Some(written.len() as u64) {
        return Err(inconsistent());
    }
    let read = |item: &Value| {
        let item = object(Some(item));
        let month = month(item).ok_or_else(inconsistent)?;
        let named = Named::of(object(item.get("metrics")))?;
        Ok(named.finding("market-mention-month", month, source))
    };
    let mut months: Vec<Observation> = written.iter().map(read).collect::<Answer<_>>()?;
    months.retain(|month| (&first..=&last).contains(&&month.label));
    months.sort_by(|one, other| one.label.cmp(&other.label));
    let left_out = written.len() - months.len();
    Ok((once_each(months)?, left_out))
}

/// `2025-08`.
fn month(item: &Row) -> Option<String> {
    let whole = |name: &str| number(item.get(name))?.as_u64();
    let year = whole("year").filter(|year| (2_000..=9_999).contains(year))?;
    let month = whole("month").filter(|month| (1..=12).contains(month))?;
    Some(format!("{year}-{month:02}"))
}

/// The first and the last month that was asked for.
fn period(asked: &Row, today: Date) -> (String, String) {
    let month = |name: &str, otherwise: Date| {
        let day = asked.get(name).and_then(Value::as_str);
        let mut day = day.map_or_else(|| otherwise.to_string(), str::to_owned);
        day.truncate(MONTH_LENGTH);
        day
    };
    (month("date_from", FIRST_DAY), month("date_to", today))
}

/// Refuses a site or a month that is there twice.
fn once_each(findings: Vec<Observation>) -> Answer<Vec<Observation>> {
    let labels: BTreeSet<&str> = findings.iter().map(|one| one.label.as_str()).collect();
    let is_once_each = labels.len() == findings.len();
    is_once_each.then_some(findings).ok_or_else(inconsistent)
}

fn review(sites: usize) -> Recommendation {
    let why = "Inspect relevant publishers and run a source-domain history check to see how their indexed mentions changed.";
    Recommendation {
        priority: None,
        title: "Review the sources cited for this topic".to_owned(),
        reason: why.to_owned(),
        evidence: (0..sites.min(POINTED_AT) as u64).collect(),
    }
}
