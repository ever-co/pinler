// SPDX-License-Identifier: Apache-2.0
//! The checks of the sign-in addresses, for the keys that stand among them, in the order those addresses always had:
//! whether accounts are on here, where the request comes from, its body, then the session.

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{FromRequest as _, Request};
use axum::http::{HeaderMap, header};
use ever_pinler_core::contract::{CallError, Contract, Nothing};
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{ApiResult, Body};
use ever_pinler_identity_api::{
    Accounts, BrowserCookies, MOST_BODY_BYTES, Session, SignIn, foreign_origin,
    no_verified_account, session_is_old, sign_in_is_off, unreadable_body,
};
use serde::de::DeserializeOwned;
use serde_json::Value;
use utoipa::ToSchema;

use crate::service::WorkspacesService;

/// Whether the session must have begun a short while ago, as for a change of what may act for the person.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Recent {
    Wanted,
    Any,
}

impl WorkspacesService {
    /// Accounts exist only where some way to sign in is open and the address of the app is known.
    pub(crate) async fn accounts_are_on(&self) -> ApiResult<()> {
        if self.0.public_url().is_none() {
            return Err(sign_in_is_off().into());
        }
        let sign_in = self.identity::<dyn SignIn>().await?;
        let call = self.0.installation_call();
        let offer = sign_in.offer(&call, Nothing {}).await?;
        if !offer.methods.any() {
            return Err(sign_in_is_off().into());
        }
        Ok(())
    }

    /// A change counts only when a page of the app asked for it.
    pub(crate) fn sent_by_the_app(&self, headers: &HeaderMap) -> ApiResult<()> {
        let app = self
            .0
            .public_url()
            .map(|url| url.origin().ascii_serialization());
        let origin = headers.get(header::ORIGIN).map(|value| value.to_str());
        let same = matches!((origin, app), (Some(Ok(origin)), Some(app)) if origin == app);
        if !same {
            return Err(foreign_origin().into());
        }
        Ok(())
    }

    /// The person behind the cookies of the browser, while their session holds.
    pub(crate) async fn signed_in(
        &self,
        headers: &HeaderMap,
        recent: Recent,
    ) -> ApiResult<Session> {
        let sent = headers.get_all(header::COOKIE).iter();
        let texts: Vec<&str> = sent.filter_map(|value| value.to_str().ok()).collect();
        let cookies = BrowserCookies(texts.join("; "));
        let accounts = self.identity::<dyn Accounts>().await?;
        let call = self.0.installation_call();
        let session = accounts.verified(&call, cookies).await??;
        let now = self.0.now();
        if !session.is_open(now) {
            return Err(no_verified_account().into());
        }
        if recent == Recent::Wanted && !session.is_fresh(now) {
            return Err(session_is_old().into());
        }
        Ok(session)
    }

    async fn identity<C: Contract + ?Sized>(&self) -> Result<Arc<C>, CallError> {
        let found = self.0.provider::<C>().await;
        found.map_err(|why| CallError::retry("identity", why.to_string()))
    }
}

/// What the parser of the old server answered a body sent as JSON that ends before its value does.
const ENDS_TOO_SOON: &str = "Unexpected end of JSON input";

/// Answers first, before any check of the surface, as the parser of the old server did: a body sent as JSON that ends
/// before its value does is refused with the parser's own sentence.
pub(crate) fn parsed_as_before(headers: &HeaderMap, sent: &Bytes) -> ApiResult<()> {
    if !is_json(headers) || sent.is_empty() {
        return Ok(());
    }
    let read = serde_json::from_slice::<Value>(sent);
    let ends_too_soon = read.err().is_some_and(|error| error.is_eof());
    if ends_too_soon {
        return Err(Problem::bad_request(ENDS_TOO_SOON).into());
    }
    Ok(())
}

fn is_json(headers: &HeaderMap) -> bool {
    let kind = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok());
    let kind = kind.and_then(|text| text.split(';').next()).map(str::trim);
    kind.is_some_and(|kind| kind.eq_ignore_ascii_case("application/json"))
}

/// A JSON object with none but these members, at most [`MOST_BODY_BYTES`] long. An empty body sent as JSON is an empty
/// object, as the parser of the old server read it.
pub(crate) fn sign_in_body(
    headers: &HeaderMap,
    sent: &Bytes,
    members: &[&str],
) -> ApiResult<Value> {
    let is_json = is_json(headers);
    let read = if sent.is_empty() {
        Some(Value::Object(serde_json::Map::new()))
    } else {
        serde_json::from_slice::<Value>(sent).ok()
    };
    let read = read.filter(|_| is_json);
    let Some(Value::Object(object)) = read else {
        return Err(unreadable_body().into());
    };
    let known = object.keys().all(|name| members.contains(&name.as_str()));
    let short = Value::Object(object.clone()).to_string().len() <= MOST_BODY_BYTES;
    if !(known && short) {
        return Err(unreadable_body().into());
    }
    Ok(Value::Object(object))
}

/// The body read by the rules the document gives it, after the session: what is wrong in it is told only to a person
/// who may use the operation. Each caller answers every broken rule with its one old sentence.
pub(crate) async fn by_its_rules<T: DeserializeOwned + ToSchema + 'static>(
    body: Value,
) -> ApiResult<T> {
    let request = Request::new(axum::body::Body::from(body.to_string()));
    let read = Body::<T>::from_request(request, &()).await?;
    Ok(read.0)
}
