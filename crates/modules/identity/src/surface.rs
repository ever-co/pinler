// SPDX-License-Identifier: Apache-2.0
//! The checks of the sign-in surface below `/api/auth/`, in the order it always had: the parser of the body, whether
//! anybody can sign in here, where a change comes from, the body, the return addresses, how often the network came.

use axum::Extension;
use axum::body::Bytes;
use axum::http::{HeaderMap, header};
use ever_pinler_core::id::PersonId;
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{ApiError, ApiResult, ClientAddress};
use ever_pinler_identity_api::{
    MOST_BODY_BYTES, foreign_origin, no_verified_account, session_is_old, sign_in_is_off,
    unreadable_body,
};
use ever_pinler_module_api::ModuleContext;
use serde_json::{Map, Value};
use url::Url;

use crate::refusals::{foreign_destination, too_many_tries};
use crate::settings::IdentitySettings;
use crate::{cookies, limits, sessions};

/// The longest return address.
const LONGEST_DESTINATION: usize = 2048;
/// The members that name where the browser goes next.
const DESTINATIONS: [&str; 3] = ["callbackURL", "errorCallbackURL", "redirectTo"];
/// The address a request without one comes from, as the old server read it.
const NO_ADDRESS: &str = "127.0.0.1";

/// What a request that passed the surface brings along.
pub(crate) struct Admitted {
    /// The members of the body; empty for a read.
    pub(crate) body: Map<String, Value>,
    /// What the operator set.
    pub(crate) settings: IdentitySettings,
    /// The origin of the sign-in addresses.
    pub(crate) public: Url,
    /// The value of the session cookie the browser sent, if any: a visitor's hands their work over at a sign-in.
    pub(crate) sent_session: Option<String>,
}

/// One request below `/api/auth/`.
pub(crate) struct Asked<'a> {
    pub(crate) cx: &'a ModuleContext,
    /// The path after `/api/auth`, as the limits know it.
    pub(crate) path: &'a str,
    pub(crate) headers: &'a HeaderMap,
    pub(crate) address: Option<ClientAddress>,
}

impl<'a> Asked<'a> {
    pub(crate) fn new(
        cx: &'a ModuleContext,
        path: &'a str,
        headers: &'a HeaderMap,
        address: Option<Extension<ClientAddress>>,
    ) -> Self {
        Self {
            cx,
            path,
            headers,
            address: address.map(|Extension(address)| address),
        }
    }

    /// A change: every check, the given members only.
    pub(crate) async fn change(&self, sent: &Bytes, members: &[&str]) -> ApiResult<Admitted> {
        let admitted = self.checked(sent, members)?;
        self.counted(&admitted.settings).await?;
        Ok(admitted)
    }

    /// A change of the settings of an account, which the rate windows do not count: every other check.
    pub(crate) fn checked(&self, sent: &Bytes, members: &[&str]) -> ApiResult<Admitted> {
        parsed_as_before(self.headers, sent)?;
        let Open { settings, public } = open(self.cx)?;
        if !sent_by_a_page(self.headers, &[Some(&public), self.cx.public_url()]) {
            return Err(foreign_origin().into());
        }
        let body = body_of(self.headers, sent, members)?;
        let wrong_destination = DESTINATIONS
            .iter()
            .filter_map(|name| body.get(*name))
            .any(|value| !is_here(value, &public));
        if wrong_destination {
            return Err(foreign_destination().into());
        }
        let sent_session = self.sent_session(&settings);
        Ok(Admitted {
            body,
            settings,
            public,
            sent_session,
        })
    }

    /// A read: whether anybody signs in here, and how often the network came.
    pub(crate) async fn read(&self) -> ApiResult<Admitted> {
        let Open { settings, public } = open(self.cx)?;
        self.counted(&settings).await?;
        let sent_session = self.sent_session(&settings);
        Ok(Admitted {
            body: Map::new(),
            settings,
            public,
            sent_session,
        })
    }

    fn sent_session(&self, settings: &IdentitySettings) -> Option<String> {
        let cookies = cookies::sent(self.headers);
        let value = cookies.session(settings.is_encrypted);
        value.map(str::to_owned)
    }

