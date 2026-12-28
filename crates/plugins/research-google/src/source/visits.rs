// SPDX-License-Identifier: Apache-2.0
//! The days of Google Analytics 4: the visits by landing page, channel and source.
//!
//! Only the visits of the hosts of one site are read, so a copy of the site for tests or a page of a translator does not
//! count. The host is a filter and no part of a row: a visit that saw two hosts would count for both.

use ever_pinler_core::contract::Answer;
use ever_pinler_host_rules::{bare_host, belongs_to_site};
use ever_pinler_plugin_api::outbound::{HttpRequest, Method};
use ever_pinler_site_source_api::{
    DataKind, Measure, Money, SourceDescription, VisitDayAsk, VisitDayPage, VisitRow,
    check_visit_row, site_not_supported,
};
use ever_pinler_supplier_evidence::TIMEOUT_MS;
use ever_pinler_supplier_evidence::values::{object, rows, text};
use serde_json::{Value, json};

use super::words::About;
use super::{GoogleSource, KEEPS_DAYS, is_over, start_of, token_of};
use crate::property::AnalyticsProperty;
use crate::remarks::Remarks;
use crate::traffic;
use crate::wire::Row;

/// The rows of one page.
pub const VISITS_PER_PAGE: u64 = 10_000;
const CORRECTS_DAYS: u32 = 3;
const MEASURES: [Measure; 4] = [
    Measure::Sessions,
    Measure::Users,
    Measure::KeyEvents,
    Measure::Revenue,
];
const DIMENSIONS: [&str; 3] = ["landingPage", "sessionDefaultChannelGroup", "sessionSource"];
const REVENUE: &str = "totalRevenue";
const METRICS: [&str; 4] = ["sessions", "activeUsers", "keyEvents", REVENUE];
/// Millionths in one of a currency.
const MICROS: f64 = 1_000_000.0;

/// What Google Analytics gives.
pub(super) fn description() -> SourceDescription {
    SourceDescription {
        gives: vec![DataKind::Visits],
        engine: None,
        search_types: Vec::new(),
        keeps_days: KEEPS_DAYS,
        corrects_days: CORRECTS_DAYS,
        rows_per_day: None,
        inspections_per_day: None,
        inspections_per_minute: None,
        measures: MEASURES.to_vec(),
        source_hosts: true,
    }
}

fn named(names: &[&str]) -> Vec<Value> {
    names.iter().map(|name| json!({ "name": name })).collect()
}

/// The site whose visits are read: the one of the property, or a part of it that is asked for.
fn site_of(ask: &VisitDayAsk, host: String) -> Answer<String> {
    let Some(site) = ask.site.as_deref().map(bare_host) else {
        return Ok(host);
    };
    if belongs_to_site(&site, &host) {
        return Ok(site);
    }
    Err(site_not_supported(&ask.property, &site))
}

fn body(ask: &VisitDayAsk, site: &str, start: u64) -> Value {
    let order = DIMENSIONS.map(|name| json!({ "dimension": { "dimensionName": name } }));
    json!({
        "dateRanges": [{ "startDate": ask.day, "endDate": ask.day }],
        "dimensions": named(&DIMENSIONS),
        "dimensionFilter": traffic::of_site(site),
        "metrics": named(&METRICS),
        "limit": VISITS_PER_PAGE.to_string(),
        "offset": start.to_string(),
        "orderBys": order,
    })
}

/// Google writes every figure as a text.
fn figure(value: Option<&Value>) -> Option<f64> {
    let figure: f64 = text(value).parse().ok()?;
    let is_figure = figure.is_finite() && figure.abs() < 9e15;
    is_figure.then_some(figure)
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a count of a day is a whole number far below 2^53"
)]
fn count(value: Option<&Value>) -> Option<u64> {
    let count = figure(value).filter(|count| *count >= 0.0)?;
    Some(count.round() as u64)
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "an amount whose millionths pass 2^53 is left out"
)]
fn micros(value: Option<&Value>) -> Option<i64> {
    let micros = (figure(value)? * MICROS).round();
    (micros.abs() < 9e15).then_some(micros as i64)
}

/// What Google says of the source of a visit, or nothing where it has only a word in brackets, such as `(direct)`.
fn said(value: Option<&Value>) -> Option<&str> {
    let said = text(value).trim();
    let is_word = !said.is_empty() && !said.starts_with('(');
    is_word.then_some(said)
}

/// The currency of the amounts, unless the account may not see them.
fn currency(answer: &Row) -> Option<&str> {
    let metadata = object(answer.get("metadata"));
    let limits = object(metadata.get("schemaRestrictionResponse"));
    let mut hidden = rows(limits.get("activeMetricRestrictions"));
    let is_hidden = hidden.any(|one| text(one.get("metricName")) == REVENUE);
    let currency = text(metadata.get("currencyCode"));
    (!is_hidden && !currency.is_empty()).then_some(currency)
}

