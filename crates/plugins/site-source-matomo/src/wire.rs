// SPDX-License-Identifier: Apache-2.0
//! The calls to Matomo's Reporting API, in the form its public documentation gives, and what its answers mean.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::outbound::{Bytes, CallOptions, HttpAnswer, HttpRequest, Method};
use ever_pinler_site_source_api::{Day, account_refused};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use url::Url;
use url::form_urlencoded::Serializer;

use crate::{ADDRESS_FIELD, KEY_FIELD};

/// The longest wait for one answer; the visits log of a busy day takes a while.
const ANSWER_MS: u64 = 120_000;
/// The largest answer that is read.
const LARGEST_ANSWER: u64 = 64 * 1024 * 1024;
/// How much of a refusal goes into the log.
const LOGGED: usize = 300;
/// The wait after a busy answer that does not say how long.
const BUSY_WAIT_SECONDS: u64 = 60;
/// The hosts of Matomo Cloud end with this; every other host is an instance of the customer's own.
const CLOUD_SUFFIX: &str = ".matomo.cloud";

/// The sentence of a token Matomo refused.
pub const KEY_REFUSED: &str =
    "Matomo refused the saved auth token. Save a new token to read the visits again.";
/// The sentence of a site the token may no longer view.
pub const SITE_GONE: &str = "Matomo no longer lets the saved auth token view this site. Connect another site or give the token view access again.";
/// The sentence of a site whose visits log is turned off.
pub const LOG_OFF: &str = "Matomo keeps no visits log for this site, so its visits cannot be read. Turn the visits log on in Matomo, then import again.";
/// The sentence of an address that is no web address.
pub const BAD_ADDRESS: &str = "The address of Matomo must start with https:// or http://.";

/// Where the account's Matomo answers, and its token.
pub(crate) struct Account {
    base: String,
    key: String,
    own: bool,
}

/// A value of the account, trimmed, when it has one.
fn filled<'a>(host: &'a HostHandle, field: &str) -> Option<&'a str> {
    let value = host.secret(field).ok()?.reveal().trim();
    (!value.is_empty()).then_some(value)
}

/// The address of Matomo without `index.php` and its last slash, with whether it is an instance of the customer's
/// own, when it is a web address.
fn address_of(address: &str) -> Option<(String, bool)> {
    let parsed = Url::parse(address).ok()?;
    let host = parsed.host_str()?.to_lowercase();
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    let written = parsed.as_str().trim_end_matches('/');
    let base = written.strip_suffix("/index.php").unwrap_or(written);
    let own = !host.ends_with(CLOUD_SUFFIX);
    Some((base.trim_end_matches('/').to_owned(), own))
}

impl Account {
    /// The account of the handle, or why it cannot be used.
    pub(crate) fn of(host: &HostHandle) -> Answer<Self> {
        let Some(key) = filled(host, KEY_FIELD) else {
            return Err(CallError::halt("no_key", "the account has no auth token"));
        };
        let Some(address) = filled(host, ADDRESS_FIELD) else {
            let log = "the account has no address of Matomo";
            return Err(CallError::halt("no_address", log).person(BAD_ADDRESS));
        };
        let (base, own) = address_of(address).ok_or_else(|| {
            CallError::halt("invalid_address", "the address is no web address").person(BAD_ADDRESS)
        })?;
        Ok(Self {
            base,
            key: key.to_owned(),
            own,
        })
    }

