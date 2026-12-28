// SPDX-License-Identifier: Apache-2.0
//! The values in the address of a request.

use axum::extract::FromRequestParts;
use axum::extract::path::ErrorKind;
use axum::extract::rejection::PathRejection;
use axum::http::request::Parts;
use ever_pinler_core::problem::Problem;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};
use utoipa::IntoParams;

use crate::answer::{ApiError, ApiResult};
use crate::body::from_checked;
use crate::check::{AS_SENT, check};
use crate::rules::Rules;

/// The values in the path, read into `T`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Path<T>(pub T);

impl<S, T> FromRequestParts<S> for Path<T>
where
    S: Send + Sync,
    T: DeserializeOwned + Send,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> ApiResult<Self> {
        let read = axum::extract::Path::from_request_parts(parts, state).await;
        let axum::extract::Path(read) = read.map_err(|rejection| {
            let sentence = if asked_for_a_number(&rejection) {
                "Validation failed (numeric string is expected)"
            } else {
                "Validation failed (uuid is expected)"
            };
            ApiError::from(Problem::bad_request(sentence)).log(rejection)
        })?;
        Ok(Self(read))
    }
}

/// The addresses hold names, ids and numbers. A name is always one, so what is wrong is a number or an id.
fn asked_for_a_number(rejection: &PathRejection) -> bool {
    let PathRejection::FailedToDeserializePathParams(failed) = rejection else {
        return false;
    };
    let (ErrorKind::ParseError { expected_type, .. }
    | ErrorKind::ParseErrorAtKey { expected_type, .. }
    | ErrorKind::ParseErrorAtIndex { expected_type, .. }) = failed.kind()
    else {
        return false;
    };
    expected_type.starts_with(['i', 'u', 'f'])
}

/// The values after the question mark, checked against the rules of `T` and read into it. `T` derives `IntoParams`, so
/// the API document shows the same rules. A type of one of its members needs `#[param(inline)]`. A member whose schema
/// says `x-as-sent` skips both and reaches `T` as the text that was sent.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Query<T>(pub T);

impl<S, T> FromRequestParts<S> for Query<T>
where
    S: Sync,
    T: DeserializeOwned + IntoParams + 'static,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> ApiResult<Self> {
        let rules = Rules::of_query::<T>();
        let mut members = members(&rules, parts.uri.query().unwrap_or_default());
        let as_sent = take_as_sent(&rules, &mut members);
        let mut value = Value::Object(members);
        check(&rules, &mut value)?;
        if let Value::Object(checked) = &mut value {
            checked.extend(as_sent);
        }
        from_checked(value).map(Self)
    }
}

/// The declared values of a query, each as what it stands for. A repeated one becomes a list.
fn members(rules: &Rules, query: &str) -> Map<String, Value> {
    let mut members = Map::new();
    let declared = rules.root.get("properties").and_then(Value::as_object);
    for (name, text) in url::form_urlencoded::parse(query.as_bytes()) {
        let schema = declared.and_then(|declared| declared.get(name.as_ref()));
        let Some(schema) = schema.and_then(|schema| rules.follow(schema)) else {
            continue;
        };
        let entry = meant(schema.get("items").unwrap_or(schema), text.into_owned());
        match members.get_mut(name.as_ref()) {
            None if says(schema, "array") => {
                members.insert(name.into_owned(), Value::Array(vec![entry]));
            }
            None => {
                members.insert(name.into_owned(), entry);
            }
            Some(Value::Array(entries)) => entries.push(entry),
            Some(first) => *first = Value::Array(vec![first.take(), entry]),
        }
    }
    members
}

/// Takes out the members that their type reads from the text as it was sent.
fn take_as_sent(rules: &Rules, members: &mut Map<String, Value>) -> Map<String, Value> {
    let declared = rules.root.get("properties").and_then(Value::as_object);
    let is_as_sent = |name: &String| {
        let schema = declared.and_then(|declared| declared.get(name));
        let schema = schema.and_then(|schema| rules.follow(schema));
        schema.is_some_and(wants_the_text)
    };
    let names: Vec<String> = members
        .keys()
        .filter(|name| is_as_sent(name))
        .cloned()
        .collect();
    let taken = names
        .into_iter()
        .filter_map(|name| members.remove_entry(&name));
    taken.collect()
}

fn wants_the_text(schema: &Value) -> bool {
    schema.get(AS_SENT).and_then(Value::as_bool) == Some(true)
}

/// A query holds texts. This one is a number or a switch where the rules ask for one and it can be read as one.
fn meant(schema: &Value, text: String) -> Value {
    if wants_the_text(schema) {
        return Value::String(text);
    }
    let number = says(schema, "integer") || says(schema, "number");
    let read = if number {
        text.trim()
            .parse::<serde_json::Number>()
            .ok()
            .map(Value::Number)
    } else if says(schema, "boolean") {
        text.trim().parse::<bool>().ok().map(Value::Bool)
    } else {
        None
    };
    read.unwrap_or(Value::String(text))
}

fn says(schema: &Value, wanted: &str) -> bool {
    match schema.get("type") {
        Some(Value::String(one)) => one == wanted,
        Some(Value::Array(several)) => several.iter().any(|one| one == wanted),
        _ => false,
    }
}
