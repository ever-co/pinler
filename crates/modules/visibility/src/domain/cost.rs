// SPDX-License-Identifier: Apache-2.0
//! What tracking costs a month, before anything is saved.
//!
//! One sample costs the price of its engine, in the slow mode where the engine has one, plus the judge's reading of the
//! answer. A prompt costs, each month, the sum over its engines of samples a day times 30 times that. A run now asks every
//! chosen engine once, at once, so it costs the fast price plus the judge per engine.

use ever_pinler_answer_engine_api::Price;

/// The days of a month in every projection.
pub(crate) const DAYS_A_MONTH: u64 = 30;

/// An engine as the projection sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Planned {
    pub(crate) key: String,
    pub(crate) samples_per_day: u32,
    pub(crate) price: Price,
}

/// What one engine costs a month.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EngineCost {
    pub(crate) key: String,
    pub(crate) samples_per_month: u64,
    pub(crate) monthly_micros: u64,
}

/// What tracking costs, in millionths of a US dollar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Projection {
    pub(crate) prompts: u64,
    pub(crate) samples_per_month: u64,
    pub(crate) monthly_micros: u64,
    /// Every prompt asked once of every engine, at once.
    pub(crate) run_now_micros: u64,
    pub(crate) engines: Vec<EngineCost>,
}

/// The price of one scheduled sample: slow where the engine has a slow mode.
pub(crate) fn per_sample(price: Price, judge_micros: u64) -> u64 {
    price
        .slow_micros
        .unwrap_or(price.fast_micros)
        .saturating_add(judge_micros)
}

/// The cost of `prompts` prompts on these engines, each answer read by a judge at `judge_micros`.
pub(crate) fn project(prompts: u64, engines: &[Planned], judge_micros: u64) -> Projection {
    let costs: Vec<EngineCost> = engines
        .iter()
        .map(|engine| {
            let samples = prompts * u64::from(engine.samples_per_day) * DAYS_A_MONTH;
            EngineCost {
                key: engine.key.clone(),
                samples_per_month: samples,
                monthly_micros: samples.saturating_mul(per_sample(engine.price, judge_micros)),
            }
        })
        .collect();
    let run_once: u64 = engines
        .iter()
        .map(|engine| engine.price.fast_micros + judge_micros)
        .sum();
    Projection {
        prompts,
        samples_per_month: costs.iter().map(|one| one.samples_per_month).sum(),
        monthly_micros: costs.iter().map(|one| one.monthly_micros).sum(),
        run_now_micros: run_once.saturating_mul(prompts),
        engines: costs,
    }
}

/// What a run now of one prompt costs: each engine asked once at its price, and each answer read by the judge.
pub(crate) fn run_now(prices: &[u64], judge_micros: u64) -> u64 {
    prices
        .iter()
        .map(|price| price.saturating_add(judge_micros))
        .fold(0, u64::saturating_add)
}

/// An amount in millionths of a US dollar as a person reads it, with at least two decimals: `0.063`, `12.50`.
pub(crate) fn dollars(micros: u64) -> String {
    let whole = micros / 1_000_000;
    let fraction = format!("{:06}", micros % 1_000_000);
    let fraction = fraction.trim_end_matches('0');
    format!("{whole}.{fraction:0<2}")
}

#[cfg(test)]
mod tests {
    use super::*;

    const CENT: u64 = 10_000;

    #[test]
    fn a_run_now_costs_each_engine_once_with_its_reading() {
        assert_eq!(run_now(&[10_000, 20_000, 30_000], 1_000), 63_000);
        assert_eq!(run_now(&[], 1_000), 0, "no engine, nothing to pay");
        assert_eq!(run_now(&[u64::MAX, 1], 1), u64::MAX, "never wraps");
    }

    #[test]
    fn an_amount_reads_in_dollars() {
        assert_eq!(dollars(63_000), "0.063");
        assert_eq!(dollars(12_500_000), "12.50");
        assert_eq!(dollars(0), "0.00");
        assert_eq!(dollars(1), "0.000001");
        assert_eq!(dollars(148_500_000), "148.50");
    }

    fn engine(key: &str, samples_per_day: u32, fast: u64, slow: Option<u64>) -> Planned {
        let price = Price {
            fast_micros: fast,
            slow_micros: slow,
        };
        Planned {
            key: key.to_owned(),
            samples_per_day,
            price,
        }
    }

    #[test]
    fn the_example_of_the_plan_holds_to_the_cent() {
        let three = |samples| ["one", "two", "three"].map(|key| engine(key, samples, CENT, None));
        let thrice = project(50, &three(3), CENT / 10);
        assert_eq!(thrice.samples_per_month, 13_500);
        assert_eq!(thrice.monthly_micros, 148_500_000, "148.50 US dollars");
        let once = project(50, &three(1), CENT / 10);
        assert_eq!(once.monthly_micros, 49_500_000, "49.50 US dollars");
    }

    #[test]
    fn a_slow_mode_carries_the_schedule_and_a_run_now_goes_fast() {
        let engines = [
            engine("batch", 2, 12_000, Some(6_000)),
            engine("app", 1, 30_000, None),
        ];
        let names_only = project(20, &engines, 0);
        assert_eq!(
            names_only.monthly_micros, 25_200_000,
            "20 * (2 * 30 * 0.6 + 30 * 3) cents"
        );
        assert_eq!(names_only.run_now_micros, 20 * 42_000);
        assert_eq!(names_only.engines[0].samples_per_month, 1_200);
        let nothing = project(0, &engines, 1_000);
        assert_eq!((nothing.monthly_micros, nothing.run_now_micros), (0, 0));
    }
}
