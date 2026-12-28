// SPDX-License-Identifier: Apache-2.0
//! The rates of the day: what a euro and a pound are worth in US dollars. A task reads the reference rates in euros that
//! the European Central Bank publishes each working day, and keeps them for the whole installation. Prices in those
//! currencies are compared and added up in dollars at these rates; a currency without a rate of the last week has no
//! price in dollars, never a price of nothing.

pub(crate) mod table;

use std::collections::BTreeMap;
use std::time::Duration as Every;

use ever_pinler_catalog_api::{Currency, Day, Rates};
use ever_pinler_core::async_trait;
use ever_pinler_core::env::EnvVar;
use ever_pinler_core::name::TaskName;
use ever_pinler_db::DbErr;
use ever_pinler_jobs::{IntervalTask, JobError, TaskHandler};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::outbound::{CallOptions, HttpRequest, Method};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::OnConflict;
use time::{Date, Duration};
use url::Url;

use table::{ActiveModel, Column, Entity};

/// The setting that names where the rates are read.
const PLACE: &str = "PINLER_TOOLBOX_RATES";
/// The reference rates of the last working day, in euros.
const DAILY: &str = "https://www.ecb.europa.eu/stats/eurofxref/eurofxref-daily.xml";
/// The oldest rates that still count.
const OLDEST: Duration = Duration::days(7);
/// The most a file of rates may hold.
const LARGEST: u64 = 256 * 1024;

pub(crate) fn setting() -> EnvVar {
    EnvVar::optional(
        PLACE,
        "Where the toolbox reads the reference rates of the euro each day, to compare prices in euros and pounds in US dollars. The rates of the European Central Bank when it is not set; `off` reads none, and such prices then have no amount in dollars.",
    )
}

/// The task of the module that reads the rates.
pub(crate) fn task() -> IntervalTask<ModuleContext> {
    let name = TaskName::from_static("read-rates");
    IntervalTask::new(name, Every::from_hours(6), ReadRates)
}

struct ReadRates;

#[async_trait]
impl TaskHandler<ModuleContext> for ReadRates {
    async fn run(&self, cx: &ModuleContext) -> Result<(), JobError> {
        let place = cx.env().get(PLACE).unwrap_or(DAILY);
        if place == "off" {
            return Ok(());
        }
        let Ok(address) = Url::parse(place) else {
            tracing::warn!(place, "the place of the rates is no address");
            return Ok(());
        };
        let request = HttpRequest::new(Method::Get, address).options(CallOptions {
            timeout_ms: 20_000,
            max_bytes: LARGEST,
            ..CallOptions::default()
        });
        let read = match cx.outbound().send(request).await {
            Ok(answer) if answer.status == 200 => read_reference(&answer.text()),
            Ok(answer) => {
                tracing::warn!(status = answer.status, "the rates were not read");
                None
            }
            Err(error) => {
                tracing::warn!(%error, "the rates were not read");
                None
            }
        };
        let Some((day, usd)) = read else {
            return Ok(());
        };
        Ok(keep(cx, day, &usd).await?)
    }
}

/// Keeps the rates of a day in place of those before.
pub(crate) async fn keep(
    cx: &ModuleContext,
    day: Date,
    usd: &BTreeMap<Currency, f64>,
) -> Result<(), DbErr> {
    let txn = cx.db().plain_txn().await?;
    for (currency, rate) in usd {
        let row = ActiveModel {
            currency: Set(currency.code().to_owned()),
            usd: Set(*rate),
            day: Set(day),
            read_at: Set(cx.now()),
        };
        let replace = OnConflict::column(Column::Currency)
            .update_columns([Column::Usd, Column::Day, Column::ReadAt])
            .to_owned();
        Entity::insert(row)
            .on_conflict(replace)
            .exec(txn.conn())
            .await?;
    }
    txn.commit().await
}

/// The rates of the last week, or none when they cannot be read.
pub(crate) async fn today(cx: &ModuleContext) -> Rates {
    let since = cx.now().date() - OLDEST;
    let read = async {
        let txn = cx.db().plain_txn().await?;
        let rows = Entity::find()
            .filter(Column::Day.gte(since))
            .all(txn.conn())
            .await?;
        txn.commit().await?;
        Ok::<_, DbErr>(rows)
    };
    let rows = match read.await {
        Ok(rows) => rows,
        Err(error) => {
            tracing::warn!(%error, "the rates of the day were not read");
            return Rates::default();
        }
    };
    let mut rates = Rates::default();
    for row in rows {
        if let Some(currency) = Currency::of_code(&row.currency) {
            rates.usd.insert(currency, row.usd);
            rates.day = rates.day.max(Some(Day(row.day)));
        }
    }
    rates
}

