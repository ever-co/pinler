// SPDX-License-Identifier: Apache-2.0
//! The calls to Bing Webmaster Tools, in the JSON form its public reference gives, and what its answers mean.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::outbound::{CallOptions, HttpAnswer, HttpRequest, Method};
use ever_pinler_site_source_api::{Day, account_refused};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use time::{Duration, OffsetDateTime};
use url::Url;

use crate::{KEY_FIELD, TOP_FIELD};

/// Where the JSON form of the API answers.
const BASE: &str = "https://ssl.bing.com/webmaster/api.svc/json";
/// The longest wait for one answer.
const ANSWER_MS: u64 = 60_000;
/// The largest answer that is read.
const LARGEST_ANSWER: u64 = 32 * 1024 * 1024;
/// How much of a refusal goes into the log.
const LOGGED: usize = 300;
/// The wait after a busy answer that does not say how long. The reference names the limits but not their sizes.
const BUSY_WAIT_SECONDS: u64 = 60;
/// The top queries of a day that get rows, unless the account asks for another number.
pub const TOP_QUERIES: u32 = 200;
/// The most top queries an account may ask for.
pub const MOST_TOP_QUERIES: u32 = 2_000;

/// The sentence of a key Bing refused.
pub const KEY_REFUSED: &str = "Bing Webmaster Tools refused the saved API key. Save a new key to read the search figures again.";
/// The sentence of a site the key may no longer read.
pub const SITE_GONE: &str = "Bing Webmaster Tools no longer lets the saved API key read this site. Connect another site or verify it again in Bing Webmaster Tools.";
/// The sentence of a number of top queries out of range.
pub const BAD_TOP: &str = "The number of top queries must be a whole number from 1 to 2,000.";

/// The code of a site the key may not read, which the list of sites turns into a refused key.
pub(crate) const SITE_REFUSED: &str = "unknown_property";

/// The codes of the reference's `ApiErrorCode` that this source tells apart.
mod code {
    pub(super) const INTERNAL_ERROR: u64 = 1;
    pub(super) const UNKNOWN_ERROR: u64 = 2;
    pub(super) const INVALID_API_KEY: u64 = 3;
    pub(super) const THROTTLE_USER: u64 = 4;
    pub(super) const THROTTLE_HOST: u64 = 5;
    pub(super) const USER_BLOCKED: u64 = 6;
    pub(super) const INVALID_URL: u64 = 7;
    pub(super) const USER_NOT_FOUND: u64 = 10;
    pub(super) const NOT_FOUND: u64 = 11;
    pub(super) const NOT_ALLOWED: u64 = 13;
    pub(super) const NOT_AUTHORIZED: u64 = 14;
}

/// The key of the account and how many top queries of a day get rows.
pub(crate) struct Account {
    key: String,
    pub(crate) top: u32,
}

/// A value of the account, trimmed, when it has one.
fn filled<'a>(host: &'a HostHandle, field: &str) -> Option<&'a str> {
    let value = host.secret(field).ok()?.reveal().trim();
    (!value.is_empty()).then_some(value)
}

/// The number of top queries an account wrote, when it is one in range.
fn top_of(written: &str) -> Option<u32> {
    let top: u32 = written.replace(',', "").parse().ok()?;
    (1..=MOST_TOP_QUERIES).contains(&top).then_some(top)
}

impl Account {
    /// The account of the handle, or why it cannot be used.
    pub(crate) fn of(host: &HostHandle) -> Answer<Self> {
        let Some(key) = filled(host, KEY_FIELD) else {
            return Err(CallError::halt("no_key", "the account has no API key"));
        };
        let top = match filled(host, TOP_FIELD) {
            None => TOP_QUERIES,
            Some(written) => top_of(written).ok_or_else(|| {
                CallError::halt("invalid_top", "the number of top queries is out of range")
                    .person(BAD_TOP)
            })?,
        };
        Ok(Self {
            key: key.to_owned(),
            top,
        })
    }

    /// The request of one method with its parameters. The key goes in the address, as the reference asks.
    fn request(&self, method: &str, pairs: &[(&str, &str)]) -> Answer<HttpRequest> {
        let mut address = Url::parse(&format!("{BASE}/{method}"))
            .map_err(|error| CallError::permanent("invalid_address", error.to_string()))?;
        {
            let mut query = address.query_pairs_mut();
            for (name, value) in pairs {
                query.append_pair(name, value);
            }
            query.append_pair("apikey", &self.key);
        }
        let options = CallOptions {
            timeout_ms: ANSWER_MS,
            max_bytes: LARGEST_ANSWER,
            ..CallOptions::default()
        };
        Ok(HttpRequest::new(Method::Get, address)
            .header("accept", "application/json")
            .options(options))
    }