    async fn counted(&self, settings: &IdentitySettings) -> ApiResult<()> {
        let Some(keys) = settings.keys.as_ref() else {
            return Ok(());
        };
        let address = self
            .address
            .map_or_else(|| NO_ADDRESS.to_owned(), ClientAddress::network);
        let txn = self.cx.db().plain_txn().await?;
        let now = self.cx.now();
        let wait = limits::count(&txn, keys, &address, self.path, now).await?;
        txn.commit().await?;
        let Some(seconds) = wait else {
            return Ok(());
        };
        Err(ApiError::from(too_many_tries()).retry_after(seconds))
    }
}

impl Admitted {
    /// The person whose browser cookie names a session that holds, when their address is proven. With `recent`, they
    /// signed in less than a quarter of an hour ago.
    pub(crate) async fn person(
        &self,
        cx: &ModuleContext,
        headers: &HeaderMap,
        recent: bool,
    ) -> ApiResult<PersonId> {
        let cookies = cookies::sent(headers);
        let value = cookies.session(self.settings.is_encrypted);
        let keys = self.settings.keys.as_ref();
        let digest = value
            .zip(keys)
            .and_then(|(value, keys)| keys.session_digest(value));
        let Some(digest) = digest else {
            return Err(no_verified_account().into());
        };
        let txn = cx.db().plain_txn().await?;
        let found = sessions::find(&txn, &self.settings.bindings, &digest).await?;
        let now = cx.now();
        let found = found.filter(|session| session.is_open(now));
        let found = found.filter(|session| session.person.is_proven());
        let Some(session) = found else {
            return Err(no_verified_account().into());
        };
        if recent && !session.is_fresh(now) {
            return Err(session_is_old().into());
        }
        Ok(session.person.id)
    }
}

/// Whether a page at one of these addresses asked, its origin written exactly as the one of the address. Sign-in may have
/// an address of its own beside the one of the app.
pub(crate) fn sent_by_a_page(headers: &HeaderMap, addresses: &[Option<&Url>]) -> bool {
    let origin = headers.get(header::ORIGIN);
    let Some(origin) = origin.and_then(|value| value.to_str().ok()) else {
        return false;
    };
    let mut addresses = addresses.iter().flatten();
    addresses.any(|address| address.origin().ascii_serialization() == origin)
}

/// The settings of an installation where some way to sign in is open, with the origin of its sign-in addresses.
pub(crate) struct Open {
    pub(crate) settings: IdentitySettings,
    pub(crate) public: Url,
}

/// The settings, where some way to sign in is open and its address is known.
pub(crate) fn open(cx: &ModuleContext) -> ApiResult<Open> {
    let settings = IdentitySettings::of(cx);
    let public = settings.address.clone();
    let public = public.filter(|_| settings.offer.methods.any());
    let Some(public) = public else {
        return Err(sign_in_is_off().into());
    };
    Ok(Open { settings, public })
}

/// Whether a return address stays on this installation: a text of 1 to 2,048 characters without a backslash or a
/// control character, which leads to the app's own origin and names no user.
pub(crate) fn is_here(value: &Value, public: &Url) -> bool {
    let Some(text) = value.as_str() else {
        return false;
    };
    let has_bad_sign = text
        .chars()
        .any(|sign| sign == '\\' || sign.is_ascii_control());
    if text.is_empty() || text.encode_utf16().count() > LONGEST_DESTINATION || has_bad_sign {
        return false;
    }
    let Ok(target) = public.join(text) else {
        return false;
    };
    let same_origin = target.origin() == public.origin();
    same_origin && target.username().is_empty() && target.password().is_none()
}

/// A JSON object with none but these members, at most [`MOST_BODY_BYTES`] long once written again. An empty body is an
/// empty object.
fn body_of(headers: &HeaderMap, sent: &Bytes, members: &[&str]) -> ApiResult<Map<String, Value>> {
    let read = if sent.is_empty() {
        Some(Value::Object(Map::new()))
    } else {
        serde_json::from_slice::<Value>(sent).ok()
    };
    let read = read.filter(|_| is_json(headers));
    let Some(Value::Object(object)) = read else {
        return Err(unreadable_body().into());
    };
    let known = object.keys().all(|name| members.contains(&name.as_str()));
    let written = Value::Object(object.clone()).to_string();
    if !known || written.len() > MOST_BODY_BYTES {
        return Err(unreadable_body().into());
    }
    Ok(object)
}

