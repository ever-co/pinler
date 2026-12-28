// SPDX-License-Identifier: Apache-2.0
//! The calls to the GitHub API: the address, the headers, the limits of a read and of a write, and what a failed call
//! means. A read follows redirects for 15 seconds with the operator's read token, which only raises GitHub's limit; a
//! write refuses redirects for 20 seconds with the token the workspace connected, since a redirected write would turn
//! into a read without saying so. No answer may pass 10 MB, as it says or as it comes.

use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::outbound::{
    CallOptions, HttpAnswer, HttpRequest, Method, Outbound, OutboundError, Reason, Redirects,
};
use ever_pinler_source_control_api::{Host, LARGEST_ANSWER, READ_SECONDS, WRITE_SECONDS};
use serde_json::Value;
use url::Url;

use crate::{API_URL, DEFAULT_ORIGIN, READ_TOKEN, TOKEN_FIELD};

/// How a person knows the host, in every sentence.
pub(crate) const GITHUB: Host<'static> = Host("GitHub");

/// The form of every answer but the file itself.
pub(crate) const ACCEPT: &str = "application/vnd.github+json";
/// The form that sends the file itself, for one too large to come inside the answer.
pub(crate) const RAW: &str = "application/vnd.github.raw+json";
const VERSION: &str = "2022-11-28";
const AGENT: &str = "EverPinler/0.1";
/// Redirects a read follows, as for a renamed repository.
const REDIRECTS: u8 = 5;

/// The API of one installation, for one use.
pub(crate) struct Wire {
    host: HostHandle,
    origin: String,
    /// The operator chose the address, which may be inside their own network.
    own: bool,
}

impl Wire {
    /// The API at the operator's address, else at GitHub.
    pub(crate) fn new(host: HostHandle) -> Answer<Self> {
        let (origin, own) = origin(host.env().get(API_URL))?;
        Ok(Self { host, origin, own })
    }

    fn http(&self) -> Answer<&Arc<dyn Outbound>> {
        self.host.http()
    }

    fn address(&self, route: &str) -> Answer<Url> {
        let joined = format!("{}{route}", self.origin);
        Url::parse(&joined).map_err(|_| not_set_up())
    }

    fn options(&self, seconds: u64, redirects: Redirects) -> CallOptions {
        CallOptions {
            timeout_ms: seconds * 1_000,
            max_bytes: LARGEST_ANSWER,
            redirects,
            private_network: self.own,
            ..CallOptions::default()
        }
    }

    /// The token the workspace connected, when there is one.
    pub(crate) fn token(&self) -> Option<&str> {
        let secret = self.host.secret(TOKEN_FIELD).ok()?;
        Some(secret.reveal()).filter(|token| !token.trim().is_empty())
    }

    /// A read: never in the name of a person.
    pub(crate) async fn read(&self, route: &str, accept: &str) -> Answer<HttpAnswer> {
        let options = self.options(READ_SECONDS, Redirects::Follow(REDIRECTS));
        let mut request = HttpRequest::get(self.address(route)?).header("accept", accept);
        request = request
            .header("x-github-api-version", VERSION)
            .header("user-agent", AGENT);
        let operators = self.host.env().secret(READ_TOKEN);
        let token = operators
            .map(|token| token.reveal().trim())
            .filter(|token| !token.is_empty());
        if let Some(token) = token {
            request = request.header("authorization", format!("Bearer {token}"));
        }
        let answer = fetch(self.http()?, request.options(options)).await;
        let answer = answer.map_err(read_failure)?;
        if is_limited(&answer) {
            return Err(GITHUB.limiting());
        }
        Ok(answer)
    }

    /// A call with the connected token, worded as a write when it does not come back.
    pub(crate) async fn call(
        &self,
        token: &str,
        method: Method,
        route: &str,
        body: Option<&Value>,
    ) -> Answer<HttpAnswer> {
        let sent = self.send(token, method, route, body).await?;
        sent.map_err(write_failure)
    }

