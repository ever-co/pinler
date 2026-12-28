// SPDX-License-Identifier: Apache-2.0
//! Pages of other sites that call an operation from a browser.

use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};

/// The sites whose pages may call an operation that is open to other origins. The browser sends no cookie with such a
/// call, so it never speaks for a signed-in person.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OtherOrigins {
    listed: Vec<String>,
}

impl OtherOrigins {
    /// These origins, each as a browser writes it, or `*` for every one.
    #[must_use]
    pub const fn new(listed: Vec<String>) -> Self {
        Self { listed }
    }

    fn allows(&self, origin: &str) -> bool {
        self.listed.iter().any(|one| one == "*" || one == origin)
    }

    /// The answer to the question a browser asks before such a call.
    #[must_use]
    pub fn preflight(&self, asked: &HeaderMap) -> Response {
        let mut response = StatusCode::NO_CONTENT.into_response();
        let headers = response.headers_mut();
        let answers = [
            (header::ACCESS_CONTROL_ALLOW_METHODS, "GET, POST"),
            (header::ACCESS_CONTROL_ALLOW_HEADERS, "Content-Type"),
            (header::ACCESS_CONTROL_MAX_AGE, "600"),
        ];
        for (name, value) in answers {
            headers.insert(name, HeaderValue::from_static(value));
        }
        self.mark(asked, response)
    }

    /// Adds what a browser needs to hand the answer to the page. A copy made for one origin must not serve another.
    #[must_use]
    pub fn mark(&self, asked: &HeaderMap, mut response: Response) -> Response {
        let headers = response.headers_mut();
        headers
            .entry(header::CACHE_CONTROL)
            .or_insert(HeaderValue::from_static("no-store"));
        headers.append(header::VARY, HeaderValue::from_static("Origin"));
        let origin = asked.get(header::ORIGIN);
        let allowed = origin.filter(|origin| origin.to_str().is_ok_and(|text| self.allows(text)));
        if let Some(origin) = allowed {
            headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin.clone());
            let exposed = HeaderValue::from_static("Retry-After");
            headers.insert(header::ACCESS_CONTROL_EXPOSE_HEADERS, exposed);
        }
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn from(origin: &'static str) -> HeaderMap {
        HeaderMap::from_iter([(header::ORIGIN, HeaderValue::from_static(origin))])
    }

    #[test]
    fn a_listed_origin_is_named_in_the_answer_and_another_one_is_not() {
        let origins = OtherOrigins::new(vec!["https://www.example.com".to_owned()]);
        let answer = origins.preflight(&from("https://www.example.com"));
        assert_eq!(answer.status(), StatusCode::NO_CONTENT);
        assert_eq!(
            answer.headers()["access-control-allow-origin"],
            "https://www.example.com"
        );
        assert_eq!(
            answer.headers()["access-control-allow-methods"],
            "GET, POST"
        );
        assert_eq!(answer.headers()["vary"], "Origin");
        let answer = origins.preflight(&from("https://other.example"));
        assert_eq!(answer.status(), StatusCode::NO_CONTENT);
        assert!(!answer.headers().contains_key("access-control-allow-origin"));
    }

    #[test]
    fn an_answer_that_may_be_kept_says_so_itself() {
        let origins = OtherOrigins::new(vec!["*".to_owned()]);
        let kept = [(header::CACHE_CONTROL, "public, max-age=300")].into_response();
        let kept = origins.mark(&from("https://any.example"), kept);
        assert_eq!(kept.headers()["cache-control"], "public, max-age=300");
        let plain = origins.mark(&from("https://any.example"), StatusCode::OK.into_response());
        assert_eq!(plain.headers()["cache-control"], "no-store");
        assert_eq!(
            plain.headers()["access-control-expose-headers"],
            "Retry-After"
        );
    }
}
