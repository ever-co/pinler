// SPDX-License-Identifier: Apache-2.0
//! The calls to Umami, in the form its public documentation gives, and what its answers mean.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::outbound::{CallOptions, HttpAnswer, HttpRequest, Method};
use ever_pinler_site_source_api::{Day, account_refused};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use url::Url;

use crate::{ADDRESS_FIELD, CLOUD_HOST, KEY_FIELD};

/// The longest wait for one answer.
const ANSWER_MS: u64 = 60_000;
/// The largest answer that is read.
const LARGEST_ANSWER: u64 = 32 * 1024 * 1024;
/// How much of a refusal goes into the log.
const LOGGED: usize = 300;
/// The wait after a busy answer that does not say how long: the cloud counts its calls over 15 seconds.
const BUSY_WAIT_SECONDS: u64 = 15;
/// Websites per page of the list of websites.
pub(crate) const WEBSITES_PAGE: usize = 100;
/// The address of the cloud's API, used when the account names none.
const CLOUD_BASE: &str = "https://api.umami.is/v1";
/// The milliseconds of a day.
const DAY_MS: i64 = 86_400_000;

/// The sentence of a key Umami refused.
pub const KEY_REFUSED: &str =
    "Umami refused the saved API key. Save a new key to read the visits again.";
/// The sentence of an account Umami holds back until its owner finishes setting it up.
pub const SETUP_REFUSED: &str = "Umami will not let the saved API key read the visits until its account is set up. Sign in to Umami, then save the key again.";
/// The sentence of a website the key may no longer read.
pub const SITE_GONE: &str = "Umami no longer lets the saved API key read this site. Connect another site or give the key access again.";
/// The sentence of an address that is no web address.
pub const BAD_ADDRESS: &str = "The address of Umami must start with https:// or http://.";

/// The code of a refusal Umami gives both for a key it does not know and for a website the key may not read.
pub(crate) const NOT_LET_IN: &str = "not_let_in";

/// What one call of the ranked figures asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ranked {
    /// The pages the visits started on.
    Entry,
    /// The domains that referred the visits.
    Referrer,
}

impl Ranked {
    fn name(self) -> &'static str {
        match self {
            Self::Entry => "entry",
            Self::Referrer => "referrer",
        }
    }
}

/// Where the account's Umami answers, and its key.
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

/// The address of Umami's API with whether it is an instance of the customer's own, when it is a web address. An own
/// instance answers under `/api`; the cloud under `/v1`, with a region after it when the customer names one.
fn address_of(address: &str) -> Option<(String, bool)> {
    let parsed = Url::parse(address).ok()?;
    let host = parsed.host_str()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    let written = parsed.as_str().trim_end_matches('/');
    if host == CLOUD_HOST {
        let base = if parsed.path().len() > 1 {
            written.to_owned()
        } else {
            CLOUD_BASE.to_owned()
        };
        return Some((base, false));
    }
    let base = if written.ends_with("/api") {
        written.to_owned()
    } else {
        format!("{written}/api")
    };
    Some((base, true))
}

/// The first and the last millisecond of a day in UTC.
pub(crate) fn span_of(day: Day) -> (i64, i64) {
    let start = day.0.midnight().assume_utc().unix_timestamp() * 1_000;
    (start, start + DAY_MS - 1)
}

impl Account {
    /// The account of the handle, or why it cannot be used.
    pub(crate) fn of(host: &HostHandle) -> Answer<Self> {
        let Some(key) = filled(host, KEY_FIELD) else {
            return Err(CallError::halt("no_key", "the account has no API key"));
        };
        let (base, own) = match filled(host, ADDRESS_FIELD) {
            None => (CLOUD_BASE.to_owned(), false),
            Some(address) => address_of(address).ok_or_else(|| {
                CallError::halt("invalid_address", "the address is no web address")
                    .person(BAD_ADDRESS)
            })?,
        };
        Ok(Self {
            base,
            key: key.to_owned(),
            own,
        })
    }

    fn address(&self, path: &str) -> Answer<Url> {
        let text = format!("{}{path}", self.base);
        Url::parse(&text).map_err(|error| {
            CallError::halt("invalid_address", error.to_string()).person(BAD_ADDRESS)
        })
    }

    fn request(&self, address: Url) -> HttpRequest {
        let options = CallOptions {
            timeout_ms: ANSWER_MS,
            max_bytes: LARGEST_ANSWER,
            private_network: self.own,
            ..CallOptions::default()
        };
        HttpRequest::new(Method::Get, address)
            .header("authorization", format!("Bearer {}", self.key))
            .header("accept", "application/json")
            .options(options)
    }