    /// The sites of the key.
    pub(crate) fn sites(&self) -> Answer<HttpRequest> {
        self.request("GetUserSites", &[])
    }

    /// The figures of the top queries of a site, per query and day.
    pub(crate) fn queries(&self, site: &str) -> Answer<HttpRequest> {
        self.request("GetQueryStats", &[("siteUrl", site)])
    }

    /// The figures of the pages one query showed, per page and day. The reference writes the query as a JSON text.
    pub(crate) fn pages_of(&self, site: &str, query: &str) -> Answer<HttpRequest> {
        let quoted = Value::String(query.to_owned()).to_string();
        self.request(
            "GetQueryPageStats",
            &[("siteUrl", site), ("query", &quoted)],
        )
    }

    /// The clicks and impressions of a site per day, of every query.
    pub(crate) fn traffic(&self, site: &str) -> Answer<HttpRequest> {
        self.request("GetRankAndTrafficStats", &[("siteUrl", site)])
    }
}

/// Sends a request and gives back the body of its answer, or what a refusal means for the caller.
pub(crate) async fn send(host: &HostHandle, request: HttpRequest) -> Answer<Vec<u8>> {
    let http = host.http()?;
    let answer = http.send(request).await.map_err(CallError::from)?;
    if answer.is_success() {
        return Ok(answer.body.0);
    }
    Err(refused(&answer))
}

/// The `ErrorCode` of a refusal, where its body names one.
fn error_code(answer: &HttpAnswer) -> Option<u64> {
    let body: Value = serde_json::from_slice(&answer.body.0).ok()?;
    let named = |value: &Value| value.get("ErrorCode").and_then(Value::as_u64);
    named(&body).or_else(|| body.get("d").and_then(named))
}

/// A busy service, asked again after the wait it gives.
fn busy(answer: &HttpAnswer, log: String) -> CallError {
    let wait = answer
        .header("retry-after")
        .and_then(|value| value.trim().parse().ok());
    CallError::retry("source_busy", log).wait(wait.unwrap_or(BUSY_WAIT_SECONDS))
}

/// A refusal: by the code of the reference where the body names one, else by the status.
fn refused(answer: &HttpAnswer) -> CallError {
    let said: String = answer.text().chars().take(LOGGED).collect();
    let log = format!("Bing answered {}: {said}", answer.status);
    match error_code(answer) {
        Some(code::INVALID_API_KEY | code::USER_BLOCKED | code::USER_NOT_FOUND) => {
            account_refused(KEY_REFUSED)
        }
        Some(
            code::THROTTLE_USER | code::THROTTLE_HOST | code::INTERNAL_ERROR | code::UNKNOWN_ERROR,
        ) => busy(answer, log),
        Some(code::INVALID_URL | code::NOT_FOUND | code::NOT_ALLOWED | code::NOT_AUTHORIZED) => {
            CallError::permanent(SITE_REFUSED, log).person(SITE_GONE)
        }
        Some(_) => CallError::permanent("question_refused", log),
        None => match answer.status {
            401 | 403 => account_refused(KEY_REFUSED),
            408 | 425 | 429 | 500..=599 => busy(answer, log),
            _ => CallError::permanent("question_refused", log),
        },
    }
}

/// The list in the `d` of an answer.
#[derive(Debug, Deserialize)]
struct Wrapped<T> {
    #[serde(default = "Vec::new")]
    d: Vec<T>,
}

/// The list of an answer, read as `T`.
pub(crate) fn read<T: DeserializeOwned>(body: &[u8]) -> Answer<Vec<T>> {
    let wrapped: Wrapped<T> = serde_json::from_slice(body).map_err(|error| {
        let log = format!("an answer of Bing that cannot be read: {error}");
        CallError::permanent("unreadable_answer", log)
    })?;
    Ok(wrapped.d)
}

/// A site of the key.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct Site {
    #[serde(default)]
    pub(crate) url: String,
    #[serde(default)]
    pub(crate) is_verified: bool,
}

