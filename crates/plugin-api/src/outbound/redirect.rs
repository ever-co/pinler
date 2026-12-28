// SPDX-License-Identifier: Apache-2.0
//! An answer that leads to another address. The guarded client and the recorded one follow it by this one rule.

use url::Url;

use super::{Bytes, HttpRequest, Method, OutboundError, Reason, Redirects};

/// What may go along to another origin. Whatever else a caller sends can be a key, whatever its name is.
const HARMLESS: [&str; 4] = ["accept", "accept-language", "content-type", "user-agent"];

/// The request to send after an answer with this status and this `location`. None: it is the answer of the call.
/// `followed` addresses came before it.
///
/// # Errors
///
/// The call asked to refuse a redirect, the answers lead on more often than it allows, the address cannot be read, or
/// what was sent would go to another server.
pub fn redirect(
    request: &HttpRequest,
    status: u16,
    location: Option<&str>,
    followed: u8,
) -> Result<Option<HttpRequest>, OutboundError> {
    if !matches!(status, 301 | 302 | 303 | 307 | 308) {
        return Ok(None);
    }
    let host = request.url.host_str().unwrap_or_default();
    let fail = |reason, why: &str| Err(OutboundError::new(reason, format!("{host}: {why}")));
    let longest = match request.options.redirects {
        Redirects::Return => return Ok(None),
        Redirects::Refuse => {
            let why = "the answer leads to another address";
            return fail(Reason::RedirectRefused, why);
        }
        Redirects::Follow(longest) => longest,
    };
    let Some(location) = location else {
        return Ok(None);
    };
    if followed >= longest {
        return fail(Reason::TooManyRedirects, "the answers lead on and on");
    }
    let Ok(url) = request.url.join(location) else {
        return fail(
            Reason::Other,
            "the answer leads to an address nobody can read",
        );
    };
    let next = request_for(request, url, status);
    let leaves = next.url.origin() != request.url.origin();
    if leaves && !next.body.0.is_empty() {
        let why = "the answer leads what was sent to another server";
        return fail(Reason::RedirectRefused, why);
    }
    Ok(Some(next))
}

fn request_for(request: &HttpRequest, mut url: Url, status: u16) -> HttpRequest {
    if url.fragment().is_none() {
        url.set_fragment(request.url.fragment());
    }
    let leaves = url.origin() != request.url.origin();
    let becomes_get = match status {
        301 | 302 => request.method == Method::Post,
        303 => !matches!(request.method, Method::Get | Method::Head),
        _ => false,
    };
    let stays = |name: &str| {
        let is_of_body = name.starts_with("content-");
        let is_harmless = HARMLESS.contains(&name);
        !(becomes_get && is_of_body) && (is_harmless || !leaves)
    };
    let headers = request.headers.iter();
    let headers = headers.filter(|(name, _)| stays(&name.to_ascii_lowercase()));
    let (method, body) = if becomes_get {
        (Method::Get, Bytes::default())
    } else {
        (request.method, request.body.clone())
    };
    HttpRequest {
        method,
        url,
        headers: headers.cloned().collect(),
        body,
        options: request.options.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::CallOptions;
    use super::*;

    const FROM: &str = "https://shop.example.com/old?page=2#prices";

    fn request(method: Method, redirects: Redirects) -> HttpRequest {
        let options = CallOptions {
            redirects,
            ..CallOptions::default()
        };
        let request = HttpRequest::new(method, Url::parse(FROM).expect("an address"));
        let request = request
            .options(options)
            .header("Authorization", "Bearer made-up-key")
            .header("x-shop-key", "made-up-key")
            .header("Accept", "text/html")
            .header("cookie", "made-up=1");
        if method == Method::Post {
            return request.json(&"hello".into());
        }
        request
    }

    fn follow(method: Method, status: u16, location: &str) -> HttpRequest {
        let request = request(method, Redirects::Follow(4));
        let next = redirect(&request, status, Some(location), 0).expect("a redirect");
        next.expect("the answer leads on")
    }

    fn names(request: &HttpRequest) -> Vec<&str> {
        let names = request.headers.iter();
        names.map(|(name, _)| name.as_str()).collect()
    }

    #[test]
    fn a_key_stays_with_the_server_it_was_for() {
        let all = ["Authorization", "x-shop-key", "Accept", "cookie"];
        assert_eq!(names(&follow(Method::Get, 301, "/new")), all);
        for elsewhere in [
            "https://other.example.com/new",
            "http://shop.example.com/new",
            "https://shop.example.com:8443/new",
            "//shop.example.com.evil.test/new",
        ] {
            let next = follow(Method::Get, 302, elsewhere);
            assert_eq!(names(&next), ["Accept"], "{elsewhere}");
        }
    }

    #[test]
    fn an_address_is_read_from_where_the_answer_came() {
        let next = follow(Method::Get, 308, "../new?page=3");
        assert_eq!(
            next.url.as_str(),
            "https://shop.example.com/new?page=3#prices"
        );
        let next = follow(Method::Get, 308, "new#top");
        assert_eq!(next.url.as_str(), "https://shop.example.com/new#top");
    }

    #[test]
    fn what_was_sent_is_sent_again_only_to_the_same_server() {
        for status in [301, 302, 303] {
            let next = follow(Method::Post, status, "https://other.example.com/done");
            assert_eq!(next.method, Method::Get);
            assert_eq!(next.body, Bytes::default());
            assert_eq!(names(&next), ["Accept"], "{status}");
        }
        for status in [307, 308] {
            let next = follow(Method::Post, status, "/new");
            assert_eq!(next.method, Method::Post);
            assert_eq!(next.body.0, b"\"hello\"");
            let sent = request(Method::Post, Redirects::Follow(4));
            let elsewhere = redirect(&sent, status, Some("https://other.example.com/"), 0);
            let refused = elsewhere.expect_err("the body stays");
            assert_eq!(refused.reason, Reason::RedirectRefused);
        }
        assert_eq!(follow(Method::Delete, 303, "/done").method, Method::Get);
        assert_eq!(follow(Method::Delete, 302, "/new").method, Method::Delete);
        assert_eq!(follow(Method::Head, 303, "/new").method, Method::Head);
    }

    #[test]
    fn the_caller_says_what_happens_with_a_redirect() {
        let decide = |redirects, location, followed| {
            let request = request(Method::Get, redirects);
            match redirect(&request, 302, location, followed) {
                Ok(Some(_)) => "follow".to_owned(),
                Ok(None) => "answer".to_owned(),
                Err(error) => format!("{:?}", error.reason),
            }
        };
        let there = Some("/new");
        assert_eq!(decide(Redirects::Refuse, there, 0), "RedirectRefused");
        assert_eq!(decide(Redirects::Refuse, None, 0), "RedirectRefused");
        assert_eq!(decide(Redirects::Return, there, 0), "answer");
        assert_eq!(decide(Redirects::Follow(2), there, 1), "follow");
        assert_eq!(decide(Redirects::Follow(2), there, 2), "TooManyRedirects");
        assert_eq!(decide(Redirects::Follow(2), None, 0), "answer");
        assert_eq!(decide(Redirects::Follow(2), Some("https://"), 0), "Other");
    }
}
