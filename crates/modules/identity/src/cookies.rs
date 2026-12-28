// SPDX-License-Identifier: Apache-2.0
//! The cookies of a session, written as the old server wrote them: the browser sends them back to this installation only,
//! never to a script of a page, and over an encrypted connection only where the installation has one.

use axum::http::{HeaderMap, HeaderValue, header};
use ever_pinler_identity_api::{BrowserCookies, SECURE_PREFIX, SESSION_COOKIE};

use crate::sessions::Opened;

/// Says that the session ends when the browser closes.
const DONT_REMEMBER: &str = "pinler-id.dont_remember";
/// A cookie of the old server that a sign-out still clears.
const SESSION_DATA: &str = "pinler-id.session_data";
/// The state of an attempt at a provider, which ties its return to this browser.
const ATTEMPT: &str = "pinler-id.state";
/// How long the browser keeps the state of an attempt.
const ATTEMPT_SECONDS: i64 = 300;

/// The cookies of a session that just began.
pub(crate) fn of_session(opened: &Opened, encrypted: bool) -> Vec<HeaderValue> {
    if opened.remembered {
        let seconds = opened.lasts.whole_seconds();
        let session = written(SESSION_COOKIE, &opened.token, Some(seconds), encrypted);
        return vec![session];
    }
    vec![
        written(SESSION_COOKIE, &opened.token, None, encrypted),
        written(DONT_REMEMBER, "true", None, encrypted),
    ]
}

/// The cookies that a sign-out takes away.
pub(crate) fn cleared(encrypted: bool) -> Vec<HeaderValue> {
    let names = [SESSION_COOKIE, SESSION_DATA, DONT_REMEMBER];
    let cleared = names.map(|name| written(name, "", Some(0), encrypted));
    cleared.to_vec()
}

/// The cookie of an attempt that just began at a provider.
pub(crate) fn of_attempt(state: &str, encrypted: bool) -> HeaderValue {
    written(ATTEMPT, state, Some(ATTEMPT_SECONDS), encrypted)
}

/// The cookie that takes the state of an attempt away.
pub(crate) fn attempt_cleared(encrypted: bool) -> HeaderValue {
    written(ATTEMPT, "", Some(0), encrypted)
}

/// The state of an attempt the browser sent back. Over an encrypted connection only the name with the prefix counts.
pub(crate) fn sent_attempt(headers: &HeaderMap, encrypted: bool) -> Option<String> {
    let sent = sent(headers);
    let prefix = if encrypted { SECURE_PREFIX } else { "" };
    let mut pairs = sent
        .0
        .split(';')
        .filter_map(|pair| pair.trim().split_once('='));
    let (_, value) = pairs.find(|(name, _)| name.strip_prefix(prefix) == Some(ATTEMPT))?;
    Some(value.to_owned())
}

/// Every `Cookie` header of a request, as one.
pub(crate) fn sent(headers: &HeaderMap) -> BrowserCookies {
    let sent = headers.get_all(header::COOKIE).iter();
    let texts: Vec<&str> = sent.filter_map(|value| value.to_str().ok()).collect();
    BrowserCookies(texts.join("; "))
}

fn written(name: &str, value: &str, seconds: Option<i64>, encrypted: bool) -> HeaderValue {
    let prefix = if encrypted { SECURE_PREFIX } else { "" };
    let lasts = seconds.map(|seconds| format!("; Max-Age={seconds}"));
    let lasts = lasts.unwrap_or_default();
    let secure = if encrypted { "; Secure" } else { "" };
    let text = format!("{prefix}{name}={value}{lasts}; Path=/; HttpOnly{secure}; SameSite=Lax");
    HeaderValue::try_from(text).unwrap_or_else(|_| HeaderValue::from_static(""))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(values: &[HeaderValue]) -> Vec<&str> {
        values
            .iter()
            .map(|value| value.to_str().expect("a text"))
            .collect()
    }

    fn opened(remembered: bool) -> Opened {
        Opened {
            token: "made-up-session-token".to_owned(),
            remembered,
            lasts: crate::sessions::REMEMBERED_FOR,
        }
    }

    /// The recorded cases "the right password", "remember me off" and "sign-out" of `identity/password.json`.
    #[test]
    fn the_cookies_are_written_as_the_old_server_wrote_them() {
        let remembered = of_session(&opened(true), false);
        let session = "pinler-id.session_token=made-up-session-token; Max-Age=28800; Path=/; HttpOnly; SameSite=Lax";
        assert_eq!(texts(&remembered), [session]);
        let forgotten = of_session(&opened(false), false);
        let expected = [
            "pinler-id.session_token=made-up-session-token; Path=/; HttpOnly; SameSite=Lax",
            "pinler-id.dont_remember=true; Path=/; HttpOnly; SameSite=Lax",
        ];
        assert_eq!(texts(&forgotten), expected);
        let expected = [
            "pinler-id.session_token=; Max-Age=0; Path=/; HttpOnly; SameSite=Lax",
            "pinler-id.session_data=; Max-Age=0; Path=/; HttpOnly; SameSite=Lax",
            "pinler-id.dont_remember=; Max-Age=0; Path=/; HttpOnly; SameSite=Lax",
        ];
        assert_eq!(texts(&cleared(false)), expected);
    }

    /// The recorded case of a provider on an installation reached over an encrypted connection (`identity/providers.json`).
    #[test]
    fn over_an_encrypted_connection_the_cookie_says_so() {
        let remembered = of_session(&opened(true), true);
        let expected = "__Secure-pinler-id.session_token=made-up-session-token; Max-Age=28800; Path=/; HttpOnly; Secure; SameSite=Lax";
        assert_eq!(texts(&remembered), [expected]);
    }
}
