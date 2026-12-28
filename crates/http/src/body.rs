// SPDX-License-Identifier: Apache-2.0
//! A request body that keeps to the rules of its type.

use axum::body::Bytes;
use axum::extract::{FromRequest, Request};
use axum::http::{HeaderMap, header};
use ever_pinler_core::problem::Problem;
use http_body_util::{BodyExt as _, LengthLimitError};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};
use utoipa::ToSchema;

use crate::answer::{ApiError, ApiResult};
use crate::check::check;
use crate::missing::{body_too_large, body_too_slow, came_too_slowly};
use crate::rules::Rules;

/// A JSON body, read into `T` after it was checked against the schema of `T`.
///
/// The rules are written once, on the type, and the API document shows the same ones:
///
/// ```
/// use serde::Deserialize;
/// use serde_json::json;
/// use utoipa::ToSchema;
///
/// #[derive(Deserialize, ToSchema)]
/// #[serde(rename_all = "camelCase", deny_unknown_fields)]
/// struct AddNote {
///     #[schema(min_length = 1, max_length = 80, extensions(("x-trim" = json!(true))))]
///     title: String,
///     #[schema(pattern = "^[a-z]{2}$", extensions(("x-message" = json!("Choose a language."))))]
///     language: Option<String>,
/// }
/// ```
///
/// `x-trim` takes the spaces around a text away before it is checked. `x-message` is the one sentence for every mistake
/// in that member; `x-too-few` and `x-too-many` are the sentences for a list with less than its `min_items` or more than
/// its `max_items`. `x-blank-is-null` takes a text with nothing in it for null, and `x-refuses-null` makes a mistake of
/// null in a member that may be absent, which counts as left out elsewhere. Of a value marked `x-as-sent` only its type
/// is checked, because whoever reads it has sentences of its own. A request without a body is an empty object, so an
/// operation whose members may all be absent takes one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Body<T>(pub T);

impl<S, T> FromRequest<S> for Body<T>
where
    S: Sync,
    T: DeserializeOwned + ToSchema + 'static,
{
    type Rejection = ApiError;

    async fn from_request(request: Request, _: &S) -> ApiResult<Self> {
        let (parts, body) = request.into_parts();
        let body = read_whole(body).await?;
        let mut value = parse(&parts.headers, &body)?;
        check(&Rules::of_body::<T>(), &mut value)?;
        from_checked(value).map(Self)
    }
}

/// Every byte of a body, as long as it keeps to its limit.
pub(crate) async fn read_whole(body: axum::body::Body) -> ApiResult<Bytes> {
    let read = body.collect().await.map_err(|error| unread(&error))?;
    Ok(read.to_bytes())
}

/// Reads a checked value into its type. What is refused here is a rule the schema does not tell.
pub(crate) fn from_checked<T: DeserializeOwned>(value: Value) -> ApiResult<T> {
    let read = serde_json::from_value(value);
    read.map_err(|error| Problem::bad_request(error.to_string()).into())
}

fn parse(headers: &HeaderMap, body: &Bytes) -> ApiResult<Value> {
    if body.iter().all(u8::is_ascii_whitespace) {
        return Ok(Value::Object(Map::new()));
    }
    if !says_json(headers) {
        let message = "Send the request body as JSON, with the content type application/json.";
        return Err(Problem::new(415, "unsupported_media_type", message).into());
    }
    serde_json::from_slice(body).map_err(|error| {
        Problem::bad_request(format!("The request body is not valid JSON: {error}.")).into()
    })
}

/// A body without a content type is read as JSON, because nothing else is taken.
fn says_json(headers: &HeaderMap) -> bool {
    let Some(sent) = headers.get(header::CONTENT_TYPE) else {
        return true;
    };
    let sent = sent.to_str().unwrap_or_default();
    let sent = sent.split(';').next().unwrap_or_default().trim();
    let sent = sent.to_ascii_lowercase();
    sent == "application/json" || (sent.starts_with("application/") && sent.ends_with("+json"))
}

fn unread(error: &axum::Error) -> ApiError {
    if came_too_slowly(error) {
        return body_too_slow();
    }
    let mut cause: Option<&dyn std::error::Error> = Some(error);
    while let Some(one) = cause {
        if one.is::<LengthLimitError>() {
            return body_too_large();
        }
        cause = one.source();
    }
    Problem::bad_request("The request body did not arrive whole.").into()
}
