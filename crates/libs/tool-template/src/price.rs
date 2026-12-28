// SPDX-License-Identifier: Apache-2.0

use ever_pinler_catalog_api::{Amount, Cost, Currency, Money, Per, Price, Rates};
use serde_json::Value;

use crate::expression::{Budget, Expression};
use crate::shape::{OnWrongType, ask, read_expression};
use crate::template::TemplateError;
use crate::value::number_of;

/// One price of a tool, ready to be worked out.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PreparedPrice {
    per: Per,
    amount: f64,
    unit: String,
    /// The money for one unit of what the service takes, in the currency of the service.
    money: Option<Money>,
    most: Option<Expression>,
    actual: Option<Expression>,
    actual_header: Option<String>,
}

/// What a run gave, as far as its price cares.
pub(crate) struct Ran<'a> {
    pub(crate) has_result: bool,
    pub(crate) was_refused: bool,
    pub(crate) rows: Option<usize>,
    pub(crate) data: &'a Value,
    pub(crate) header: &'a dyn Fn(&str) -> Option<String>,
}

impl PreparedPrice {
    pub(crate) fn read(price: &Price) -> Result<Self, TemplateError> {
        let amount = price.amount.unwrap_or_default();
        let money = price.money().filter(|_| amount > 0.0);
        Ok(Self {
            per: price.per,
            amount,
            unit: price.unit.clone().unwrap_or_default(),
            money: money.map(|money| Money {
                amount: money.amount / amount,
                currency: money.currency,
            }),
            most: price.most.as_deref().map(read_expression).transpose()?,
            actual: price.actual.as_deref().map(read_expression).transpose()?,
            actual_header: price.actual_header.clone(),
        })
    }

    /// How often one run can count the price at most. Nothing for a price by the row or the unit that does not say how
    /// many there can be, or whose number this input does not give: one of them would be a guess.
    fn most(
        &self,
        scope: &Value,
        on_wrong: OnWrongType,
        budget: &Budget,
    ) -> Result<Option<f64>, TemplateError> {
        if matches!(self.per, Per::Free | Per::Plan) {
            return Ok(Some(1.0));
        }
        let Some(most) = &self.most else {
            let counts_many = matches!(self.per, Per::Row | Per::Unit);
            return Ok((!counts_many).then_some(1.0));
        };
        let most = ask(most, scope, on_wrong, budget)?;
        let most = most.as_ref().and_then(number_of);
        Ok(most.map(|most| most.max(0.0)))
    }

    /// What the run did cost: what the service says, else what the price says about such an answer.
    fn after(
        &self,
        ran: &Ran<'_>,
        (scope, rates): (&Value, &Rates),
        budget: &Budget,
    ) -> Result<Cost, TemplateError> {
        if let Some(told) = self.told(ran, budget)? {
            return Ok(self.cost(told, rates));
        }
        let counted = match self.per {
            _ if ran.was_refused => 0.0,
            Per::Hit | Per::Row if !ran.has_result => 0.0,
            Per::Row => ran.rows.map_or(1.0, as_number),
            Per::Unit => match self.most(scope, OnWrongType::Skip, budget)? {
                Some(most) => most,
                None => return Ok(Cost::unknown()),
            },
            _ => 1.0,
        };
        Ok(self.cost(self.amount * counted, rates))
    }

    fn told(&self, ran: &Ran<'_>, budget: &Budget) -> Result<Option<f64>, TemplateError> {
        if let Some(actual) = &self.actual {
            let actual = ask(actual, ran.data, OnWrongType::Skip, budget)?;
            if let Some(actual) = actual.as_ref().and_then(number_of) {
                return Ok(Some(actual.max(0.0)));
            }
        }
        let header = self.actual_header.as_deref().and_then(ran.header);
        let told = header.and_then(|text| number_of(&Value::String(text)));
        Ok(told.map(|told| told.max(0.0)))
    }

    /// So much of what the service takes, in its currency and in US dollars at the rate of the day.
    fn cost(&self, amount: f64, rates: &Rates) -> Cost {
        let money = self.money.map(|money| Money {
            amount: money.amount * amount,
            currency: money.currency,
        });
        match self.per {
            Per::Free | Per::Plan => Cost::free(),
            Per::Contract => Cost::unknown(),
            Per::Call | Per::Hit | Per::Row | Per::Unit => Cost {
                usd: money.and_then(|money| rates.in_usd(money)),
                amounts: vec![Amount {
                    amount,
                    unit: self.unit.clone(),
                }],
                own: money
                    .filter(|money| money.currency != Currency::Usd)
                    .into_iter()
                    .collect(),
            },
        }
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "an answer never holds so many rows"
)]
const fn as_number(count: usize) -> f64 {
    count as f64
}

/// The most that all prices of a tool can cost together. It is unknown when one of them does not say how much it is.
pub(crate) fn before(
    prices: &[PreparedPrice],
    (scope, rates): (&Value, &Rates),
    on_wrong: OnWrongType,
) -> Result<Cost, TemplateError> {
    let budget = Budget::default();
    let mut all = Cost::free();
    for price in prices {
        let most = price.most(scope, on_wrong, &budget)?;
        let cost = most.map(|most| price.cost(price.amount * most, rates));
        all.add(cost.unwrap_or_else(Cost::unknown));
    }
    Ok(all)
}

/// What all prices of a tool did cost together.
pub(crate) fn after(
    prices: &[PreparedPrice],
    ran: &Ran<'_>,
    asked: (&Value, &Rates),
) -> Result<Cost, TemplateError> {
    let budget = Budget::default();
    let mut all = Cost::free();
    for price in prices {
        all.add(price.after(ran, asked, &budget)?);
    }
    Ok(all)
}
