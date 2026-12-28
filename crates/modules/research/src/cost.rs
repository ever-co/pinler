// SPDX-License-Identifier: Apache-2.0
//! What a run is expected to cost: the plan of its supplier, and what earlier runs of its series cost.

use ever_pinler_answer_via_research::CallPrice;
use ever_pinler_research_provider_api::{Cost, Plan};
use serde_json::Value;

use crate::views::{AmountView, HistoricalCost};

/// The least, the most and the mean of the costs of a series, when every one names the same currency. A cost that is
/// no number, or below zero, is left out, as the old app left it out.
pub(crate) fn historical(costs: Vec<Value>) -> Option<HistoricalCost> {
    let read = costs
        .into_iter()
        .filter_map(|cost| serde_json::from_value::<Cost>(cost).ok());
    let samples: Vec<(f64, String)> = read
        .filter_map(|cost| Some((cost.amount.as_f64()?, cost.currency)))
        .filter(|(amount, _)| amount.is_finite() && *amount >= 0.0)
        .collect();
    let (_, currency) = samples.first()?;
    if samples.iter().any(|(_, other)| other != currency) {
        return None;
    }
    let amounts = samples.iter().map(|(amount, _)| *amount);
    let minimum = amounts.clone().fold(f64::INFINITY, f64::min);
    let maximum = amounts.clone().fold(f64::NEG_INFINITY, f64::max);
    let count = u32::try_from(samples.len()).ok()?;
    let mean = amounts.sum::<f64>() / f64::from(count);
    Some(HistoricalCost {
        currency: currency.clone(),
        samples: count,
        minimum,
        maximum,
        mean,
    })
}

/// The most a plan uses, in what the supplier counts: its calls, or the one run. Nothing for a free offer.
pub(crate) fn most_of(plan: &Plan) -> Vec<AmountView> {
    if plan.units == 0 {
        return Vec::new();
    }
    let (amount, one, many) = match plan.planned_calls {
        Some(calls) => (calls, "supplier call", "supplier calls"),
        None => (u64::from(plan.metered_runs), "metered run", "metered runs"),
    };
    let unit = if amount == 1 { one } else { many };
    vec![AmountView {
        amount,
        unit: unit.to_owned(),
    }]
}

/// The most a plan costs in US dollars, when the table prices a call of the supplier: each unit is one call. Nothing
/// for a free offer, which the list of what it uses already says.
pub(crate) fn most_usd(plan: &Plan, provider: &str, prices: &[CallPrice]) -> Option<f64> {
    if plan.units == 0 {
        return None;
    }
    let price = prices.iter().find(|price| price.provider == provider)?;
    let micros = plan.units.saturating_mul(price.micros);
    let micros = u32::try_from(micros).ok()?;
    Some(f64::from(micros) / 1_000_000.0)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_costs_of_one_currency_give_the_least_the_most_and_the_mean() {
        let costs = vec![
            json!({ "amount": 0.01, "currency": "USD" }),
            json!({ "amount": 0.03, "currency": "USD" }),
            json!({ "amount": -1, "currency": "USD" }),
            json!({ "amount": "free", "currency": "USD" }),
        ];
        let found = historical(costs);
        let expected = HistoricalCost {
            currency: "USD".to_owned(),
            samples: 2,
            minimum: 0.01,
            maximum: 0.03,
            mean: 0.02,
        };
        assert_eq!(found, Some(expected));
    }

    #[test]
    fn two_currencies_or_none_give_no_cost() {
        let mixed = vec![
            json!({ "amount": 1, "currency": "USD" }),
            json!({ "amount": 1, "currency": "EUR" }),
        ];
        assert_eq!(historical(mixed), None);
        assert_eq!(historical(Vec::new()), None);
    }

    #[test]
    fn a_price_counts_calls_or_the_run_and_a_free_offer_nothing() {
        let calls = Plan {
            metered_runs: 1,
            planned_calls: Some(3),
            units: 3,
        };
        let one_call = Plan {
            metered_runs: 1,
            planned_calls: Some(1),
            units: 1,
        };
        let run = Plan {
            metered_runs: 1,
            planned_calls: None,
            units: 1,
        };
        let said = |plan: &Plan| -> Vec<(u64, String)> {
            most_of(plan)
                .into_iter()
                .map(|most| (most.amount, most.unit))
                .collect()
        };
        assert_eq!(said(&calls), vec![(3, "supplier calls".to_owned())]);
        assert_eq!(said(&one_call), vec![(1, "supplier call".to_owned())]);
        assert_eq!(said(&run), vec![(1, "metered run".to_owned())]);
        assert_eq!(said(&Plan::FREE), Vec::new());
    }

    #[test]
    fn a_priced_supplier_says_the_most_in_dollars() {
        const TABLE: &[CallPrice] = &[CallPrice {
            provider: "made-up-serp",
            micros: 4_000,
            priced_on: "2026-12-21",
            plan: "Made-up: 10,000 searches a month for 40 US dollars",
        }];
        let calls = Plan {
            metered_runs: 1,
            planned_calls: Some(3),
            units: 3,
        };
        assert_eq!(most_usd(&calls, "made-up-serp", TABLE), Some(0.012));
        assert_eq!(most_usd(&Plan::FREE, "made-up-serp", TABLE), None);
        assert_eq!(most_usd(&calls, "made-up-news", TABLE), None);
    }
}