    /// A call with the connected token, and what went wrong on the way.
    pub(crate) async fn send(
        &self,
        token: &str,
        method: Method,
        route: &str,
        body: Option<&Value>,
    ) -> Answer<Result<HttpAnswer, OutboundError>> {
        let options = self.options(WRITE_SECONDS, Redirects::Refuse);
        let mut request = HttpRequest::new(method, self.address(route)?)
            .header("accept", ACCEPT)
            .header("x-github-api-version", VERSION)
            .header("user-agent", AGENT)
            .header("authorization", format!("Bearer {token}"));
        if let Some(body) = body {
            request = request.json(body);
        }
        Ok(fetch(self.http()?, request.options(options)).await)
    }
}

/// The origin of the API, without a slash at its end, and whether the operator chose it.
pub(crate) fn origin(setting: Option<&str>) -> Answer<(String, bool)> {
    let chosen = setting.map(str::trim).filter(|value| !value.is_empty());
    let origin = chosen.unwrap_or(DEFAULT_ORIGIN).trim_end_matches('/');
    let parsed = Url::parse(origin).map_err(|_| not_set_up())?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
        return Err(not_set_up());
    }
    Ok((origin.to_owned(), chosen.is_some()))
}

fn not_set_up() -> CallError {
    CallError::halt(
        "not_set_up",
        format!("{API_URL} is not an http or https address"),
    )
}

/// The whole answer, refused past 10 MB whether it says so first or only sends it.
async fn fetch(
    http: &Arc<dyn Outbound>,
    request: HttpRequest,
) -> Result<HttpAnswer, OutboundError> {
    let stream = http.open(request).await?;
    let declared = stream
        .header("content-length")
        .and_then(|value| value.trim().parse::<u64>().ok());
    if declared.is_some_and(|declared| declared > LARGEST_ANSWER) {
        let log = "the answer declared more than 10 MB";
        return Err(OutboundError::new(Reason::TooLarge, log));
    }
    stream.collect().await
}

/// GitHub holds back this server's reads: a 429, or a 403 with no requests left.
fn is_limited(answer: &HttpAnswer) -> bool {
    let none_left = answer.header("x-ratelimit-remaining") == Some("0");
    answer.status == 429 || (answer.status == 403 && none_left)
}

/// A read, or the check of a token, that did not come back.
pub(crate) fn read_failure(error: OutboundError) -> CallError {
    match error.reason {
        Reason::TooLarge => GITHUB.too_much(),
        Reason::HostNotGranted => CallError::from(error),
        _ => GITHUB.unreachable_for_now(),
    }
}

/// A write that did not come back. One whose answer was lost may have been done: the contract says so for a step that
/// is never sent twice.
fn write_failure(error: OutboundError) -> CallError {
    match error.reason {
        Reason::TooLarge => GITHUB.too_much(),
        Reason::HostNotGranted => CallError::from(error),
        Reason::TimedOut | Reason::ConnectionClosed => CallError {
            person: GITHUB.unreachable().person,
            ..CallError::answer_lost(error.log)
        },
        _ => GITHUB.unreachable(),
    }
}

/// The body as JSON; anything else counts as nothing.
pub(crate) fn json(answer: &HttpAnswer) -> Value {
    serde_json::from_slice(&answer.body.0).unwrap_or(Value::Null)
}

/// A text member that is there and not empty.
pub(crate) fn text<'a>(row: &'a Value, name: &str) -> Option<&'a str> {
    row.get(name)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
}

const HEX: &[u8; 16] = b"0123456789ABCDEF";

/// One part of an address, written as the old client wrote it: letters, digits and `-_.!~*'()` stay.
pub(crate) fn part(value: &str) -> String {
    let mut written = String::with_capacity(value.len());
    for byte in value.bytes() {
        let kept = byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte);
        if kept {
            written.push(char::from(byte));
        } else {
            written.push('%');
            written.push(char::from(HEX[usize::from(byte >> 4)]));
            written.push(char::from(HEX[usize::from(byte & 0x0F)]));
        }
    }
    written
}

/// A name of parts separated by `/`, each written as [`part`]. None for an empty part, `.` or `..`, which would lead
/// the address elsewhere.
pub(crate) fn parts(value: &str) -> Option<String> {
    let segments: Vec<&str> = value.split('/').collect();
    let unsafe_part = segments
        .iter()
        .any(|segment| segment.is_empty() || *segment == "." || *segment == "..");
    if unsafe_part {
        return None;
    }
    let written: Vec<String> = segments.iter().map(|segment| part(segment)).collect();
    Some(written.join("/"))
}

