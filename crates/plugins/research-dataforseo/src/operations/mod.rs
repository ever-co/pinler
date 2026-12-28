// SPDX-License-Identifier: Apache-2.0
//! The kinds of research a workspace pays for: one question to the supplier, and what its answer says.

mod answers;
mod commercial;
mod form;
mod market;
mod numbers;
mod offers;
mod order;
mod questions;
mod rank;

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_research_provider_api::{Cost, Plan, RunRequest, RunResult, UNKNOWN_OPERATION};
use ever_pinler_supplier_evidence::is_blank;
use ever_pinler_supplier_evidence::values::number;
use time::Date;

use market::Index;
pub(crate) use offers::offers;

/// What a run says about a kind of research it does not have.
const UNSUPPORTED: &str = "Unsupported research operation.";
const CURRENCY: &str = "USD";

/// One kind of research.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Operation {
    Market(Index),
    Keywords,
    Rank,
    Backlinks,
    Links,
    Domain,
    Competitors,
    KeywordGap,
    LinkGap,
    Answers,
}

impl Operation {
    /// In the order people see them.
    pub(crate) const ALL: [Self; 11] = [
        Self::Market(Index::Sources),
        Self::Market(Index::History),
        Self::Keywords,
        Self::Rank,
        Self::Backlinks,
        Self::Links,
        Self::Domain,
        Self::Competitors,
        Self::KeywordGap,
        Self::LinkGap,
        Self::Answers,
    ];

    /// The key saved work names it by.
    pub(crate) const fn key(self) -> &'static str {
        match self {
            Self::Market(Index::Sources) => "market-sources",
            Self::Market(Index::History) => "market-history",
            Self::Keywords => "keywords",
            Self::Rank => "rank",
            Self::Backlinks => "backlinks",
            Self::Links => "links",
            Self::Domain => "domain",
            Self::Competitors => "competitors",
            Self::KeywordGap => "keyword-gap",
            Self::LinkGap => "link-gap",
            Self::Answers => "answers",
        }
    }

    fn of(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|one| one.key() == key)
    }
}

/// What a run will cost, once its input is right. Nobody is called. A required field that was left empty passes here,
/// because the client of the contract refuses it with the sentence it has for every supplier. Those of the market index
/// have the sentences of this plugin, as in the old app.
pub(crate) fn plan(request: &RunRequest, today: Date) -> Answer<Plan> {
    let operation = Operation::of(&request.operation).ok_or_else(|| {
        let log = format!("no offer {}", request.operation);
        CallError::permanent("unknown_operation", log).person(UNKNOWN_OPERATION)
    })?;
    if matches!(operation, Operation::Market(_)) {
        return questions::question(operation, request, today).map(|_| Plan::per_call(1));
    }
    let fields = offers::offer(operation).fields.fields;
    let mut required = fields.iter().filter(|field| field.required);
    if !required.any(|field| is_blank(request.input.get(&field.name))) {
        questions::question(operation, request, today)?;
    }
    Ok(Plan::PER_RUN)
}

/// Asks the supplier once and reads its answer.
pub(crate) async fn run(host: &HostHandle, request: &RunRequest) -> Answer<RunResult> {
    let operation = Operation::of(&request.operation)
        .ok_or_else(|| CallError::permanent("unknown_operation", UNSUPPORTED))?;
    let today = host.now().date();
    let question = questions::question(operation, request, today)?;
    let reply = question.ask(host).await?;
    let found = match operation {
        Operation::Market(index) => {
            market::findings(index, request, &question.body, &reply.task, today)
        }
        Operation::Rank => rank::findings(request, &question.body, &reply.task),
        Operation::Answers => answers::findings(request, &question.body, &reply.task),
        _ => commercial::findings(operation, &question.body, &reply),
    }?;
    let amount = number(reply.task.get("cost"));
    let cost = amount
        .filter(|amount| amount.as_f64().is_some_and(|amount| amount >= 0.0))
        .map(|amount| Cost {
            amount,
            currency: CURRENCY.to_owned(),
        });
    Ok(RunResult { cost, ..found })
}
