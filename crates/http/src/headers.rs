// SPDX-License-Identifier: Apache-2.0
//! Headers an operation puts on all of its answers, and the API document shows.

use axum::http::{HeaderName, HeaderValue};
use axum::middleware::map_response;
use axum::response::Response;
use utoipa::openapi::header::Header;
use utoipa::openapi::path::Operation;
use utoipa::openapi::schema::{ObjectBuilder, Type};
use utoipa::openapi::{RefOr, Response as Described};
use utoipa_axum::router::UtoipaMethodRouter;

use crate::router::sole_operation;

/// Puts these headers on every answer of an operation, on its refusals too. A header the handler set itself stays. What
/// is refused before the handler, for example because nobody is signed in, does not get them.
///
/// ```text
/// .route(with_headers(routes!(get_project), [(CACHE_CONTROL, "private, no-store")]), policy)
/// ```
pub fn with_headers<S, const COUNT: usize>(
    route: UtoipaMethodRouter<S>,
    headers: [(HeaderName, &'static str); COUNT],
) -> UtoipaMethodRouter<S>
where
    S: Clone + Send + Sync + 'static,
{
    let (schemas, mut paths, handler) = route;
    // A call with several operations is refused where the route is added.
    if let Ok(operation) = sole_operation(&mut paths) {
        describe(operation, &headers);
    }
    let complete = map_response(move |answer: Response| {
        let headers = headers.clone();
        async move { completed(answer, headers) }
    });
    (schemas, paths, handler.layer(complete))
}

fn describe(operation: &mut Operation, headers: &[(HeaderName, &'static str)]) {
    for answer in operation.responses.responses.values_mut() {
        let RefOr::T(Described { headers: shown, .. }) = answer else {
            continue;
        };
        for (name, value) in headers {
            let only = ObjectBuilder::new().schema_type(Type::String);
            let only = only.enum_values(Some([*value])).build();
            shown.insert(name.to_string(), Header::new(only).into());
        }
    }
}

fn completed<const COUNT: usize>(
    mut answer: Response,
    headers: [(HeaderName, &'static str); COUNT],
) -> Response {
    for (name, value) in headers {
        let place = answer.headers_mut().entry(name);
        place.or_insert(HeaderValue::from_static(value));
    }
    answer
}

#[cfg(test)]
mod tests {
    use axum::http::header::{CACHE_CONTROL, REFERRER_POLICY};
    use axum::response::IntoResponse;
    use ever_pinler_core::problem::Problem;
    use serde_json::json;
    use utoipa_axum::routes;

    use super::*;
    use crate::answer::ApiError;

    const HEADERS: [(HeaderName, &str); 2] = [
        (CACHE_CONTROL, "no-store"),
        (REFERRER_POLICY, "no-referrer"),
    ];

    #[test]
    fn a_refusal_gets_them_as_well() {
        let refused = ApiError::from(Problem::not_found("Project was not found."));
        let answer = completed(refused.into_response(), HEADERS);
        assert_eq!(answer.headers()[CACHE_CONTROL], "no-store");
        assert_eq!(answer.headers()[REFERRER_POLICY], "no-referrer");
    }

    #[test]
    fn what_the_handler_said_stays() {
        let kept = [(CACHE_CONTROL, "public, max-age=300")].into_response();
        let answer = completed(kept, HEADERS);
        assert_eq!(answer.headers()[CACHE_CONTROL], "public, max-age=300");
    }
    #[utoipa::path(get, path = "/notes", responses((status = 200, description = "The notes.")))]
    async fn list_notes() {}

    #[test]
    fn the_document_shows_them() {
        let (_, paths, _) = with_headers::<(), 2>(routes!(list_notes), HEADERS);
        let paths = serde_json::to_value(paths).expect("a document");
        let shown = &paths["/notes"]["get"]["responses"]["200"]["headers"];
        let only = json!({ "schema": { "type": "string", "enum": ["no-store"] } });
        assert_eq!(shown["cache-control"], only);
        assert_eq!(shown["referrer-policy"]["schema"]["enum"][0], "no-referrer");
    }
}