pub(crate) fn is_json(headers: &HeaderMap) -> bool {
    let kind = headers.get(header::CONTENT_TYPE);
    let kind = kind.and_then(|value| value.to_str().ok());
    let kind = kind.and_then(|text| text.split(';').next()).map(str::trim);
    kind.is_some_and(|kind| kind.eq_ignore_ascii_case("application/json"))
}

/// The parser of the old server answered first, before the handler: a JSON body that is no object or list, or that
/// ends before its value does, is refused with the parser's own sentence.
pub(crate) fn parsed_as_before(headers: &HeaderMap, sent: &Bytes) -> ApiResult<()> {
    if !is_json(headers) || sent.is_empty() {
        return Ok(());
    }
    let text = String::from_utf8_lossy(sent);
    let first = text.trim_start().chars().next();
    let Some(first) = first else {
        return Ok(());
    };
    if first != '{' && first != '[' {
        return Err(Problem::bad_request(strict_sentence(&text, first)).into());
    }
    let read = serde_json::from_slice::<Value>(sent);
    if read.err().is_some_and(|error| error.is_eof()) {
        return Err(Problem::bad_request("Unexpected end of JSON input").into());
    }
    Ok(())
}

/// The sentence of the old parser for a body that begins with neither `{` nor `[`, with the piece of the body it
/// showed: the whole text when it is short, else ten characters on each side of the sign.
fn strict_sentence(text: &str, sign: char) -> String {
    const AROUND: usize = 10;
    let signs: Vec<char> = text.chars().collect();
    let at = signs.iter().position(|one| *one == sign).unwrap_or(0);
    if signs.len() <= AROUND * 2 {
        return format!("Unexpected token '{sign}', \"{text}\" is not valid JSON");
    }
    let start = at.saturating_sub(AROUND);
    let end = (at + AROUND).min(signs.len());
    let piece: String = signs[start..end].iter().collect();
    let before = if start > 0 { "..." } else { "" };
    let after = if end < signs.len() { "..." } else { "" };
    format!("Unexpected token '{sign}', {before}\"{piece}\"{after} is not valid JSON")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn public() -> Url {
        Url::parse("http://localhost:4311").expect("an address")
    }

    /// The recorded cases "return address: ..." of `tests/golden/identity/surface.json`.
    #[test]
    fn a_return_address_stays_on_this_installation() {
        let long = format!("/{}", "d".repeat(2047));
        let here = [
            "/projects",
            "/",
            "projects",
            "http://localhost:4311/projects?tab=1#runs",
            &long,
        ];
        for value in here {
            assert!(is_here(&json!(value), &public()), "{value}");
        }
        let too_long = format!("{long}d");
        let elsewhere = [
            json!("https://other.example.test/"),
            json!("//other.example.test/"),
            json!("/\\other.example.test"),
            json!("/a\u{7}b"),
            json!("/a\nb"),
            json!(""),
            json!(42),
            json!("http://user:secret@localhost:4311/"),
            json!("javascript:alert(1)"),
            json!("http://localhost:4312/"),
            json!(too_long),
        ];
        for value in elsewhere {
            assert!(!is_here(&value, &public()), "{value}");
        }
    }

    /// The recorded cases "a body that is null", "a body that is a number" and "a body that is no JSON".
    #[test]
    fn the_parser_answers_as_it_did() {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::CONTENT_TYPE,
            "application/json".parse().expect("a type"),
        );
        let refused = |body: &'static str| {
            let answer = parsed_as_before(&headers, &Bytes::from_static(body.as_bytes()));
            answer.expect_err("a refusal").problem.message
        };
        assert_eq!(
            refused("null"),
            "Unexpected token 'n', \"null\" is not valid JSON"
        );
        assert_eq!(
            refused("42"),
            "Unexpected token '4', \"42\" is not valid JSON"
        );
        assert_eq!(refused("{\"email\":"), "Unexpected end of JSON input");
        let long = "true and then some more words";
        assert_eq!(
            refused(long),
            "Unexpected token 't', \"true and t\"... is not valid JSON"
        );
        assert!(parsed_as_before(&headers, &Bytes::from_static(b"[]")).is_ok());
    }
}
