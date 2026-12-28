// SPDX-License-Identifier: Apache-2.0
//! What a plan costs at most. Pinler does the sums, never the model.
//!
//! A step that uses an ability asks a model for the first uses, again after every few answers, and once more to say what it
//! found. Each question is counted with the longest text it can have and the longest answer. What is set aside before a
//! real question is computed by the same function, so a run whose questions are as long as they can be sets aside exactly
//! the sum of the plan.

use ever_pinler_agents_api::{Plan, PlanStep, StepWork, Usd};
use ever_pinler_connections_api::models::{ModelAnswer, ModelPrice};

use super::limits::Limits;

/// A price is for so many units.
const UNITS_OF_A_PRICE: u128 = 1_000_000;

/// What one step costs at most.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StepCost {
    /// How often it asks a model.
    pub questions: u32,
    /// Units of text of these questions with their answers.
    pub units: u64,
    /// In millionths of a US dollar, its paid services included. Nothing when the price of the model is not known.
    pub most: Option<u64>,
}

/// What a plan costs at most.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanCost {
    /// Each step, in their order.
    pub steps: Vec<StepCost>,
    /// All of them together.
    pub sum: StepCost,
}

/// How often a step asks a model when everything goes as planned.
#[must_use]
pub fn questions_of(step: &PlanStep, limits: &Limits) -> u32 {
    match step.work() {
        Some(StepWork::Uses(_)) => {
            let rounds = step.times().div_ceil(limits.question.calls_at_once.max(1));
            rounds.saturating_add(1)
        }
        Some(StepWork::Thinks) => 1,
        Some(StepWork::Waits(_)) | None => 0,
    }
}

/// The most a question to a model costs, in millionths of a US dollar, rounded up: so many units go in, and up to so many
/// come out.
#[must_use]
pub fn most_of_a_question(units: u64, answer_units: u64, price: ModelPrice) -> u64 {
    let of = |units: u64, price: u64| u128::from(units) * u128::from(price);
    let whole = of(units, price.input).saturating_add(of(answer_units, price.output));
    u64::try_from(whole.div_ceil(UNITS_OF_A_PRICE)).unwrap_or(u64::MAX)
}

/// The price a question is set aside with. When an owner chose a second model for the time the first does not answer, the
/// dearer of both counts, and one price that nobody knows makes the whole not known.
#[must_use]
pub fn price_of(model: &ModelAnswer) -> Option<ModelPrice> {
    let first = model.first.price?;
    let Some(second) = &model.second else {
        return Some(first);
    };
    let second = second.price?;
    Some(ModelPrice {
        input: first.input.max(second.input),
        output: first.output.max(second.output),
        written_on: first.written_on.min(second.written_on),
    })
}

/// What a plan costs at most with a model of this price.
#[must_use]
pub fn cost_of(plan: &Plan, price: Option<ModelPrice>, limits: &Limits) -> PlanCost {
    let steps: Vec<StepCost> = plan
        .steps
        .iter()
        .map(|step| cost_of_a_step(step, price, limits))
        .collect();
    let nothing = StepCost {
        most: Some(0),
        ..StepCost::default()
    };
    let sum = steps.iter().fold(nothing, |sum, step| StepCost {
        questions: sum.questions.saturating_add(step.questions),
        units: sum.units.saturating_add(step.units),
        most: sum
            .most
            .zip(step.most)
            .map(|(sum, step)| sum.saturating_add(step)),
    });
    PlanCost { steps, sum }
}

fn cost_of_a_step(step: &PlanStep, price: Option<ModelPrice>, limits: &Limits) -> StepCost {
    let (units, answer) = (
        u64::from(limits.question.units),
        u64::from(limits.question.answer_units),
    );
    let questions = questions_of(step, limits);
    let paid = step.most_usd.map_or(0, Usd::micros);
    let most_of_all = |price| {
        let one = most_of_a_question(units, answer, price);
        one.saturating_mul(u64::from(questions))
            .saturating_add(paid)
    };
    StepCost {
        questions,
        units: (units + answer).saturating_mul(u64::from(questions)),
        most: if questions == 0 {
            Some(paid)
        } else {
            price.map(most_of_all)
        },
    }
}