    /// The request for one page of the websites the key reads, its own and those of its teams.
    pub(crate) fn websites(&self, page: u32) -> Answer<HttpRequest> {
        let mut address = self.address("/websites")?;
        address
            .query_pairs_mut()
            .append_pair("page", &page.to_string())
            .append_pair("pageSize", &WEBSITES_PAGE.to_string())
            .append_pair("includeTeams", "true");
        Ok(self.request(address))
    }

    /// The request of the ranked figures of a website on one day in UTC, of the visits from one referring domain only
    /// when one is named.
    pub(crate) fn ranked(
        &self,
        website: &str,
        kind: Ranked,
        day: Day,
        limit: usize,
        referrer: Option<&str>,
    ) -> Answer<HttpRequest> {
        let (start, end) = span_of(day);
        let mut address = self.address(&format!("/websites/{website}/metrics/expanded"))?;
        {
            let mut query = address.query_pairs_mut();
            query
                .append_pair("type", kind.name())
                .append_pair("startAt", &start.to_string())
                .append_pair("endAt", &end.to_string())
                .append_pair("timezone", "UTC")
                .append_pair("limit", &limit.to_string());
            if let Some(domain) = referrer {
                // Without its operator a value such as `c.example.com` would be read as "contains example.com".
                query.append_pair("referrer", &format!("eq.{domain}"));
            }
        }
        Ok(self.request(address))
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

/// A refusal: a key or a website Umami does not let in, an account it holds back, a busy service, or a question it
/// will not answer.
fn refused(answer: &HttpAnswer) -> CallError {
    let said: String = answer.text().chars().take(LOGGED).collect();
    let log = format!("Umami answered {}: {said}", answer.status);
    match answer.status {
        401 => CallError::permanent(NOT_LET_IN, log),
        403 => account_refused(SETUP_REFUSED),
        404 => CallError::permanent("unknown_property", log).person(SITE_GONE),
        408 | 425 | 429 | 500..=599 => {
            let wait = answer
                .header("retry-after")
                .and_then(|value| value.trim().parse().ok());
            CallError::retry("source_busy", log).wait(wait.unwrap_or(BUSY_WAIT_SECONDS))
        }
        _ => CallError::permanent("question_refused", log),
    }
}

/// An answer read as `T`.
pub(crate) fn read<T: DeserializeOwned>(body: &[u8]) -> Answer<T> {
    serde_json::from_slice(body).map_err(|error| {
        let log = format!("an answer of Umami that cannot be read: {error}");
        CallError::permanent("unreadable_answer", log)
    })
}

/// A page of the list of websites.
#[derive(Debug, Deserialize)]
pub(crate) struct WebsitesPage {
    pub(crate) data: Vec<Website>,
    #[serde(default)]
    pub(crate) count: Option<u64>,
}

/// A website of the list.
#[derive(Debug, Deserialize)]
pub(crate) struct Website {
    pub(crate) id: String,
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) domain: Option<String>,
}

/// A row of the ranked figures: the page or the domain, and its visits.
#[derive(Debug, Deserialize)]
pub(crate) struct RankedRow {
    #[serde(default)]
    pub(crate) name: Option<String>,
    #[serde(default)]
    pub(crate) visits: Value,
}

impl RankedRow {
    /// The visits, written as a number or as the digits of one.
    pub(crate) fn visits(&self) -> Option<u64> {
        match &self.visits {
            Value::Number(number) => number.as_u64(),
            Value::String(digits) => digits.trim().parse().ok(),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_the_cloud_or_an_own_instance() {
        let cloud = address_of("https://api.umami.is/");
        assert_eq!(cloud, Some((CLOUD_BASE.to_owned(), false)));
        let region = address_of("https://api.umami.is/v1/eu/");
        assert_eq!(
            region,
            Some(("https://api.umami.is/v1/eu".to_owned(), false))
        );
        let own = address_of("http://10.0.0.7:3000/");
        assert_eq!(own, Some(("http://10.0.0.7:3000/api".to_owned(), true)));
        let written = address_of("https://umami.example.com/api/");
        assert_eq!(
            written,
            Some(("https://umami.example.com/api".to_owned(), true))
        );
        assert_eq!(address_of("umami.example.com"), None);
        assert_eq!(address_of("ftp://umami.example.com"), None);
    }

    #[test]
    fn a_day_runs_from_its_first_to_its_last_millisecond_in_utc() {
        let day = Day::parse("2026-02-20").expect("a day");
        assert_eq!(span_of(day), (1_771_545_600_000, 1_771_631_999_999));
    }

    #[test]
    fn visits_are_read_as_numbers_or_as_digits() {
        let rows: Vec<RankedRow> = serde_json::from_str(
            r#"[{"name":"/","visits":4},{"name":"/a","visits":"12"},{"name":"/b"}]"#,
        )
        .expect("rows");
        let visits: Vec<Option<u64>> = rows.iter().map(RankedRow::visits).collect();
        assert_eq!(visits, [Some(4), Some(12), None]);
    }
}
