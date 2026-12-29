// SPDX-License-Identifier: Apache-2.0
//! Calls the pages of the web app make. Their caller is whoever signed in with this browser, and a page of another site
//! must not be able to send one. A page opened by a shared link is the one other caller: it sends the token of its
//! link, and only a route of that kind of link reads it.

use std::collections::BTreeSet;
use std::fmt;

use axum::http::header::{AUTHORIZATION, ORIGIN};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderName, HeaderValue, Uri, header};
use ever_pinler_core::access::CredentialNeed;
use ever_pinler_core::name::LinkKind;
use ever_pinler_core::principal::{Caller, Principal};
use ever_pinler_core::problem::Problem;
use url::Url;
use url::form_urlencoded::{Serializer, parse};

use crate::answer::{ApiError, ApiResult};
use crate::operations::Operation;

const REQUEST_KEY: HeaderName = HeaderName::from_static("idempotency-key");
/// Names the workspace a program works in. A browser has a cookie for that.
const WORKSPACE: HeaderName = HeaderName::from_static("x-pinler-workspace");
/// Names the workspace a page of the app was opened in. It is compared, and never chooses one.
const PAGE_WORKSPACE: HeaderName = HeaderName::from_static("x-pinler-page-workspace");
/// The scheme of the header a shared page sends its token in.
const BEARER: &str = "Bearer ";
/// In which a proxy says whether the browser reached it over an encrypted connection. The first of a list is the proxy
/// the browser itself talked to.
const FORWARDED_SCHEME: HeaderName = HeaderName::from_static("x-forwarded-proto");

/// The token of a kind of public link: what it starts with, and how many letters of an address follow.
struct LinkShape {
    kind: LinkKind,
    prefix: &'static str,
    length: usize,
}

/// The links a page of the app opens, with the shape of their tokens. A page reads its token after `#` in its address,
/// and a value of any other shape never reaches the guard. A new kind of link that a page opens adds its line here.
static LINK_SHAPES: [LinkShape; 2] = [
    LinkShape {
        kind: LinkKind::from_static("submission-report"),
        prefix: "pssr_",
        length: 43,
    },
    LinkShape {
        kind: LinkKind::from_static("agency-report"),
        prefix: "pshr_",
        length: 43,
    },
];

impl LinkShape {
    fn fits(&self, value: &str) -> bool {
        let letter = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_');
        let rest = value.strip_prefix(self.prefix);
        rest.is_some_and(|rest| rest.len() == self.length && rest.bytes().all(letter))
    }
}

/// The token of a shared link, as a page sent it. It waits apart from the headers, where nothing reads it, until the
/// operation turns out to be a route of its kind of link.
#[derive(Clone)]
struct SentLink(HeaderValue);

impl SentLink {
    /// The value of the header, when it carries a token of a link a page opens, and nothing else.
    fn of(header: HeaderValue) -> Option<Self> {
        let value = header.to_str().ok()?.strip_prefix(BEARER)?;
        let shaped = LINK_SHAPES.iter().any(|shape| shape.fits(value));
        shaped.then_some(Self(header))
    }

    /// Whether it is a token of this kind of link.
    fn is_of(&self, kind: &LinkKind) -> bool {
        let value = self
            .0
            .to_str()
            .ok()
            .and_then(|value| value.strip_prefix(BEARER));
        let shape = LINK_SHAPES.iter().find(|shape| shape.kind == *kind);
        matches!((shape, value), (Some(shape), Some(value)) if shape.fits(value))
    }
}

impl fmt::Debug for SentLink {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("SentLink(..)")
    }
}

/// The kind of link an operation is a route of.
fn link_of(operation: &Operation) -> Option<&LinkKind> {
    match &operation.policy.access.credential {
        CredentialNeed::PublicLink(kind) => Some(kind),
        _ => None,
    }
}

/// Where the web app is reached, when the operator said so.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AppAddress(pub Option<Url>);