    /// A call of one method of the Reporting API, its token in the body.
    fn api(&self, method: &str, pairs: &[(&str, String)]) -> Answer<HttpRequest> {
        let text = format!("{}/index.php", self.base);
        let mut address = Url::parse(&text).map_err(|error| {
            CallError::halt("invalid_address", error.to_string()).person(BAD_ADDRESS)
        })?;
        {
            let mut query = address.query_pairs_mut();
            query
                .append_pair("module", "API")
                .append_pair("method", method)
                .append_pair("format", "JSON");
            for (name, value) in pairs {
                query.append_pair(name, value);
            }
        }
        let options = CallOptions {
            timeout_ms: ANSWER_MS,
            max_bytes: LARGEST_ANSWER,
            private_network: self.own,
            ..CallOptions::default()
        };
        let body = Serializer::new(String::new())
            .append_pair("token_auth", &self.key)
            .finish();
        let mut request = HttpRequest::new(Method::Post, address)
            .header("content-type", "application/x-www-form-urlencoded")
            .header("accept", "application/json")
            .options(options);
        request.body = Bytes(body.into_bytes());
        Ok(request)
    }

    /// The request for the sites the token may view.
    pub(crate) fn sites(&self) -> Answer<HttpRequest> {
        self.api("SitesManager.getSitesWithAtLeastViewAccess", &[])
    }

    /// The request for one site, for its currency.
    pub(crate) fn site(&self, site: &str) -> Answer<HttpRequest> {
        self.api("SitesManager.getSiteFromId", &[("idSite", site.to_owned())])
    }

    /// The request for one page of the visits of a site on one day, in the site's own time zone.
    pub(crate) fn visits(
        &self,
        site: &str,
        day: Day,
        offset: u64,
        limit: u64,
    ) -> Answer<HttpRequest> {
        let pairs = [
            ("idSite", site.to_owned()),
            ("period", "day".to_owned()),
            ("date", day.to_string()),
            ("filter_limit", limit.to_string()),
            ("filter_offset", offset.to_string()),
        ];
        self.api("Live.getLastVisitsDetails", &pairs)
    }
}

/// Sends a request and gives back its answer read as `T`, or what a refusal means for the caller. Matomo answers a
/// refusal of its own with `{"result": "error", "message": ...}` and a success status.
pub(crate) async fn ask<T: DeserializeOwned>(host: &HostHandle, request: HttpRequest) -> Answer<T> {
    let http = host.http()?;
    let answer = http.send(request).await.map_err(CallError::from)?;
    if !answer.is_success() {
        return Err(refused(&answer));
    }
    let value: Value =
        serde_json::from_slice(&answer.body.0).map_err(|error| unreadable(&error))?;
    if let Some(message) = error_of(&value) {
        return Err(refusal_of(message));
    }
    serde_json::from_value(value).map_err(|error| unreadable(&error))
}

fn unreadable(error: &serde_json::Error) -> CallError {
    let log = format!("an answer of Matomo that cannot be read: {error}");
    CallError::permanent("unreadable_answer", log)
}

/// The message of an answer that is a refusal.
fn error_of(value: &Value) -> Option<&str> {
    let refused = value.get("result").and_then(Value::as_str) == Some("error");
    let message = value
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or_default();
    refused.then_some(message)
}

/// What a refusal Matomo wrote means: a token it does not know, a site the token may not view, a visits log that is
/// off, or a question it will not answer.
pub(crate) fn refusal_of(message: &str) -> CallError {
    let said: String = message.chars().take(LOGGED).collect();
    let log = format!("Matomo refused: {said}");
    let lower = message.to_lowercase();
    if lower.contains("authenticate") || lower.contains("token") {
        return account_refused(KEY_REFUSED);
    }
    if lower.contains("visits log is deactivated") {
        return CallError::permanent("visits_log_off", log).person(LOG_OFF);
    }
    if lower.contains("requires") && lower.contains("access") {
        return CallError::permanent("unknown_property", log).person(SITE_GONE);
    }
    CallError::permanent("question_refused", log)
}