/// One row, or nothing for the visits without a page.
fn visit(row: &Row, currency: Option<&str>) -> Option<VisitRow> {
    let mut words = rows(row.get("dimensionValues")).map(|one| one.get("value"));
    let mut figures = rows(row.get("metricValues")).map(|one| one.get("value"));
    let page = text(words.next().flatten()).to_owned();
    let channel = said(words.next().flatten()).map(str::to_owned);
    let source = said(words.next().flatten()).map(str::to_lowercase);
    let sessions = count(figures.next().flatten());
    let users = count(figures.next().flatten());
    let key_events = count(figures.next().flatten());
    let earned = micros(figures.next().flatten());
    let revenue = earned.zip(currency).map(|(micros, currency)| Money {
        micros,
        currency: currency.to_owned(),
    });
    let row = VisitRow {
        page,
        channel,
        source,
        sessions,
        users,
        key_events,
        revenue,
    };
    check_visit_row(&row, &MEASURES, true)
        .is_none()
        .then_some(row)
}

impl GoogleSource {
    /// A page of the visits of a day.
    pub(super) async fn visits(&self, ask: &VisitDayAsk) -> Answer<VisitDayPage> {
        let start = start_of(ask.page_token.as_deref())?;
        let (number, host) = AnalyticsProperty::chosen(&ask.property)?;
        let site = site_of(ask, host)?;
        let url = traffic::address(&number)?;
        let request = HttpRequest::new(Method::Post, url).json(&body(ask, &site, start));
        let answer = self.session.ask(request, TIMEOUT_MS).await;
        let about = About::Property(&ask.property);
        let answer = answer.map_err(|no| no.into_call(self.google(), about))?;
        let given = rows(answer.get("rows")).count() as u64;
        let end = start + given;
        let is_last = given < VISITS_PER_PAGE || traffic::is_all(&answer, end);
        let currency = currency(&answer);
        Ok(VisitDayPage {
            rows: rows(answer.get("rows"))
                .filter_map(|row| visit(row, currency))
                .collect(),
            next: (!is_last).then(|| token_of(end)),
            cut: !Remarks::of(&answer).is_whole(),
            settled: is_over(ask.day, self.session.today(), CORRECTS_DAYS),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(value: &Value) -> Row {
        value.as_object().expect("an object").clone()
    }

    fn written(words: [&str; 3], figures: [&str; 4]) -> Row {
        let values = |of: &[&str]| {
            let of = of.iter().map(|value| json!({ "value": value }));
            of.collect::<Vec<_>>()
        };
        row(&json!({ "dimensionValues": values(&words), "metricValues": values(&figures) }))
    }

    #[test]
    fn a_visit_says_where_it_came_from_and_what_it_earned() {
        let words = ["/prices", "Referral", "News.Example.org"];
        let read = visit(&written(words, ["12", "9", "2", "10.55"]), Some("EUR"));
        let read = read.expect("a visit");
        assert_eq!(read.source.as_deref(), Some("news.example.org"));
        let counts = (read.sessions, read.users, read.key_events);
        assert_eq!(counts, (Some(12), Some(9), Some(2)));
        let earned = Money {
            micros: 10_550_000,
            currency: "EUR".to_owned(),
        };
        assert_eq!(read.revenue, Some(earned));
        let direct = ["/", "Direct", "(direct)"];
        let read = visit(&written(direct, ["1", "1", "0", "0"]), None).expect("a visit");
        assert_eq!((read.source, read.revenue), (None, None));
        assert_eq!(read.channel.as_deref(), Some("Direct"));
    }

    #[test]
    fn visits_without_a_page_are_left_out() {
        for page in ["(not set)", "(other)", ""] {
            let none = written([page, "Direct", "(direct)"], ["1", "1", "0", "0"]);
            assert_eq!(visit(&none, None), None, "{page:?}");
        }
    }

    #[test]
    fn amounts_the_account_may_not_see_have_no_currency() {
        let seen = json!({ "metadata": { "currencyCode": "USD" } });
        assert_eq!(currency(&row(&seen)), Some("USD"));
        let restrictions = json!([{ "metricName": "totalRevenue" }]);
        let hidden = json!({ "metadata": {
            "currencyCode": "USD",
            "schemaRestrictionResponse": { "activeMetricRestrictions": restrictions },
        } });
        assert_eq!(currency(&row(&hidden)), None);
        assert_eq!(currency(&row(&json!({}))), None);
    }
}