/// The address of a repository, `/repos/owner/name`. None for a name that is not `owner/name`.
pub(crate) fn repository(name: &str) -> Option<String> {
    let written = parts(name)?;
    let two = name.split('/').count() == 2;
    two.then(|| format!("/repos/{written}"))
}

/// The page the `last` link of a list names, from two on.
pub(crate) fn last_page(link: Option<&str>) -> Option<u64> {
    let link = link?;
    let mut rest = link;
    while let Some(start) = rest.find('<') {
        let after = &rest[start + 1..];
        let end = after.find('>')?;
        let address = &after[..end];
        let tail = &after[end + 1..];
        let named = tail.strip_prefix(';').map(str::trim_start);
        if named.is_some_and(|named| named.starts_with("rel=\"last\"")) {
            return page_of(address).filter(|page| *page >= 2);
        }
        rest = tail;
    }
    None
}

fn page_of(address: &str) -> Option<u64> {
    let query = address.split_once('?')?.1;
    let mut pairs = query.split('&');
    let page = pairs.find_map(|pair| pair.strip_prefix("page="))?;
    let digits: String = page.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

// The rows of a list; anything else has none.
pub(crate) fn rows(value: Value) -> Vec<Value> {
    match value {
        Value::Array(rows) => rows,
        _ => Vec::new(),
    }
}

/// The text of base64 that GitHub cuts into lines.
pub(crate) fn decoded(content: &str) -> Option<String> {
    let joined: String = content
        .chars()
        .filter(|sign| !sign.is_ascii_whitespace())
        .collect();
    let bytes = STANDARD.decode(joined).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// A member that holds something: a date, a word, a number other than zero, true.
pub(crate) fn is_set(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(set) => *set,
        Value::String(text) => !text.is_empty(),
        Value::Number(number) => number.as_f64().is_some_and(|number| number.abs() > 0.0),
        Value::Array(_) | Value::Object(_) => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_is_written_as_the_old_client_wrote_it() {
        assert_eq!(part("pinler/add-1 b"), "pinler%2Fadd-1%20b");
        assert_eq!(part("ada:pinler(x)!~*'"), "ada%3Apinler(x)!~*'");
        assert_eq!(part("salón"), "sal%C3%B3n");
        assert_eq!(
            parts("data/my list.md").as_deref(),
            Some("data/my%20list.md")
        );
        for unsafe_path in ["", "a//b", "./a", "a/..", "../x"] {
            assert_eq!(parts(unsafe_path), None, "{unsafe_path}");
        }
    }

    #[test]
    fn a_repository_is_an_owner_and_a_name() {
        assert_eq!(repository("acme/busy").as_deref(), Some("/repos/acme/busy"));
        assert_eq!(repository("a/b?c").as_deref(), Some("/repos/a/b%3Fc"));
        for name in ["acme", "acme/busy/x", "../busy", "acme/..", "acme/"] {
            assert_eq!(repository(name), None, "{name}");
        }
    }

    #[test]
    fn the_last_page_is_read_from_the_link_header() {
        let link = "<https://code.example.test/repositories/7/releases?per_page=100&page=2>; rel=\"next\", \
                    <https://code.example.test/repositories/7/releases?per_page=100&page=3>; rel=\"last\"";
        assert_eq!(last_page(Some(link)), Some(3));
        let first = "<https://code.example.test/r?page=1>; rel=\"last\"";
        assert_eq!(last_page(Some(first)), None);
        assert_eq!(
            last_page(Some("<https://code.example.test/r?page=4>; rel=\"next\"")),
            None
        );
        assert_eq!(last_page(None), None);
    }

    #[test]
    fn the_origin_is_the_operators_address_or_github() {
        let github = origin(None).expect("the default");
        assert_eq!(github, ("https://api.github.com".to_owned(), false));
        let own = origin(Some(" https://code.example.test/api/v3/ ")).expect("an address");
        assert_eq!(own, ("https://code.example.test/api/v3".to_owned(), true));
        assert!(!origin(Some("")).expect("empty is unset").1);
        for wrong in ["ftp://code.example.test", "not an address"] {
            let refused = origin(Some(wrong)).expect_err(wrong);
            assert_eq!(&*refused.code, "not_set_up");
        }
    }
}