/// The figures of one query, or of one page of a query, on one day.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct QueryStats {
    /// The query; in the answer about the pages of one query, the page.
    #[serde(default)]
    pub(crate) query: String,
    #[serde(default)]
    pub(crate) date: String,
    #[serde(default)]
    pub(crate) clicks: u64,
    #[serde(default)]
    pub(crate) impressions: u64,
    #[serde(default)]
    pub(crate) avg_impression_position: f64,
    #[serde(default)]
    pub(crate) avg_click_position: f64,
}

impl QueryStats {
    /// The day of the figures.
    pub(crate) fn day(&self) -> Option<Day> {
        day_of(&self.date)
    }

    /// The average position of the impressions: the one Bing gives, or the one of the clicks when it gives none;
    /// nothing for a shown query without either.
    pub(crate) fn position(&self) -> Option<f64> {
        if self.impressions == 0 {
            return Some(0.0);
        }
        [self.avg_impression_position, self.avg_click_position]
            .into_iter()
            .find(|position| position.is_finite() && *position >= 1.0)
    }
}

/// The clicks and impressions of a site on one day.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct Traffic {
    #[serde(default)]
    pub(crate) date: String,
    #[serde(default)]
    pub(crate) clicks: u64,
    #[serde(default)]
    pub(crate) impressions: u64,
}

impl Traffic {
    /// The day of the figures.
    pub(crate) fn day(&self) -> Option<Day> {
        day_of(&self.date)
    }
}

/// The day of a date as the reference writes it, `/Date(1316156400000-0700)/`: the milliseconds since 1970 in UTC,
/// with the offset of the day Bing counts in.
pub(crate) fn day_of(written: &str) -> Option<Day> {
    let inner = written.strip_prefix("/Date(")?.strip_suffix(")/")?;
    let signs = inner.char_indices().skip(1);
    let split = signs
        .filter(|(_, sign)| matches!(sign, '+' | '-'))
        .map(|(at, _)| at)
        .next()
        .unwrap_or(inner.len());
    let (millis, offset) = inner.split_at(split);
    let millis: i64 = millis.parse().ok()?;
    let minutes = offset_minutes(offset)?;
    let moment = OffsetDateTime::from_unix_timestamp(millis.div_euclid(1_000)).ok()?;
    let local = moment.checked_add(Duration::minutes(minutes))?;
    Some(Day(local.date()))
}

/// The minutes of an offset such as `-0700`; none written is UTC.
fn offset_minutes(offset: &str) -> Option<i64> {
    if offset.is_empty() {
        return Some(0);
    }
    let (sign, digits) = offset.split_at(1);
    let well_formed = digits.len() == 4 && digits.bytes().all(|digit| digit.is_ascii_digit());
    if !well_formed {
        return None;
    }
    let hours: i64 = digits[..2].parse().ok()?;
    let minutes: i64 = digits[2..].parse().ok()?;
    let total = hours * 60 + minutes;
    Some(if sign == "-" { -total } else { total })
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    #[test]
    fn a_date_of_the_reference_is_the_day_in_its_own_offset() {
        let day = |written| day_of(written).map(|day| day.0);
        assert_eq!(
            day("/Date(1316156400000-0700)/"),
            Some(date!(2011 - 09 - 16))
        );
        assert_eq!(day("/Date(1771545600000)/"), Some(date!(2026 - 02 - 20)));
        assert_eq!(
            day("/Date(1771542000000+0100)/"),
            Some(date!(2026 - 02 - 20))
        );
        assert_eq!(day("2026-02-20"), None);
        assert_eq!(day("/Date(17715-07)/"), None);
    }

    #[test]
    fn a_number_of_top_queries_is_whole_and_in_range() {
        assert_eq!(top_of("500"), Some(500));
        assert_eq!(top_of("2,000"), Some(2_000));
        assert_eq!(top_of("0"), None);
        assert_eq!(top_of("2001"), None);
        assert_eq!(top_of("many"), None);
    }

    #[test]
    fn a_position_is_the_impressions_or_else_the_clicks() {
        let stats = |impressions, shown, clicked| QueryStats {
            query: "q".to_owned(),
            date: String::new(),
            clicks: 0,
            impressions,
            avg_impression_position: shown,
            avg_click_position: clicked,
        };
        assert_eq!(stats(10, 3.0, 2.0).position(), Some(3.0));
        assert_eq!(stats(10, 0.0, 2.0).position(), Some(2.0));
        assert_eq!(stats(10, -1.0, 0.0).position(), None);
        assert_eq!(stats(0, 5.0, 0.0).position(), Some(0.0));
    }
}
