// SPDX-License-Identifier: Apache-2.0
//! A choice on its way into the table: what it may say, and the sentence when it says something else.

use std::collections::BTreeMap;

use ever_pinler_connections_api::models::{
    Choice, Choices, ConnectedModel, ModelName, ModelPrice, Work,
};
use ever_pinler_core::name::PartId;
use ever_pinler_core::problem::{FieldProblem, Problem};
use time::Date;

use super::table::{Allowed, Lines, PriceLine, Prices};
use super::views::{ChoicesInput, PriceInput, Reference, micros};

const LONGEST_NAME: usize = 200;
const HIGHEST_PRICE: f64 = 1_000_000.0;
const CHECK_IT: &str = "Check the choice of models.";
const NO_SECOND: &str = "Ever SI says when its model does not answer. Choose a second model for the other kinds of work.";
const OF_THE_WORKSPACE: &str = "The list of models, the switch and the prices belong to the workspace. A project only chooses among them.";

/// A choice that may be saved.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Checked {
    pub(crate) lines: Lines,
    pub(crate) allowed: Option<Allowed>,
    pub(crate) only_free: bool,
    pub(crate) prices: Prices,
}

/// Collects what is wrong, each with its place in the request.
struct Checker<'a> {
    known: &'a [PartId],
    problems: Vec<FieldProblem>,
}

impl Checker<'_> {
    fn wrong(&mut self, path: String, message: impl Into<String>) {
        let message = message.into();
        self.problems.push(FieldProblem { path, message });
    }

    /// The model of a reference, when there is such a plugin here.
    fn model(&mut self, path: &str, reference: Reference) -> Option<ModelName> {
        let asked = reference.plugin.clone();
        let named = reference
            .name()
            .filter(|name| self.known.contains(&name.plugin));
        let Some(name) = named else {
            let sentence = format!("There is no model plugin {asked} here.");
            self.wrong(format!("{path}.plugin"), sentence);
            return None;
        };
        let is_fit = |model: &String| {
            let length = model.chars().count();
            model.trim() == model
                && (1..=LONGEST_NAME).contains(&length)
                && !model.chars().any(char::is_control)
        };
        if !name.model.as_ref().is_none_or(is_fit) {
            let sentence = format!("Name a model in 1 to {LONGEST_NAME} characters.");
            self.wrong(format!("{path}.model"), sentence);
            return None;
        }
        Some(name)
    }

    fn price(&mut self, path: &str, input: PriceInput, today: Date) -> Option<PriceLine> {
        let name = self.model(&format!("{path}.model"), input.model);
        let sides = [
            ("inputUsd", input.input_usd),
            ("outputUsd", input.output_usd),
        ];
        for (side, usd) in sides {
            // A number that is none fails every comparison, so the question is asked this way round.
            if !(0.0..=HIGHEST_PRICE).contains(&usd) {
                self.wrong(
                    format!("{path}.{side}"),
                    "A price is from 0 to 1,000,000 US dollars.",
                );
                return None;
            }
        }
        let price = ModelPrice {
            input: micros(input.input_usd),
            output: micros(input.output_usd),
            written_on: Some(today),
        };
        name.map(|name| PriceLine { name, price })
    }
}

/// Checks a request. `known` are the model plugins of this installation, connected or not, `before` the prices that
/// stand there now: one that stays the same keeps its day.
pub(crate) fn checked(
    input: ChoicesInput,
    of_a_project: bool,
    known: &[PartId],
    before: &Prices,
    today: Date,
) -> Result<Checked, Problem> {
    let of_workspace = input.allowed.is_some() || input.only_free || !input.prices.is_empty();
    if of_a_project && of_workspace {
        return Err(Problem::bad_request(OF_THE_WORKSPACE));
    }
    let mut checker = Checker {
        known,
        problems: Vec::new(),
    };
    let mut lines = BTreeMap::new();
    for (place, line) in input.lines.into_iter().enumerate() {
        let path = format!("lines[{place}]");
        let work = Work::from(line.work);
        if work == Work::Chat && line.second.is_some() {
            checker.wrong(format!("{path}.second"), NO_SECOND);
        }
        let mut model = |side: &str, reference: Option<Reference>| {
            reference.and_then(|one| checker.model(&format!("{path}.{side}"), one))
        };
        let choice = Choice {
            first: model("first", line.first),
            second: model("second", line.second),
        };
        if lines.insert(work, choice).is_some() {
            checker.wrong(
                format!("{path}.work"),
                "This kind of work stands there twice.",
            );
        }
    }
    lines.retain(|_, line| *line != Choice::default());
    let allowed = input.allowed.map(|list| {
        let mut allowed = Vec::new();
        for (place, one) in list.into_iter().enumerate() {
            let model = checker.model(&format!("allowed[{place}]"), one);
            allowed.extend(model.filter(|model| !allowed.contains(model)));
        }
        Allowed(allowed)
    });
    let mut prices: Vec<PriceLine> = Vec::new();
    for (place, one) in input.prices.into_iter().enumerate() {
        let path = format!("prices[{place}]");
        let Some(mut line) = checker.price(&path, one, today) else {
            continue;
        };
        if prices.iter().any(|other| other.name == line.name) {
            checker.wrong(format!("{path}.model"), "This model has two prices.");
        }
        let same = |old: &&PriceLine| {
            let of = |price: ModelPrice| (price.input, price.output);
            old.name == line.name && of(old.price) == of(line.price)
        };
        if let Some(old) = before.0.iter().find(same) {
            line.price = old.price;
        }
        prices.push(line);
    }
    if !checker.problems.is_empty() {
        return Err(Problem::invalid(CHECK_IT, checker.problems));
    }
    Ok(Checked {
        lines: Lines(lines),
        allowed,
        only_free: input.only_free,
        prices: Prices(prices),
    })
}

/// Refuses a line whose model the rules of the workspace would refuse at the first question.
pub(crate) fn keep_the_rules(
    lines: &Lines,
    rules: &Choices,
    connected: &[ConnectedModel],
) -> Result<(), Problem> {
    let models = lines
        .0
        .values()
        .flat_map(|line| [&line.first, &line.second]);
    for model in models.flatten() {
        rules.may_be_used(model, connected)?;
    }
    Ok(())
}
