// SPDX-License-Identifier: Apache-2.0
//! The value that allows a script or a style inside one page.

use std::sync::Arc;

use axum::extract::FromRequestParts;
use axum::http::request::Parts;

use crate::answer::{ApiError, ApiResult};
use crate::random::random_text;

/// A value nobody can guess, new for every answer. The content policy of a page names it, and a script or a style
/// written into the page runs only when it carries it. A handler of a page takes it as an argument.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Nonce(Arc<str>);

impl Nonce {
    /// Another one.
    pub fn new() -> ApiResult<Self> {
        Ok(Self(random_text::<16>()?.into()))
    }

    /// As it stands in the policy and in the `nonce` attribute.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<S: Sync> FromRequestParts<S> for Nonce {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> ApiResult<Self> {
        let left = parts.extensions.get::<Self>().cloned();
        left.ok_or_else(|| ApiError::internal("a page is served past the content policy"))
    }
}
