// SPDX-License-Identifier: Apache-2.0
//! The one thing every service does: it answers a buyer's question.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::manifest::{Metering, Offer};
use ever_pinler_plugin_api::plugin::not_offered;
use ever_pinler_plugin_api::settings::Field;
use ever_pinler_research_provider_api::{Cost, Plan, RunRequest, RunResult};
use ever_pinler_supplier_evidence::{
    InputCheck, Method, Sample, analyze_answer, comparison_field, is_blank, project_site_if_any,
};
use ever_pinler_text_rules::characters::trim;
use serde_json::{Number, Value};

use crate::AnswerService;
use crate::services::{Question, Read, brave, exa, grok, you};

const KEY: &str = "answers";
const PROMPT: &str = "Buyer question";
/// The longest question, in characters.
const LONGEST_PROMPT: usize = 4000;

pub(crate) fn offer(name: &str) -> Offer {
    let what = format!("Sample a research answer through the {name} API and inspect its evidence.");
    Offer::new(KEY, what)
        .fields(vec![
            Field::text("prompt", PROMPT).required(),
            Field::text("brand", "Brand name to match").says_optional(),
            comparison_field(),
        ])
        .metering(Metering::PerRun)
}

/// Checks the whole input. A run is one question.
pub(crate) fn plan(request: &RunRequest) -> Answer<Plan> {
    if request.operation != KEY {
        return Err(not_offered(&request.operation));
    }
    if !is_blank(request.input.get("prompt")) {
        question(request)?;
    }
    Ok(Plan::PER_RUN)
}

fn question(request: &RunRequest) -> Answer<Question<'_>> {
    let mut check = InputCheck::new(&request.input);
    let prompt = check.text("prompt", PROMPT, LONGEST_PROMPT);
    check.end()?;
    project_site_if_any(&request.project.domain)?;
    Ok(Question {
        prompt,
        project: &request.project,
    })
}

pub(crate) async fn run(
    service: AnswerService,
    host: &HostHandle,
    request: &RunRequest,
) -> Answer<RunResult> {
    if request.operation != KEY {
        return Err(not_offered(&request.operation));
    }
    let question = question(request)?;
    let read = match service {
        AnswerService::Brave => brave::ask(host, &question).await?,
        AnswerService::Exa => exa::ask(host, &question).await?,
        AnswerService::Grok => grok::ask(host, &question).await?,
        AnswerService::You => you::ask(host, &question).await?,
    };
    result(service, request, &question, read)
}

fn result(
    service: AnswerService,
    request: &RunRequest,
    question: &Question<'_>,
    read: Read,
) -> Answer<RunResult> {
    if trim(&read.answer).is_empty() {
        let log = "No readable answer was returned.";
        return Err(CallError::permanent("no_answer", log));
    }
    let sample = Sample {
        prompt: question.prompt,
        engine: service.known().id,
        method: Method::ModelApi,
        answer: &read.answer,
        brand: request.input.get("brand").and_then(Value::as_str),
        comparison: request.input.get("comparisonDomains"),
        citations: read.citations,
        passages: read.passages,
        is_incomplete: read.is_incomplete || read.is_truncated,
        is_truncated: read.is_truncated,
        model: read.model.as_deref(),
        requested_model: read.requested_model.as_deref(),
        locale: read.locale,
        ..Sample::default()
    };
    let result = analyze_answer(&request.project.domain, &sample)?;
    let cost = read.cost.and_then(cost);
    Ok(RunResult { cost, ..result })
}

/// What a service says an answer cost. A number below nothing is no cost.
fn cost(amount: Number) -> Option<Cost> {
    let is_cost = amount.as_f64().is_some_and(|amount| amount >= 0.0);
    is_cost.then(|| Cost {
        amount,
        currency: "USD".to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_costs_nothing_or_more() {
        let read = |amount| Number::from_f64(amount).and_then(cost);
        assert_eq!(read(-0.01), None);
        for amount in [0.0, 0.0042] {
            let cost = read(amount).expect("a cost");
            assert_eq!(cost.amount.as_f64(), Some(amount));
            assert_eq!(cost.currency, "USD");
        }
    }
}