/// The day and the US dollars for one unit of each currency, from a file of reference rates in euros, where
/// `<Cube time='2026-12-18'>` names the day and `<Cube currency='USD' rate='1.0436'/>` says what one euro buys.
fn read_reference(text: &str) -> Option<(Date, BTreeMap<Currency, f64>)> {
    let Day(day) = Day::try_from(attribute(text, "time")?).ok()?;
    let mut per_euro: BTreeMap<String, f64> = BTreeMap::new();
    let mut rest = text;
    while let Some(at) = rest.find("currency=") {
        rest = &rest[at..];
        let currency = attribute(rest, "currency")?;
        let rate = attribute(rest, "rate").and_then(|rate| rate.parse::<f64>().ok());
        if let Some(rate) = rate.filter(|rate| *rate > 0.0) {
            per_euro.insert(currency, rate);
        }
        rest = &rest["currency=".len()..];
    }
    let dollars = *per_euro.get("USD")?;
    let mut usd = BTreeMap::from([(Currency::Eur, dollars)]);
    if let Some(pounds) = per_euro.get("GBP") {
        usd.insert(Currency::Gbp, dollars / pounds);
    }
    Some((day, usd))
}

/// The value of the first attribute of this name, in single or double quotes.
fn attribute(text: &str, name: &str) -> Option<String> {
    let start = text.find(&format!("{name}="))? + name.len() + 1;
    let quote = text[start..]
        .chars()
        .next()
        .filter(|quote| matches!(quote, '\'' | '"'))?;
    let value = &text[start + 1..];
    let end = value.find(quote)?;
    Some(value[..end].to_owned())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ever_pinler_catalog_api::Money;
    use ever_pinler_db::testing::TestDatabase;
    use ever_pinler_module_api::Module as _;
    use ever_pinler_module_api::testing::TestHost;
    use ever_pinler_plugin_api::outbound::{
        BodyReader, HttpRequest, HttpStream, Outbound, OutboundError,
    };
    use time::macros::date;

    use super::*;
    use crate::ToolboxModule;

    /// The reference rates of a made-up day close to the clock of the tests.
    const FILE: &str = "<gesmes:Envelope><Cube><Cube time='2026-02-27'>\
        <Cube currency='USD' rate='1.2500'/><Cube currency='JPY' rate='160.1'/>\
        <Cube currency=\"GBP\" rate=\"0.8000\"/></Cube></Cube></gesmes:Envelope>";

    /// Answers every call with the file of rates.
    struct Reference;

    struct Once(Option<Vec<u8>>);

    #[async_trait]
    impl BodyReader for Once {
        async fn next(&mut self) -> Result<Option<Vec<u8>>, OutboundError> {
            Ok(self.0.take())
        }
    }

    #[async_trait]
    impl Outbound for Reference {
        async fn open(&self, request: HttpRequest) -> Result<HttpStream, OutboundError> {
            Ok(HttpStream {
                status: 200,
                url: request.url,
                headers: Vec::new(),
                body: Box::new(Once(Some(FILE.as_bytes().to_vec()))),
            })
        }

        async fn text_records(&self, _: &str) -> Result<Vec<String>, OutboundError> {
            Ok(Vec::new())
        }
    }

    #[test]
    fn the_reference_rates_give_dollars_for_a_euro_and_a_pound() {
        let (day, usd) = read_reference(FILE).expect("rates");
        assert_eq!(day, date!(2026 - 02 - 27));
        assert_eq!(usd.get(&Currency::Eur), Some(&1.25));
        assert_eq!(usd.get(&Currency::Gbp), Some(&1.5625));
        let without_dollar = "<Cube time='2026-02-27'><Cube currency='GBP' rate='0.8'/></Cube>";
        assert_eq!(read_reference(without_dollar), None, "no dollar, no rates");
        assert_eq!(
            read_reference("<Cube currency='USD' rate='1.25'/>"),
            None,
            "no day"
        );
    }

    #[tokio::test]
    async fn the_task_keeps_the_rates_and_old_rates_count_for_nothing() {
        let database = TestDatabase::migrated(ToolboxModule.migrations()).await;
        let host = TestHost::new(database.app().await).outbound(Arc::new(Reference));
        let cx = host.context(&ToolboxModule);
        assert_eq!(
            today(&cx).await,
            Rates::default(),
            "no rates before the task"
        );
        let old = BTreeMap::from([(Currency::Eur, 1.1)]);
        keep(&cx, date!(2026 - 02 - 20), &old).await.expect("kept");
        assert_eq!(
            today(&cx).await,
            Rates::default(),
            "rates of more than a week ago"
        );
        task().handler.run(&cx).await.expect("read");
        let rates = today(&cx).await;
        assert_eq!(rates.day, Some(Day(date!(2026 - 02 - 27))));
        let euro = Money {
            amount: 2.0,
            currency: Currency::Eur,
        };
        assert_eq!(rates.in_usd(euro), Some(2.5));
        let pound = Money {
            amount: 2.0,
            currency: Currency::Gbp,
        };
        assert_eq!(rates.in_usd(pound), Some(3.125));
    }
}