/// A refusal by its status: a token refused before Matomo read the question, a busy service, or a question it will
/// not answer.
fn refused(answer: &HttpAnswer) -> CallError {
    let said: String = answer.text().chars().take(LOGGED).collect();
    let log = format!("Matomo answered {}: {said}", answer.status);
    match answer.status {
        401 | 403 => account_refused(KEY_REFUSED),
        408 | 425 | 429 | 500..=599 => {
            let wait = answer
                .header("retry-after")
                .and_then(|value| value.trim().parse().ok());
            CallError::retry("source_busy", log).wait(wait.unwrap_or(BUSY_WAIT_SECONDS))
        }
        _ => CallError::permanent("question_refused", log),
    }
}

/// A whole number written as a number or as its digits.
pub(crate) fn whole(value: &Value) -> Option<u64> {
    match value {
        Value::Number(number) => number.as_u64(),
        Value::String(digits) => digits.trim().parse().ok(),
        _ => None,
    }
}

/// An amount in millionths, written as a number or as its digits, such as `12.5` or `"12.50"`.
pub(crate) fn micros(value: &Value) -> Option<i64> {
    let amount = match value {
        Value::Number(number) => number.as_f64(),
        Value::String(digits) => digits.trim().parse().ok(),
        _ => None,
    }?;
    let scaled = (amount * 1_000_000.0).round();
    if !scaled.is_finite() || scaled.abs() >= 9.0e15 {
        return None;
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a whole number well inside the range of i64, so nothing is lost"
    )]
    let whole = scaled as i64;
    Some(whole)
}

/// A site of the list.
#[derive(Debug, Deserialize)]
pub(crate) struct Site {
    pub(crate) idsite: Value,
    #[serde(default)]
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) main_url: Option<String>,
    #[serde(default)]
    pub(crate) currency: Option<String>,
}

/// A visit of the visits log, with what this source reads of it.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Visit {
    #[serde(default)]
    pub(crate) referrer_type: Option<String>,
    #[serde(default)]
    pub(crate) referrer_name: Option<String>,
    #[serde(default)]
    pub(crate) referrer_url: Option<String>,
    #[serde(default)]
    pub(crate) goal_conversions: Value,
    #[serde(default)]
    pub(crate) action_details: Vec<Action>,
}

/// A step of a visit: a page view, a goal, an order or another kind.
#[derive(Debug, Deserialize)]
pub(crate) struct Action {
    #[serde(default, rename = "type")]
    pub(crate) kind: String,
    #[serde(default)]
    pub(crate) url: Option<String>,
    #[serde(default)]
    pub(crate) revenue: Value,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_the_cloud_or_an_own_instance() {
        let cloud = address_of("https://example.matomo.cloud/");
        assert_eq!(
            cloud,
            Some(("https://example.matomo.cloud".to_owned(), false))
        );
        let own = address_of("http://10.0.0.7:8080/matomo/index.php");
        assert_eq!(own, Some(("http://10.0.0.7:8080/matomo".to_owned(), true)));
        assert_eq!(address_of("matomo.example.com"), None);
        assert_eq!(address_of("ftp://matomo.example.com"), None);
    }

    #[test]
    fn a_refusal_is_read_from_its_words() {
        let token = refusal_of(
            "Unable to authenticate with the provided token. It is either invalid or expired.",
        );
        assert_eq!(token.code, "account_refused");
        let site = refusal_of(
            "You can't access this resource as it requires 'view' access for the website id = 3.",
        );
        assert_eq!(site.person.as_deref(), Some(SITE_GONE));
        let off = refusal_of("Visits log is deactivated in website settings.");
        assert_eq!(off.person.as_deref(), Some(LOG_OFF));
        assert_eq!(refusal_of("Something else").code, "question_refused");
    }

    #[test]
    fn amounts_are_read_as_numbers_or_as_digits() {
        assert_eq!(micros(&Value::from(12.5)), Some(12_500_000));
        assert_eq!(micros(&Value::from("0.10")), Some(100_000));
        assert_eq!(micros(&Value::Null), None);
        assert_eq!(whole(&Value::from("3")), Some(3));
        assert_eq!(whole(&Value::from(2)), Some(2));
    }
}