impl AppAddress {
    /// Whether a page of the app itself sent a request. A browser names the page with every change; a request that names
    /// none was not sent by one. Without an address from the operator the page must come from the name the request asks
    /// for, and over the kind of connection a proxy in front names.
    #[must_use]
    pub fn sent_it(&self, headers: &HeaderMap) -> bool {
        let text = |name| headers.get(name)?.to_str().ok();
        let Some(page) = text(ORIGIN) else {
            return false;
        };
        if let Some(address) = &self.0 {
            return page == address.origin().ascii_serialization();
        }
        let Some((scheme, name)) = page.split_once("://") else {
            return false;
        };
        let reached = text(FORWARDED_SCHEME).and_then(|sent| sent.split(',').next());
        let same_scheme = reached.is_none_or(|reached| reached.trim().eq_ignore_ascii_case(scheme));
        let asked = text(header::HOST);
        same_scheme && asked.is_some_and(|asked| asked.eq_ignore_ascii_case(name))
    }

    /// Whether a cookie may travel over an encrypted connection only. Nothing but the address of the app decides it: one
    /// engine drops such a cookie at an address without encryption, and nobody could stay signed in there.
    #[must_use]
    pub fn is_encrypted(&self) -> bool {
        self.0
            .as_ref()
            .is_some_and(|address| address.scheme() == "https")
    }
}

/// Left on a request the tool server made out of the call of a tool, for an agent or for the chat. It can carry the
/// session of a person, and still a model chose what it asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThroughTool;

/// Left on a request that came through the web app. Then the session of the browser says who calls; on every other
/// request a header does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FromBrowser {
    own_page: bool,
}

impl FromBrowser {
    /// Whether a page of the app itself asked.
    #[must_use]
    pub const fn is_of_own_page(self) -> bool {
        self.own_page
    }

    /// Marks a request the web app passes on, and takes away the headers in which a program says who it is. The token
    /// of a shared link is kept apart, for a route of its kind; any other value of the header is gone.
    pub fn mark(parts: &mut Parts, address: &AppAddress) {
        let own_page = address.sent_it(&parts.headers);
        let link = parts.headers.remove(AUTHORIZATION).and_then(SentLink::of);
        parts.headers.remove(&WORKSPACE);
        parts.extensions.insert(Self { own_page });
        if let Some(link) = link {
            parts.extensions.insert(link);
        }
    }

    /// Refuses an operation that is not for the web app, as if it were not there, and a change another site asks for.
    /// A route of a public link is there for the page its link opens, whatever the operation says about browsers.
    pub fn admit(self, operation: &Operation, changes: bool) -> ApiResult<()> {
        if !operation.policy.access.browser && link_of(operation).is_none() {
            return Err(unknown_operation());
        }
        if changes && !self.own_page {
            return Err(wrong_origin());
        }
        Ok(())
    }

    /// Refuses the call of a page that was opened in another workspace than the one it would reach now. The chosen
    /// workspace stands in one cookie for all tabs, so a page that is still open from before would read and change the
    /// workspace of another tab, and nobody would see it. A page that names none is not asked, and a link opens its own
    /// record, whoever is signed in beside it.
    pub fn same_workspace(self, headers: &HeaderMap, caller: &Principal) -> ApiResult<()> {
        let opened_in = headers.get(&PAGE_WORKSPACE);
        let reaches = caller.workspace.name.as_str().as_bytes();
        let is_same = opened_in.is_none_or(|name| name.as_bytes() == reaches);
        if is_same || matches!(caller.caller, Caller::PublicLink { .. }) {
            return Ok(());
        }
        Err(workspace_changed())
    }

