// SPDX-License-Identifier: Apache-2.0
//! What a person reads about the steps of a plan: how much at most, for how much money.

use ever_pinler_agents_api::{PlanStep, StepWork};

use super::cost::StepCost;

/// Millionths of a dollar in one cent.
const CENT: u64 = 10_000;

/// An amount in US dollars, such as "0.70 USD". It is rounded up to a cent, because every amount here is a "most": less than
/// the truth would be a promise that does not hold.
#[must_use]
pub fn usd(micros: u64) -> String {
    let cents = micros.div_ceil(CENT);
    format!("{}.{:02} USD", grouped(cents / 100), cents % 100)
}

/// A whole number as a person reads it, such as "200,000".
#[must_use]
pub fn grouped(number: u64) -> String {
    let digits = number.to_string();
    let mut written = String::with_capacity(digits.len() + digits.len() / 3);
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            written.push(',');
        }
        written.push(digit);
    }
    written
}

/// What stands behind a step, such as "up to 12 · up to 0.60 USD".
#[must_use]
pub fn line_of(step: &PlanStep, cost: &StepCost) -> String {
    let mut parts = Vec::new();
    match step.work() {
        Some(StepWork::Waits(_)) => return "waits for you".to_owned(),
        Some(StepWork::Uses(_)) if step.times() > 1 => {
            parts.push(format!("up to {}", step.times()));
        }
        _ => {}
    }
    parts.push(match cost.most {
        Some(0) => "costs nothing".to_owned(),
        Some(most) => format!("up to {}", usd(most)),
        None => format!(
            "cost not known, up to {} units of text",
            grouped(cost.units)
        ),
    });
    parts.join(" · ")
}

/// What stands below a plan, such as "At most 0.70 USD." A run ends at its limit, so a sum above it is said with the limit.
#[must_use]
pub fn sum_of(cost: &StepCost, limit: u64) -> String {
    match cost.most {
        None => format!(
            "Cost not known. At most {} units of text.",
            grouped(cost.units)
        ),
        Some(0) => "This costs nothing.".to_owned(),
        Some(most) if most > limit => format!(
            "This can need up to {}. A run stops at {}.",
            usd(most),
            usd(limit)
        ),
        Some(most) => format!("At most {}.", usd(most)),
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_agents_api::Whom;
    use ever_pinler_core::name::DeclName;

    use super::*;

    #[test]
    fn an_amount_is_rounded_up_to_a_cent() {
        let table = [
            (0, "0.00 USD"),
            (1, "0.01 USD"),
            (10_000, "0.01 USD"),
            (10_001, "0.02 USD"),
            (700_000, "0.70 USD"),
            (1_234_567_890_000, "1,234,567.89 USD"),
        ];
        for (micros, expected) in table {
            assert_eq!(usd(micros), expected);
        }
    }

    #[test]
    fn a_step_says_how_much_and_for_how_much() {
        let drafts = PlanStep {
            uses: Some(DeclName::from_static("inbox.drafts")),
            at_most: Some(12),
            ..PlanStep::default()
        };
        let once = PlanStep {
            at_most: None,
            ..drafts.clone()
        };
        let person = PlanStep {
            waits_for: Some(Whom::Person),
            ..PlanStep::default()
        };
        let cost = |most| StepCost {
            questions: 4,
            units: 60_000,
            most,
        };
        let table = [
            (&drafts, cost(Some(600_000)), "up to 12 · up to 0.60 USD"),
            (&once, cost(Some(1)), "up to 0.01 USD"),
            (&once, cost(Some(0)), "costs nothing"),
            (
                &drafts,
                cost(None),
                "up to 12 · cost not known, up to 60,000 units of text",
            ),
            (&person, StepCost::default(), "waits for you"),
        ];
        for (step, cost, expected) in table {
            assert_eq!(line_of(step, &cost), expected);
        }
        let sums = [
            (cost(Some(700_000)), "At most 0.70 USD."),
            (
                cost(Some(1_000_001)),
                "This can need up to 1.01 USD. A run stops at 1.00 USD.",
            ),
            (cost(None), "Cost not known. At most 60,000 units of text."),
            (cost(Some(0)), "This costs nothing."),
        ];
        for (cost, expected) in sums {
            assert_eq!(sum_of(&cost, 1_000_000), expected);
        }
    }
}
