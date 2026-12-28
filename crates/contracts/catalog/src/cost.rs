// SPDX-License-Identifier: Apache-2.0

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::Day;

/// What a run costs: what the service takes of its own units, and the same in US dollars where that is known.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Cost {
    /// US dollars. Nothing when the service publishes no price.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usd: Option<f64>,
    /// What the service takes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub amounts: Vec<Amount>,
    /// The price in the currency of the service, where that is not US dollars. `usd` is then the same at the rate of
    /// the day, and nothing when that rate is not known.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub own: Vec<Money>,
}

/// A currency a service sets its prices in.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "UPPERCASE")]
pub enum Currency {
    /// US dollars.
    Usd,
    /// Euros.
    Eur,
    /// Pounds sterling.
    Gbp,
}

impl Currency {
    /// Its code of three capitals.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Usd => "USD",
            Self::Eur => "EUR",
            Self::Gbp => "GBP",
        }
    }

    /// The currency of a code of three capitals.
    #[must_use]
    pub fn of_code(code: &str) -> Option<Self> {
        [Self::Usd, Self::Eur, Self::Gbp]
            .into_iter()
            .find(|currency| currency.code() == code)
    }
}

/// So much of a currency.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Money {
    /// How much.
    pub amount: f64,
    /// Of which currency.
    pub currency: Currency,
}

/// What one unit of a currency was worth in US dollars on a day. Prices are compared and added up in US dollars only;
/// a currency without a rate has no price in dollars, never a price of nothing.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Rates {
    /// The day the rates are of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub day: Option<Day>,
    /// US dollars for one unit of each currency.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub usd: BTreeMap<Currency, f64>,
}

impl Rates {
    /// So much money in US dollars, or nothing without a rate for its currency.
    #[must_use]
    pub fn in_usd(&self, money: Money) -> Option<f64> {
        match money.currency {
            Currency::Usd => Some(money.amount),
            other => self.usd.get(&other).map(|rate| money.amount * rate),
        }
    }
}

/// So many units of a service.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Amount {
    /// How many.
    pub amount: f64,
    /// Of what, for example credits.
    pub unit: String,
}

impl Cost {
    /// Nothing.
    #[must_use]
    pub const fn free() -> Self {
        Self {
            usd: Some(0.0),
            amounts: Vec::new(),
            own: Vec::new(),
        }
    }

    /// Nobody knows.
    #[must_use]
    pub const fn unknown() -> Self {
        Self {
            usd: None,
            amounts: Vec::new(),
            own: Vec::new(),
        }
    }

    /// Whether it is known to cost nothing.
    #[must_use]
    pub fn is_free(&self) -> bool {
        self.usd == Some(0.0) && self.amounts.iter().all(|one| one.amount == 0.0)
    }

    /// Both together. What nobody knows stays unknown.
    pub fn add(&mut self, other: Self) {
        self.usd = self.usd.zip(other.usd).map(|(one, other)| one + other);
        for more in other.amounts {
            match self.amounts.iter_mut().find(|one| one.unit == more.unit) {
                Some(same) => same.amount += more.amount,
                None => self.amounts.push(more),
            }
        }
        for more in other.own {
            match self
                .own
                .iter_mut()
                .find(|one| one.currency == more.currency)
            {
                Some(same) => same.amount += more.amount,
                None => self.own.push(more),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn money_is_in_dollars_only_at_a_known_rate() {
        let rates = Rates {
            day: None,
            usd: BTreeMap::from([(Currency::Eur, 1.25)]),
        };
        let euros = Money {
            amount: 2.0,
            currency: Currency::Eur,
        };
        assert_eq!(rates.in_usd(euros), Some(2.5));
        let pounds = Money {
            amount: 2.0,
            currency: Currency::Gbp,
        };
        assert_eq!(rates.in_usd(pounds), None, "never a price of nothing");
        let dollars = Money {
            amount: 2.0,
            currency: Currency::Usd,
        };
        assert_eq!(Rates::default().in_usd(dollars), Some(2.0));
        assert_eq!(Currency::of_code("GBP"), Some(Currency::Gbp));
    }
}