    /// Leaves on a request what the operation declares. The pages of the app send more than that, and always did: a name
    /// in the query that is not known, or one sent twice, and a request key that is none, are dropped without a word.
    /// An operation that reads no query keeps the whole query, as [`Operation::check_query`] does: the address an
    /// outside account sends a person back to carries names only that service chooses, such as `code` and `state`.
    ///
    /// On a route of a public link the token of its kind is the only credential: the cookies of the browser are taken
    /// away, so neither a session nor a chosen workspace counts there.
    pub fn tidy(self, operation: &Operation, parts: &mut Parts) {
        let link = parts.extensions.remove::<SentLink>();
        if let Some(kind) = link_of(operation) {
            parts.headers.remove(header::COOKIE);
            if let Some(link) = link.filter(|link| link.is_of(kind)) {
                parts.headers.insert(AUTHORIZATION, link.0);
            }
        }
        let is_key = |key: &[u8]| {
            let fits = |byte: &u8| byte.is_ascii_alphanumeric() || *byte == b'-';
            (1..=100).contains(&key.len()) && key.iter().all(fits)
        };
        let key = parts.headers.get(&REQUEST_KEY);
        if key.is_some_and(|key| !is_key(key.as_bytes())) {
            parts.headers.remove(&REQUEST_KEY);
        }
        if operation.query.is_empty() {
            return;
        }
        if let Some(query) = parts.uri.query()
            && let Some(uri) = with_query(&parts.uri, &known(query, &operation.query))
        {
            parts.uri = uri;
        }
    }
}

fn known(query: &str, names: &BTreeSet<String>) -> String {
    let mut seen = BTreeSet::new();
    let mut kept = Serializer::new(String::new());
    for (name, value) in parse(query.as_bytes()) {
        if names.contains(name.as_ref()) && seen.insert(name.clone()) {
            kept.append_pair(&name, &value);
        }
    }
    kept.finish()
}

fn with_query(uri: &Uri, query: &str) -> Option<Uri> {
    let path = uri.path();
    if query.is_empty() {
        return path.parse().ok();
    }
    format!("{path}?{query}").parse().ok()
}

/// The value of a cookie a browser sent.
#[must_use]
pub fn cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let sent = headers.get_all(header::COOKIE).into_iter();
    let sent = sent.filter_map(|cookies| cookies.to_str().ok());
    let mut pairs = sent.flat_map(|cookies| cookies.split(';'));
    pairs.find_map(|pair| pair.trim().strip_prefix(name)?.strip_prefix('='))
}

/// What a page of the app asked for is not there for it.
#[must_use]
pub fn unknown_operation() -> ApiError {
    Problem::not_found("Unknown operation.").into()
}

/// The page that sent a change is not one of the app.
#[must_use]
pub fn wrong_origin() -> ApiError {
    Problem::forbidden("wrong_origin", "Invalid request origin.").into()
}

/// This browser works in another workspace than the page that sent a call.
fn workspace_changed() -> ApiError {
    let sentence = "This browser works in another workspace now. Load the page again.";
    Problem::new(409, "workspace_changed", sentence).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_token_of_a_link_a_page_opens_is_kept_aside() {
        let token = format!("pssr_{}", "a-Z_9".repeat(8) + "abc");
        let kept = |value: &str| SentLink::of(value.parse().expect("a header")).is_some();
        assert!(kept(&format!("Bearer {token}")));
        for value in [
            token.clone(),
            format!("bearer {token}"),
            format!("Bearer {token}a"),
            format!("Bearer {}", &token[..47]),
            format!("Bearer {}!", &token[..47]),
            format!("Bearer pssx_{}", &token[5..]),
            "Bearer pk_live_a-key-of-the-workspace".to_owned(),
        ] {
            assert!(!kept(&value), "{value}");
        }
        let link = SentLink::of(format!("Bearer {token}").parse().expect("a header"));
        let link = link.expect("a link");
        assert!(link.is_of(&LinkKind::from_static("submission-report")));
        assert!(!link.is_of(&LinkKind::from_static("other-report")));
        assert_eq!(format!("{link:?}"), "SentLink(..)");
    }

    #[test]
    fn a_token_belongs_to_one_kind_of_link() {
        for shape in &LINK_SHAPES {
            let value = format!("Bearer {}{}", shape.prefix, "a".repeat(shape.length));
            let link = SentLink::of(value.parse().expect("a header")).expect("a link");
            let kinds = LINK_SHAPES.iter().filter(|other| link.is_of(&other.kind));
            assert_eq!(kinds.count(), 1, "{value}");
        }
    }

    fn headers(origin: Option<&str>, host: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(header::HOST, host.parse().expect("a name"));
        if let Some(origin) = origin {
            headers.insert(ORIGIN, origin.parse().expect("an origin"));
        }
        headers
    }

    fn at(address: &str) -> AppAddress {
        AppAddress(Some(address.parse().expect("an address")))
    }

    #[test]
    fn only_a_page_of_the_app_itself_counts() {
        let app = at("https://app.example.com/");
        let unset = AppAddress::default();
        for (address, origin, host, own) in [
            (
                &app,
                Some("https://app.example.com"),
                "app.example.com",
                true,
            ),
            (&app, Some("https://app.example.com"), "10.0.0.7:4311", true),
            (
                &app,
                Some("http://app.example.com"),
                "app.example.com",
                false,
            ),
            (
                &app,
                Some("https://app.example.com.evil.test"),
                "app.example.com",
                false,
            ),
            (&app, Some("null"), "app.example.com", false),
            (&app, None, "app.example.com", false),
            (
                &unset,
                Some("http://localhost:4311"),
                "localhost:4311",
                true,
            ),
            (
                &unset,
                Some("https://pinler.example.com"),
                "pinler.example.com",
                true,
            ),
            (&unset, Some("http://evil.test"), "localhost:4311", false),
            (
                &unset,
                Some("http://localhost:3000"),
                "localhost:4311",
                false,
            ),
            (&unset, None, "localhost:4311", false),
        ] {
            let headers = headers(origin, host);
            assert_eq!(address.sent_it(&headers), own, "{origin:?} at {host}");
        }
    }

    #[test]
    fn without_an_address_a_page_comes_over_the_connection_the_proxy_names() {
        let sent = |page: &str, scheme: &str| {
            let mut headers = headers(Some(page), "pinler.example.com");
            headers.insert(FORWARDED_SCHEME, scheme.parse().expect("a scheme"));
            headers
        };
        let unset = AppAddress::default();
        for (page, scheme, own) in [
            ("https://pinler.example.com", "https", true),
            ("https://pinler.example.com", "HTTPS, http", true),
            ("http://pinler.example.com", "https", false),
            ("https://pinler.example.com", "http", false),
        ] {
            assert_eq!(
                unset.sent_it(&sent(page, scheme)),
                own,
                "{page} over {scheme}"
            );
        }
        let named = at("https://pinler.example.com");
        assert!(named.sent_it(&sent("https://pinler.example.com", "http")));
    }

    #[test]
    fn the_address_of_the_app_alone_decides_about_encryption() {
        assert!(at("https://app.example.com").is_encrypted());
        assert!(!at("http://localhost:4311").is_encrypted());
        assert!(!AppAddress::default().is_encrypted());
    }

    #[test]
    fn a_cookie_is_found_by_its_whole_name() {
        let mut headers = HeaderMap::new();
        for sent in ["pinler_session_old=1; pinler_session=a=b", "other=2"] {
            headers.append(header::COOKIE, sent.parse().expect("a header"));
        }
        assert_eq!(cookie(&headers, "pinler_session"), Some("a=b"));
        assert_eq!(cookie(&headers, "other"), Some("2"));
        assert_eq!(cookie(&headers, "session"), None);
    }

    #[test]
    fn a_query_keeps_the_first_of_every_name_it_may_hold() {
        let names = BTreeSet::from(["limit".to_owned(), "q".to_owned()]);
        let kept = |query| known(query, &names);
        assert_eq!(kept("limit=5&_=17&q=a%20b&limit=9"), "limit=5&q=a+b");
        assert_eq!(kept("_=17"), "");
    }
}
